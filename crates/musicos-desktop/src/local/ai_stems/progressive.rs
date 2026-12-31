use super::{
    decoded_audio, file_identity, Model, ResampledFrames, Stereo, Variant, MAX_FRAMES, SAMPLE_RATE,
};
use crate::local::stems::Stems;
use anyhow::{ensure, Result};
use rodio::Source as _;
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, RwLock,
    },
    time::{Duration, SystemTime},
};

const CHUNK_SECONDS: usize = 6;
const CHUNK: usize = SAMPLE_RATE as usize * CHUNK_SECONDS;
const OVERLAP: usize = SAMPLE_RATE as usize / 2;
const HOLD: usize = CHUNK + OVERLAP;
const FRAME_BYTES: usize = 16;
const LEAD: usize = SAMPLE_RATE as usize / 2;
const FADE_SECONDS: f32 = 0.025;

fn hann(index: usize) -> f32 {
    if index >= OVERLAP {
        1.
    } else {
        0.5 - 0.5 * (std::f32::consts::PI * index as f32 / OVERLAP as f32).cos()
    }
}

fn continuing(frames: usize) -> bool {
    frames >= CHUNK
}

pub fn needs_render(frames: Option<usize>) -> bool {
    frames.is_none_or(|frames| frames == CHUNK)
}

type CacheList = Arc<[Arc<Cache>]>;

#[derive(Clone, Default)]
pub struct PlayableCaches(Arc<RwLock<CacheList>>);

impl PlayableCaches {
    pub fn replace(&self, caches: CacheList) {
        *self.0.write().unwrap_or_else(|error| error.into_inner()) = caches;
    }

    fn find(&self, source: &Path) -> Option<Arc<Cache>> {
        self.0
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .find(|cache| cache.matches(source))
            .cloned()
    }
}

#[derive(Debug)]
pub struct Cache {
    source: PathBuf,
    identity: (u64, SystemTime),
    directory: PathBuf,
    eof: AtomicUsize,
}

#[derive(Default)]
pub struct Reader {
    block: Option<(usize, Vec<u8>)>,
    previous: Option<Vec<u8>>,
    next: Option<Vec<u8>>,
    checked_next: bool,
    retry_at: usize,
}

pub fn block_at(seconds: f32) -> usize {
    (seconds.max(0.) * SAMPLE_RATE as f32) as usize / CHUNK
}

pub fn block_seconds(block: usize) -> usize {
    block * CHUNK_SECONDS
}

