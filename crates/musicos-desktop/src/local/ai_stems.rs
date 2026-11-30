//! The pinned HTDemucs export has separate waveform and complex STFT branches.
use anyhow::{ensure, Result};
use ort::{session::Session, value::Tensor};
use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use super::{decoded_audio, resample::ResampledFrames, stems::Stems};

pub const SAMPLE_RATE: u32 = 44_100;
pub const SEGMENT: usize = 343_980;
pub const OVERLAP: usize = SEGMENT / 4;
pub const STRIDE: usize = SEGMENT - OVERLAP;
pub const SOURCES: [&str; 4] = ["drums", "bass", "other", "vocals"];
pub const REVISION: &str = "92e33df61cfc9eb820272aaa62d2ef6dcf4d950d";
pub const BYTES: u64 = 180_534_758;
pub const SHA256: &str = "e5e425c17683f163a472462eb5f5a4ffcd11c31858d57fbd0833b012d8b88077";
const FFT: usize = 4096;
const HOP: usize = 1024;
const BINS: usize = FFT / 2;
const FRAMES: usize = SEGMENT.div_ceil(HOP);
const PAD: usize = 3 * HOP / 2;
const CROP: usize = FFT / 2 + PAD;
const SPEC: usize = BINS * FRAMES;

type Stereo = [f32; 2];
type FileIdentity = (u64, SystemTime);

pub fn file_identity(path: &Path) -> Result<FileIdentity> {
    let metadata = std::fs::metadata(path)?;
    Ok((metadata.len(), metadata.modified()?))
}

#[derive(Debug)]
pub struct Render {
    source: PathBuf,
    identity: FileIdentity,
    directory: tempfile::TempDir,
}

impl Render {
    pub fn create(
        model: &mut Model,
        source: &Path,
        scratch: &Path,
        checkpoint: impl FnMut() -> bool,
    ) -> Result<Self> {
        let identity = file_identity(source)?;
        let directory = tempfile::Builder::new()
            .prefix("stems-")
            .tempdir_in(scratch)?;
        let render = Self {
            source: source.into(),
            identity,
            directory,
        };
        let wav = hound::WavSpec {
            channels: 2,
            sample_rate: SAMPLE_RATE,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut vocals = hound::WavWriter::create(render.path(Stems::Vocals).unwrap(), wav)?;
        let mut instrumental =
            hound::WavWriter::create(render.path(Stems::Instrumental).unwrap(), wav)?;
        let frames = ResampledFrames::<_, 2>::new(decoded_audio::open(source)?, SAMPLE_RATE);
        let mut written = 0;
        model.render(frames, checkpoint, |[drums, bass, other, voice]| {
            written += voice.len();
            ensure!(
                written <= 30 * 60 * SAMPLE_RATE as usize,
                "AI stems support songs up to 30 minutes"
            );
            for i in 0..voice.len() {
                for c in 0..2 {
                    vocals.write_sample(voice[i][c])?;
                    instrumental.write_sample(drums[i][c] + bass[i][c] + other[i][c])?;
                }
            }
            Ok(())
        })?;
        vocals.finalize()?;
        instrumental.finalize()?;
        ensure!(
            render.matches(source),
            "Song changed during stem separation"
        );
        Ok(render)
    }

    pub fn matches(&self, source: &Path) -> bool {
        self.source == source
            && file_identity(source).is_ok_and(|identity| identity == self.identity)
    }

    pub fn path(&self, stems: Stems) -> Option<PathBuf> {
        let name = match stems {
            Stems::Mix => return None,
            Stems::Vocals => "vocals.wav",
            Stems::Instrumental => "instrumental.wav",
        };
        Some(self.directory.path().join(name))
    }
}

pub struct Model {
    session: Session,
    spec: Spectrogram,
}

impl Model {
    pub fn load(model: &Path, runtime: &Path) -> Result<Self> {
        ort::init_from(runtime)?
            .with_name("MusicOS local audio")
            .commit();
        let session = Session::builder()?
            .with_intra_threads(2)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?
            .commit_from_file(model)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        Ok(Self {
            session,
            spec: Spectrogram::new(),
        })
    }

