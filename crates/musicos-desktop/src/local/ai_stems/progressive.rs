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
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, SystemTime},
};

const CHUNK_SECONDS: usize = 6;
const CHUNK: usize = SAMPLE_RATE as usize * CHUNK_SECONDS;
const FRAME_BYTES: usize = 16;
const LEAD: usize = SAMPLE_RATE as usize / 2;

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
        (length <= CHUNK * FRAME_BYTES && length % FRAME_BYTES == 0).then_some(length / FRAME_BYTES)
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
        if count < CHUNK {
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
        if let Some(frames) = self.frames(block) {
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
        let count = input.len().saturating_sub(offset).min(CHUNK);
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
            if frame < self.retry_at {
                return None;
            }
            self.retry_at = (frame + LEAD / 4).min((block + 1) * CHUNK);
            let bytes = fs::read(cache.path(block)).ok()?;
            let frames = bytes.len() / FRAME_BYTES;
            if offset >= frames || (frames == CHUNK && frames - offset < LEAD) {
                return None;
            }
            self.block = Some((block, bytes));
        }
        let bytes = &self.block.as_ref()?.1;
        let read = |frame: usize, channel: usize| {
            let i = frame * FRAME_BYTES + channel * 4;
            Some(f32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?))
        };
        let fraction = (position - frame as f64) as f32;
        let sample = |channel| {
            let a = read(offset, channel)?;
            let b = read(offset + 1, channel).unwrap_or(a);
            Some(a + (b - a) * fraction)
        };
        let remaining = bytes.len() / FRAME_BYTES - offset;
        let fade_out = (remaining as f32 / (SAMPLE_RATE as f32 * 0.025)).min(1.);
        Some(([sample(channel)?, sample(channel + 1)?], fade_out))
    }
}

pub struct Source<I> {
    input: I,
    reader: Reader,
    fallback: crate::local::stems::StemSeparator,
    pending: VecDeque<Option<(Stereo, f32)>>,
    frame: f64,
    rate: f64,
    mix: f32,
    mode: Stems,
    cache: std::sync::Arc<Cache>,
}

impl<I: Iterator<Item = Stereo>> Source<I> {
    pub fn new(input: I, cache: std::sync::Arc<Cache>, mode: Stems, start: f32, rate: u32) -> Self {
        let mut fallback = crate::local::stems::StemSeparator::default();
        fallback.set_standby(mode);
        let latency = fallback.latency();
        Self {
            input,
            cache,
            mode,
            fallback,
            reader: Reader::default(),
            pending: VecDeque::from(vec![None; latency]),
            frame: start as f64 * f64::from(rate),
            rate: f64::from(rate),
            mix: 0.,
        }
    }
}

impl<I: Iterator<Item = Stereo>> Iterator for Source<I> {
    type Item = (Stereo, bool);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (quick, ai) = if let Some(samples) = self.input.next() {
                let ai = self
                    .reader
                    .sample(&self.cache, self.mode, self.frame / self.rate);
                self.frame += 1.;
                self.pending.push_back(Some(ai.unwrap_or_default()));
                (self.fallback.process(samples), self.pending.pop_front()?)
            } else {
                (self.fallback.process([0.; 2]), self.pending.pop_front()?)
            };
            if let Some((ai, fade)) = ai {
                self.mix = if fade > 0. {
                    (self.mix + 1. / (0.025 * self.rate as f32)).min(1.)
                } else {
                    0.
                };
                let mix = self.mix.min(fade);
                return Some((
                    [
                        quick[0] + (ai[0] - quick[0]) * mix,
                        quick[1] + (ai[1] - quick[1]) * mix,
                    ],
                    mix > 0.,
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
        let mut playback = Source::new(
            std::iter::repeat_n([0.; 2], count),
            cache.clone(),
            Stems::Vocals,
            start,
            SAMPLE_RATE,
        );
        assert_eq!(playback.next(), Some(([0.; 2], false)));
        cache
            .store(1, std::iter::repeat_n([0.25, -0.25, 0., 0.], CHUNK))
            .unwrap();
        let frames: Vec<_> = playback.collect();
        assert_eq!(frames.len(), count - 1);
        assert_eq!(frames[SAMPLE_RATE as usize / 2], ([0.; 2], false));
        assert_eq!(frames[SAMPLE_RATE as usize * 2], ([0.25, -0.25], true));
        assert_eq!(frames.last(), Some(&([0.; 2], false)));
    }
}