impl Cache {
    pub fn open(
        root: &Path,
        source: &Path,
        variant: Variant,
        keep_going: impl Fn() -> bool,
    ) -> Result<Self> {
        let identity = file_identity(source)?;
        let mut file = File::open(source)?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 256 * 1024];
        loop {
            ensure!(keep_going(), "Stem separation cancelled");
            let count = std::io::Read::read(&mut file, &mut buffer)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
        }
        ensure!(
            identity == file_identity(source)?,
            "Song changed during stem separation"
        );
        let directory = root.join(format!(
            "{:x}-{}",
            hash.finalize(),
            variant.artifact().sha256
        ));
        fs::create_dir_all(&directory)?;
        let cache = Self {
            source: source.into(),
            identity,
            directory,
            eof: AtomicUsize::new(usize::MAX),
        };
        for entry in fs::read_dir(&cache.directory)?.flatten() {
            if let Some(block) = entry
                .path()
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.parse::<usize>().ok())
            {
                if cache.frames(block).is_some_and(|frames| frames < CHUNK) {
                    cache
                        .eof
                        .fetch_min(block.saturating_add(1), Ordering::Relaxed);
                }
            }
        }
        Ok(cache)
    }

    pub fn matches(&self, source: &Path) -> bool {
        self.source == source
            && file_identity(source).is_ok_and(|identity| identity == self.identity)
    }

    fn path(&self, block: usize) -> PathBuf {
        self.directory.join(format!("{block}.pcm"))
    }

    pub fn frames(&self, block: usize) -> Option<usize> {
        let length = fs::metadata(self.path(block)).ok()?.len() as usize;
        (length <= HOLD * FRAME_BYTES && length % FRAME_BYTES == 0).then_some(length / FRAME_BYTES)
    }

    pub fn eof_before(&self, block: usize) -> bool {
        block >= self.eof.load(Ordering::Relaxed)
    }

    fn store(&self, block: usize, frames: impl IntoIterator<Item = [f32; 4]>) -> Result<usize> {
        let file = tempfile::NamedTempFile::new_in(&self.directory)?;
        let mut count = 0;
        {
            let mut writer = BufWriter::new(file.as_file());
            for frame in frames {
                for sample in frame {
                    writer.write_all(&sample.to_le_bytes())?;
                }
                count += 1;
            }
            writer.flush()?;
        }
        file.persist(self.path(block))?;
        if count < HOLD {
            self.eof.fetch_min(block + 1, Ordering::Relaxed);
        }
        Ok(count)
    }

    pub fn render(
        &self,
        model: &mut Model,
        block: usize,
        keep_going: impl Fn() -> bool,
    ) -> Result<usize> {
        if let Some(frames) = self.frames(block).filter(|frames| {
            *frames != CHUNK || self.eof_before(block + 1)
        }) {
            return Ok(frames);
        }
        let start = block * CHUNK;
        ensure!(
            start < MAX_FRAMES && keep_going(),
            "Stem separation cancelled or beyond the song limit"
        );
        let context = (model.variant.segment() - CHUNK) / 2;
        let origin = start.saturating_sub(context);
        let mut decoder = decoded_audio::open(&self.source)?;
        let mut skip = 0;
        if origin != 0
            && decoder
                .try_seek(Duration::from_secs_f64(origin as f64 / SAMPLE_RATE as f64))
                .is_err()
        {
            decoder = decoded_audio::open(&self.source)?;
            skip = origin;
        }
        let mut input = ResampledFrames::<_, 2>::new(decoder, SAMPLE_RATE);
        while skip != 0 {
            ensure!(keep_going(), "Stem separation cancelled");
            let count = input.by_ref().take(skip.min(SAMPLE_RATE as usize)).count();
            if count == 0 {
                break;
            }
            skip -= count;
        }
        let input: Vec<_> = input.take(model.variant.segment()).collect();
        let offset = start - origin;
        let count = input.len().saturating_sub(offset).min(HOLD);
        if count == 0 {
            return self.store(block, []);
        }
        ensure!(keep_going(), "Stem separation cancelled");
        let stems = model.separate(&input)?;
        ensure!(
            self.matches(&self.source),
            "Song changed during stem separation"
        );
        let vocal = model.variant.vocals();
        self.store(
            block,
            (offset..offset + count).map(|i| {
                let [left, right] = stems[vocal][i];
                let [other_left, other_right] = stems
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| *index != vocal)
                    .fold([0., 0.], |sum, (_, stem)| {
                        [sum[0] + stem[i][0], sum[1] + stem[i][1]]
                    });
                [left, right, other_left, other_right]
            }),
        )
    }
}