    pub fn separate(&mut self, audio: &[Stereo]) -> Result<[Vec<Stereo>; 4]> {
        ensure!(audio.len() <= SEGMENT, "HTDemucs input exceeds a segment");
        let mut waveform = vec![0.; 2 * SEGMENT];
        let left_pad = (SEGMENT - audio.len()) / 2;
        for (i, [left, right]) in audio.iter().copied().enumerate() {
            waveform[left_pad + i] = left;
            waveform[SEGMENT + left_pad + i] = right;
        }
        let spec = self.spec.analyze(&waveform);
        let outputs = self.session.run(ort::inputs![
            Tensor::from_array(([1, 2, SEGMENT], waveform.into_boxed_slice()))?,
            Tensor::from_array(([1, 4, BINS, FRAMES], spec.into_boxed_slice()))?,
        ])?;
        let mut waveform = None;
        let mut spectrum = None;
        for i in 0..outputs.len() {
            let (shape, values) = outputs[i].try_extract_tensor::<f32>()?;
            match &shape[..] {
                [1, 4, 2, frames] if *frames == SEGMENT as i64 => waveform = Some(values),
                [1, 4, 4, bins, frames] if *bins == BINS as i64 && *frames == FRAMES as i64 => {
                    spectrum = Some(values);
                }
                _ => anyhow::bail!("Unexpected HTDemucs output shape: {shape:?}"),
            }
        }
        let wave = waveform.ok_or_else(|| anyhow::anyhow!("Missing HTDemucs waveform output"))?;
        let spec = spectrum.ok_or_else(|| anyhow::anyhow!("Missing HTDemucs spectrum output"))?;
        let mut tracks = std::array::from_fn(|_| vec![[0.; 2]; audio.len()]);
        for (track, out) in tracks.iter_mut().enumerate() {
            for channel in 0..2 {
                let c = track * 2 + channel;
                let freq = self.spec.synthesize(&spec[c * 2 * SPEC..][..2 * SPEC]);
                let time = &wave[c * SEGMENT..][..SEGMENT];
                for (i, frame) in out.iter_mut().enumerate() {
                    let j = left_pad + i;
                    frame[channel] = time[j] + freq[j];
                }
            }
            ensure!(
                out.iter().flatten().all(|v| v.is_finite()),
                "Invalid HTDemucs samples"
            );
        }
        Ok(tracks)
    }

    pub fn render(
        &mut self,
        input: impl Iterator<Item = Stereo>,
        mut checkpoint: impl FnMut() -> bool,
        mut write: impl FnMut([&[Stereo]; 4]) -> Result<()>,
    ) -> Result<()> {
        let mut input = input.peekable();
        let mut chunk: Vec<_> = input.by_ref().take(SEGMENT).collect();
        ensure!(!chunk.is_empty(), "This file has no audio to separate");
        let mut previous: [Vec<Stereo>; 4] = Default::default();
        loop {
            ensure!(checkpoint(), "Stem separation cancelled");
            let mut separated = self.separate(&chunk)?;
            ensure!(checkpoint(), "Stem separation cancelled");
            for (previous, samples) in previous.iter().zip(&mut separated) {
                for (i, (old, new)) in previous.iter().zip(samples.iter_mut()).enumerate() {
                    let amount = (i + 1) as f32 / (OVERLAP + 1) as f32;
                    for channel in 0..2 {
                        new[channel] = old[channel] * (1. - amount) + new[channel] * amount;
                    }
                }
            }
            let done = input.peek().is_none();
            let count = if done { chunk.len() } else { STRIDE };
            write(separated.each_ref().map(|samples| &samples[..count]))?;
            if done {
                return Ok(());
            }
            previous = separated.map(|mut samples| samples.split_off(STRIDE));
            chunk.drain(..STRIDE);
            chunk.extend(input.by_ref().take(STRIDE));
        }
    }
}

struct Spectrogram {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    envelope: Vec<f32>,
}

fn reflect(index: isize, len: usize) -> usize {
    if index < 0 {
        index.unsigned_abs()
    } else if index >= len as isize {
        2 * len - 2 - index as usize
    } else {
        index as usize
    }
}

impl Spectrogram {
    fn new() -> Self {
        let mut planner = FftPlanner::new();
        let window: Vec<_> = (0..FFT)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos())
            .collect();
        let mut envelope = vec![0.; (FRAMES + 3) * HOP + FFT];
        for f in 0..FRAMES + 4 {
            for (e, w) in envelope[f * HOP..][..FFT].iter_mut().zip(&window) {
                *e += w * w;
            }
        }
        Self {
            forward: planner.plan_fft_forward(FFT),
            inverse: planner.plan_fft_inverse(FFT),
            window,
            envelope,
        }
    }

    fn analyze(&self, waveform: &[f32]) -> Vec<f32> {
        let mut out = vec![0.; 4 * SPEC];
        let mut frame = vec![Complex32::default(); FFT];
        let mut scratch = vec![Complex32::default(); self.forward.get_inplace_scratch_len()];
        let scale = 1. / (FFT as f32).sqrt();
        let padded = FRAMES * HOP + 2 * PAD;
        for c in 0..2 {
            for f in 0..FRAMES {
                for (i, (bin, w)) in frame.iter_mut().zip(&self.window).enumerate() {
                    let j = reflect(((f + 2) * HOP + i) as isize - (FFT / 2) as isize, padded);
                    let j = reflect(j as isize - PAD as isize, SEGMENT);
                    *bin = Complex32::new(waveform[c * SEGMENT + j] * w, 0.);
                }
                self.forward.process_with_scratch(&mut frame, &mut scratch);
                for (b, bin) in frame[..BINS].iter().enumerate() {
                    out[c * 2 * SPEC + b * FRAMES + f] = bin.re * scale;
                    out[(c * 2 + 1) * SPEC + b * FRAMES + f] = bin.im * scale;
                }
            }
        }
        out
    }

    fn synthesize(&self, spectrum: &[f32]) -> Vec<f32> {
        let mut out = vec![0.; self.envelope.len()];
        let mut frame = vec![Complex32::default(); FFT];
        let mut scratch = vec![Complex32::default(); self.inverse.get_inplace_scratch_len()];
        let scale = 1. / (FFT as f32).sqrt();
        for f in 0..FRAMES {
            for b in 0..BINS {
                let i = b * FRAMES + f;
                frame[b] = Complex32::new(spectrum[i], spectrum[SPEC + i]);
                if b > 0 {
                    frame[FFT - b] = frame[b].conj();
                }
            }
            frame[BINS] = Complex32::default();
            self.inverse.process_with_scratch(&mut frame, &mut scratch);
            for ((sample, value), w) in out[(f + 2) * HOP..][..FFT]
                .iter_mut()
                .zip(&frame)
                .zip(&self.window)
            {
                *sample += value.re * w * scale;
            }
        }
        out[CROP..][..SEGMENT]
            .iter()
            .zip(&self.envelope[CROP..])
            .map(|(sample, weight)| sample / weight)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrogram_round_trips_stereo_interior() {
        let spec = Spectrogram::new();
        let wave: Vec<_> = (0..2 * SEGMENT)
            .map(|i| (i as f32 * 0.07).sin() * 0.5)
            .collect();
        let encoded = spec.analyze(&wave);
        for c in 0..2 {
            let decoded = spec.synthesize(&encoded[c * 2 * SPEC..][..2 * SPEC]);
            for i in FFT..SEGMENT - FFT {
                assert!((decoded[i] - wave[c * SEGMENT + i]).abs() < 1e-4);
            }
        }
    }
}