impl Reader {
    fn sample(&mut self, cache: &Cache, mode: Stems, seconds: f64) -> Option<(Stereo, f32)> {
        let channel = match mode {
            Stems::Mix => return None,
            Stems::Vocals => 0,
            Stems::Instrumental => 2,
        };
        let position = seconds * SAMPLE_RATE as f64;
        let frame = position as usize;
        let (block, offset) = (frame / CHUNK, frame % CHUNK);
        if self.block.as_ref().is_none_or(|(index, _)| *index != block) {
            let carried = self
                .block
                .as_ref()
                .filter(|(index, _)| *index + 1 == block)
                .map(|(_, bytes)| bytes.clone());
            let next = self
                .block
                .as_ref()
                .filter(|(index, _)| *index + 1 == block)
                .and_then(|_| self.next.take());
            let bytes = if let Some(bytes) = next {
                bytes
            } else {
                if frame < self.retry_at {
                    return None;
                }
                self.retry_at = (frame + LEAD / 4).min((block + 1) * CHUNK);
                let bytes = Self::read_block(cache, block)?;
                let frames = bytes.len() / FRAME_BYTES;
                if offset >= frames
                    || (continuing(frames) && CHUNK.saturating_sub(offset) < LEAD)
                {
                    return None;
                }
                bytes
            };
            self.previous = carried.or_else(|| {
                (block > 0 && offset < OVERLAP)
                    .then(|| Self::read_block(cache, block - 1))
                    .flatten()
            });
            self.block = Some((block, bytes));
            self.checked_next = false;
        } else if block > 0 && offset < OVERLAP && self.previous.is_none() {
            self.previous = Self::read_block(cache, block - 1);
        }
        let bytes = &self.block.as_ref()?.1;
        let frames = bytes.len() / FRAME_BYTES;
        let remaining = frames.checked_sub(offset)?;
        if remaining == 0 {
            return None;
        }
        let fade_frames = SAMPLE_RATE as f32 * FADE_SECONDS;
        if remaining as f32 <= fade_frames && !self.checked_next {
            self.next = if continuing(frames) {
                Self::read_block(cache, block + 1)
            } else {
                None
            };
            self.checked_next = true;
        }
        let read = |bytes: &[u8], frame: usize, channel: usize| {
            let i = frame * FRAME_BYTES + channel * 4;
            Some(f32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?))
        };
        let mixed = |bytes: &[u8], previous: Option<&[u8]>, index: usize, channel: usize| {
            let current = read(bytes, index, channel)?;
            if index < OVERLAP {
                if let Some(previous) = previous {
                    if let Some(old) = read(previous, CHUNK + index, channel) {
                        let weight = hann(index);
                        return Some(old * (1. - weight) + current * weight);
                    }
                }
            }
            Some(current)
        };
        let fraction = (position - frame as f64) as f32;
        let previous = if block > 0 { self.previous.as_deref() } else { None };
        let sample = |channel| {
            let a = mixed(bytes, previous, offset, channel)?;
            let b = mixed(bytes, previous, offset + 1, channel)
                .or_else(|| {
                    self.next.as_deref().and_then(|next| {
                        mixed(next, Some(bytes), 0, channel).or_else(|| read(next, 0, channel))
                    })
                })
                .unwrap_or(a);
            Some(a + (b - a) * fraction)
        };
        let fade_out = if self.next.is_some() || continuing(frames) && frames > CHUNK {
            1.
        } else {
            (remaining as f32 / fade_frames).min(1.)
        };
        Some(([sample(channel)?, sample(channel + 1)?], fade_out))
    }

    fn read_block(cache: &Cache, block: usize) -> Option<Vec<u8>> {
        let frames = cache.frames(block)?;
        if frames == 0 {
            return None;
        }
        let bytes = fs::read(cache.path(block)).ok()?;
        (bytes.len() == frames * FRAME_BYTES).then_some(bytes)
    }
}

pub struct Source<I> {
    input: I,
    reader: Reader,
    fallback: crate::local::stems::StemSeparator,
    pending: VecDeque<Option<(Stereo, (Stereo, f32))>>,
    frame: f64,
    rate: f64,
    mix: f32,
    mode: Stems,
    caches: PlayableCaches,
    path: PathBuf,
    cache: Option<Arc<Cache>>,
    previous: Option<(Arc<Cache>, Reader, Stems, usize)>,
    refresh_in: usize,
}

impl<I: Iterator<Item = Stereo>> Source<I> {
    pub fn new(
        input: I,
        caches: PlayableCaches,
        path: PathBuf,
        mode: Stems,
        start: f32,
        rate: u32,
    ) -> Self {
        let fallback = crate::local::stems::StemSeparator::with_delay(mode);
        let latency = fallback.latency();
        Self {
            input,
            caches,
            path,
            cache: None,
            previous: None,
            refresh_in: 0,
            mode,
            fallback,
            reader: Reader::default(),
            pending: VecDeque::from(vec![None; latency]),
            frame: start as f64 * f64::from(rate),
            rate: f64::from(rate),
            mix: 0.,
        }
    }

    pub fn set_mode(&mut self, mode: Stems) {
        if mode != self.mode {
            self.replace_cache(None);
            self.mode = mode;
            self.fallback.set(mode);
            self.refresh_in = 0;
        }
    }

    fn replace_cache(&mut self, cache: Option<Arc<Cache>>) {
        if let Some(old) = self.cache.take() {
            self.previous = Some((
                old,
                std::mem::take(&mut self.reader),
                self.mode,
                (self.rate * FADE_SECONDS as f64).ceil() as usize,
            ));
        }
        self.cache = cache;
    }
}

impl<I: Iterator<Item = Stereo>> Iterator for Source<I> {
    type Item = (Stereo, bool, Stereo);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (quick, ai) = if let Some(samples) = self.input.next() {
                if self.refresh_in == 0 && self.mode != Stems::Mix {
                    let cache = self.caches.find(&self.path);
                    if self.cache.as_ref().map(Arc::as_ptr) != cache.as_ref().map(Arc::as_ptr) {
                        self.replace_cache(cache);
                    }
                    self.refresh_in = (self.rate / 8.) as usize;
                }
                self.refresh_in = self.refresh_in.saturating_sub(1);
                let position = self.frame / self.rate;
                let next = self
                    .cache
                    .as_ref()
                    .and_then(|cache| self.reader.sample(cache, self.mode, position))
                    .unwrap_or_default();
                let ai = if let Some((cache, reader, mode, remaining)) = &mut self.previous {
                    let t = (*remaining as f32 / (self.rate as f32 * FADE_SECONDS)).min(1.);
                    let old = reader.sample(cache, *mode, position).unwrap_or_default();
                    *remaining -= 1;
                    if *remaining == 0 {
                        self.previous = None;
                    }
                    let a = old.1 * t;
                    let b = next.1 * (1. - t);
                    let gain = a + b;
                    if gain == 0. {
                        (next.0, 0.)
                    } else {
                        (
                            std::array::from_fn(|i| (old.0[i] * a + next.0[i] * b) / gain),
                            gain,
                        )
                    }
                } else {
                    next
                };
                self.frame += 1.;
                self.pending.push_back(Some((samples, ai)));
                (self.fallback.process(samples), self.pending.pop_front()?)
            } else {
                (self.fallback.process([0.; 2]), self.pending.pop_front()?)
            };
            if let Some((original, (ai, fade))) = ai {
                self.mix = if fade > 0. {
                    (self.mix + 1. / (FADE_SECONDS * self.rate as f32)).min(fade)
                } else {
                    0.
                };
                let mix = self.mix;
                return Some((
                    [
                        quick[0] + (ai[0] - quick[0]) * mix,
                        quick[1] + (ai[1] - quick[1]) * mix,
                    ],
                    mix > 0.,
                    original,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_reopens_by_content_and_reader_seeks_with_fft_fallback() {
        let root = tempfile::tempdir().unwrap();
        let song = root.path().join("song");
        fs::write(&song, b"audio").unwrap();
        let cache = Cache::open(root.path(), &song, Variant::default(), || true).unwrap();
        cache
            .store(1, std::iter::repeat_n([0.1, 0.2, 0.3, 0.4], CHUNK))
            .unwrap();
        drop(cache);
        let copy = root.path().join("copy");
        fs::copy(song, &copy).unwrap();
        let cache = Cache::open(root.path(), &copy, Variant::default(), || true).unwrap();
        assert_eq!(cache.frames(0), None);
        assert_eq!(cache.frames(1), Some(CHUNK));
        assert_eq!(cache.frames(2), None);
        let mut reader = Reader::default();
        assert_eq!(reader.sample(&cache, Stems::Vocals, 2.), None);
        assert_eq!(
            reader.sample(&cache, Stems::Vocals, 6.),
            Some(([0.1, 0.2], 1.))
        );
        assert_eq!(
            reader.sample(&cache, Stems::Instrumental, 8.),
            Some(([0.3, 0.4], 1.))
        );
        assert_eq!(reader.sample(&cache, Stems::Vocals, 12.), None);
        assert_eq!(
            Reader::default().sample(&cache, Stems::Vocals, 7.),
            Some(([0.1, 0.2], 1.))
        );
        assert_eq!(
            Cache::open(root.path(), &copy, Variant::Htdemucs, || true)
                .unwrap()
                .frames(1),
            None
        );
    }

    #[test]
    fn playback_switches_to_newly_committed_audio_then_back_to_fft_without_losing_frames() {
        let root = tempfile::tempdir().unwrap();
        let song = root.path().join("song");
        fs::write(&song, b"audio").unwrap();
        let cache = std::sync::Arc::new(
            Cache::open(root.path(), &song, Variant::default(), || true).unwrap(),
        );
        let start = (CHUNK_SECONDS - 1) as f32;
        let count = CHUNK + SAMPLE_RATE as usize * 2;
        let caches = PlayableCaches::default();
        let mut playback = Source::new(
            std::iter::repeat_n([0.; 2], count),
            caches.clone(),
            song.clone(),
            Stems::Vocals,
            start,
            SAMPLE_RATE,
        );
        assert_eq!(playback.next(), Some(([0.; 2], false, [0.; 2])));
        caches.replace(Arc::new([cache.clone()]));
        assert_eq!(playback.next(), Some(([0.; 2], false, [0.; 2])));
        cache
            .store(1, std::iter::repeat_n([0.25, -0.25, 0., 0.], CHUNK))
            .unwrap();
        let frames: Vec<_> = playback.collect();
        assert_eq!(frames.len(), count - 2);
        assert_eq!(frames[SAMPLE_RATE as usize / 2], ([0.; 2], false, [0.; 2]));
        assert_eq!(
            frames[SAMPLE_RATE as usize * 2],
            ([0.25, -0.25], true, [0.; 2])
        );
        assert_eq!(frames.last(), Some(&([0.; 2], false, [0.; 2])));
    }

    #[test]
    fn prepared_source_uses_its_cache_and_keeps_ai_gain_between_adjacent_chunks() {
        let root = tempfile::tempdir().unwrap();
        let outgoing_path = root.path().join("outgoing");
        let incoming_path = root.path().join("incoming");
        fs::write(&outgoing_path, b"outgoing").unwrap();
        fs::write(&incoming_path, b"incoming").unwrap();
        let open =
            |path| Arc::new(Cache::open(root.path(), path, Variant::default(), || true).unwrap());
        let (outgoing, incoming) = (open(outgoing_path.as_path()), open(incoming_path.as_path()));
        let caches = PlayableCaches::default();
        caches.replace(Arc::new([outgoing.clone()]));
        let rate = SAMPLE_RATE as usize;
        let mut prepared = Source::new(
            std::iter::repeat_n([0.; 2], rate * 2),
            caches.clone(),
            incoming_path,
            Stems::Vocals,
            (CHUNK_SECONDS - 1) as f32,
            SAMPLE_RATE,
        );
        assert_eq!(prepared.next(), Some(([0.; 2], false, [0.; 2])));
        for block in 0..2 {
            incoming
                .store(block, std::iter::repeat_n([0.25; 4], CHUNK))
                .unwrap();
        }
        caches.replace(Arc::new([outgoing, incoming]));
        let frames: Vec<_> = prepared.collect();
        assert_eq!(frames.len(), rate * 2 - 1);
        assert!(frames[rate - rate / 20..rate + rate / 20]
            .iter()
            .all(|frame| *frame == ([0.25; 2], true, [0.; 2])));
    }

    #[test]
    fn removing_the_cache_fades_ai_without_losing_aligned_mix_frames() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("song");
        fs::write(&path, b"audio").unwrap();
        let cache = Arc::new(Cache::open(root.path(), &path, Variant::default(), || true).unwrap());
        cache
            .store(0, std::iter::repeat_n([0.25; 4], CHUNK))
            .unwrap();
        let caches = PlayableCaches::default();
        caches.replace(Arc::new([cache]));
        let rate = SAMPLE_RATE as usize;
        let original = [0.5, -0.5];
        let mut source = Source::new(
            std::iter::repeat_n(original, rate),
            caches.clone(),
            path,
            Stems::Vocals,
            0.,
            SAMPLE_RATE,
        );
        assert_eq!(source.nth(rate / 4 - 1), Some(([0.25; 2], true, original)));
        caches.replace(Arc::new([]));
        let frames: Vec<_> = source.collect();
        assert_eq!(frames.len(), rate * 3 / 4);
        assert!(frames.iter().all(|frame| frame.2 == original));
        let transition = frames.iter().position(|frame| frame.0[0] < 0.25).unwrap();
        assert!((frames[transition].0[0] - 0.25).abs() < 0.001);
        assert_eq!(frames.last(), Some(&([0.; 2], false, original)));
    }

    #[test]
    fn adjacent_chunks_crossfade_through_the_stored_overlap() {
        let root = tempfile::tempdir().unwrap();
        let song = root.path().join("song");
        fs::write(&song, b"audio").unwrap();
        let cache = Cache::open(root.path(), &song, Variant::default(), || true).unwrap();
        cache
            .store(
                0,
                (0..HOLD).map(|i| {
                    if i < CHUNK {
                        [0.2, 0.2, 0., 0.]
                    } else {
                        [0.2, 0.2, 0., 0.]
                    }
                }),
            )
            .unwrap();
        cache
            .store(1, std::iter::repeat_n([0.8, 0.8, 0., 0.], HOLD))
            .unwrap();
        let start = Reader::default()
            .sample(&cache, Stems::Vocals, CHUNK_SECONDS as f64)
            .unwrap();
        assert!((start.0[0] - 0.2).abs() < 0.001);
        let mid = Reader::default()
            .sample(
                &cache,
                Stems::Vocals,
                CHUNK_SECONDS as f64 + (OVERLAP as f64 / SAMPLE_RATE as f64) / 2.,
            )
            .unwrap();
        assert!((mid.0[0] - 0.5).abs() < 0.05);
        let after = Reader::default()
            .sample(
                &cache,
                Stems::Vocals,
                CHUNK_SECONDS as f64 + OVERLAP as f64 / SAMPLE_RATE as f64 + 0.01,
            )
            .unwrap();
        assert!((after.0[0] - 0.8).abs() < 0.001);
    }
}
