//! On-device waveform and spectrogram models for playback stem rendering.
use anyhow::{ensure, Result};
use ort::{
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use rodio::Source;
use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use super::{decoded_audio, resample::ResampledFrames, stems::Stems};

mod roformer;

pub const SAMPLE_RATE: u32 = 44_100;
pub const MAX_DURATION: Duration = Duration::from_secs(30 * 60);
const MAX_FRAMES: usize = MAX_DURATION.as_secs() as usize * SAMPLE_RATE as usize;
pub const SEGMENT: usize = 343_980;
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    #[default]
    #[serde(alias = "kim_vocal2")]
    MelBandRoformer,
    Htdemucs,
    Htdemucs6s,
}

pub struct Artifact {
    pub repository: &'static str,
    pub revision: &'static str,
    pub filename: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

impl Variant {
    pub fn artifact(self) -> Artifact {
        match self {
            Self::Htdemucs => Artifact {
                repository: "timcsy/demucs-web-onnx",
                revision: "92e33df61cfc9eb820272aaa62d2ef6dcf4d950d",
                filename: "htdemucs_embedded.onnx",
                bytes: 180_534_758,
                sha256: "e5e425c17683f163a472462eb5f5a4ffcd11c31858d57fbd0833b012d8b88077",
            },
            Self::Htdemucs6s => Artifact {
                repository: "Acapellas/htdemucs-6s-onnx",
                revision: "e8e4749475e44174b1e5235eb712762ecd89b6d8",
                filename: "htdemucs_6s.onnx",
                bytes: 258_159_781,
                sha256: "48f8e84945579f8ab340e083339e9221e03785dbe733a52c388200b6d3ca779a",
            },
            Self::MelBandRoformer => Artifact {
                repository: "phuongnse/mel-roformer-kim-onnx",
                revision: "9151f81ee8e4f7dd96598dbeeb1b186b939911be",
                filename: "mel-roformer.fp16.onnx",
                bytes: 464_050_097,
                sha256: "adcbbb826f12453fbb86652b503242d565a9c81cdef1bca2fe0e54752eba91ef",
            },
        }
    }

    pub fn sources(self) -> &'static [&'static str] {
        match self {
            Self::Htdemucs => &["drums", "bass", "other", "vocals"],
            Self::Htdemucs6s => &["drums", "bass", "other", "vocals", "guitar", "piano"],
            Self::MelBandRoformer => &["vocals", "instrumental"],
        }
    }

    fn vocals(self) -> usize {
        if self == Self::MelBandRoformer {
            0
        } else {
            3
        }
    }

    fn segment(self) -> usize {
        if self == Self::MelBandRoformer {
            roformer::SEGMENT
        } else {
            SEGMENT
        }
    }
}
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

pub fn preflight(source: &Path, mut checkpoint: impl FnMut() -> bool) -> Result<()> {
    let decoded = decoded_audio::open(source)?;
    match decoded
        .total_duration()
        .filter(|duration| !duration.is_zero())
    {
        Some(duration) => ensure!(
            duration <= MAX_DURATION,
            "AI stems support songs up to 30 minutes"
        ),
        None => {
            let mut frames =
                ResampledFrames::<_, 2>::new(decoded, SAMPLE_RATE).take(MAX_FRAMES + 1);
            let mut count = 0;
            loop {
                ensure!(checkpoint(), "Stem separation cancelled");
                let read = frames.by_ref().take(SAMPLE_RATE as usize).count();
                count += read;
                ensure!(
                    count <= MAX_FRAMES,
                    "AI stems support songs up to 30 minutes"
                );
                if read < SAMPLE_RATE as usize {
                    break;
                }
            }
        }
    }
    Ok(())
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
        mut progress: impl FnMut(usize),
    ) -> Result<Self> {
        let identity = file_identity(source)?;
        let mut builder = tempfile::Builder::new();
        builder.prefix("stems-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let directory = builder.tempdir_in(scratch)?;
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
        let vocal_index = model.variant.vocals();
        model.render(frames, checkpoint, |stems| {
            let voice = &stems[vocal_index];
            written += voice.len();
            ensure!(
                written <= MAX_FRAMES,
                "AI stems support songs up to 30 minutes"
            );
            for i in 0..voice.len() {
                for c in 0..2 {
                    vocals.write_sample(voice[i][c])?;
                    instrumental.write_sample(
                        stems
                            .iter()
                            .enumerate()
                            .filter(|(index, _)| *index != vocal_index)
                            .map(|(_, stem)| stem[i][c])
                            .sum::<f32>(),
                    )?;
                }
            }
            progress(written);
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
    variant: Variant,
    processor: Processor,
}

enum Processor {
    Hybrid(Spectrogram),
    Waveform,
    Roformer(roformer::Spectrogram),
}

impl Model {
    pub fn load(variant: Variant, model: &Path, runtime: &Path) -> Result<Self> {
        ort::init_from(runtime)?
            .with_name("MusicOS local audio")
            .commit();
        let roformer = variant == Variant::MelBandRoformer;
        let threads = if roformer {
            std::thread::available_parallelism()
                .map(|count| count.get().min(4))
                .unwrap_or(2)
        } else {
            2
        };
        let mut builder = Session::builder()?
            .with_intra_threads(threads)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        if roformer {
            builder = builder
                .with_intra_op_spinning(false)
                .map_err(|e| anyhow::anyhow!(e.to_string()))?
                .with_optimization_level(GraphOptimizationLevel::All)
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        }
        let session = builder
            .commit_from_file(model)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        Ok(Self {
            session,
            variant,
            processor: match variant {
                Variant::Htdemucs => Processor::Hybrid(Spectrogram::new()),
                Variant::Htdemucs6s => Processor::Waveform,
                Variant::MelBandRoformer => Processor::Roformer(roformer::Spectrogram::new()),
            },
        })
    }

    fn separate(&mut self, audio: &[Stereo]) -> Result<Vec<Vec<Stereo>>> {
        let stems = match &self.processor {
            Processor::Hybrid(spec) => Self::separate_hybrid(&mut self.session, spec, audio)?,
            Processor::Waveform => {
                let mut waveform = vec![0.; 2 * SEGMENT];
                for (i, [left, right]) in audio.iter().copied().enumerate() {
                    waveform[i] = left;
                    waveform[SEGMENT + i] = right;
                }
                let outputs = self.session.run(ort::inputs![Tensor::from_array((
                    [1, 2, SEGMENT],
                    waveform.into_boxed_slice()
                ))?])?;
                let (shape, wave) = outputs[0].try_extract_tensor::<f32>()?;
                let sources = self.variant.sources().len();
                ensure!(
                    &shape[..] == [1, sources as i64, 2, SEGMENT as i64],
                    "Unexpected HTDemucs waveform shape: {shape:?}"
                );
                wave.chunks_exact(2 * SEGMENT)
                    .map(|stem| {
                        (0..audio.len())
                            .map(|i| [stem[i], stem[SEGMENT + i]])
                            .collect()
                    })
                    .collect()
            }
            Processor::Roformer(spec) => spec.separate(&mut self.session, audio)?,
        };
        ensure!(
            stems
                .iter()
                .flatten()
                .flatten()
                .all(|sample| sample.is_finite()),
            "Invalid AI stem samples"
        );
        Ok(stems)
    }

    fn separate_hybrid(
        session: &mut Session,
        transform: &Spectrogram,
        audio: &[Stereo],
    ) -> Result<Vec<Vec<Stereo>>> {
        ensure!(audio.len() <= SEGMENT, "HTDemucs input exceeds a segment");
        let mut waveform = vec![0.; 2 * SEGMENT];
        let left_pad = (SEGMENT - audio.len()) / 2;
        for (i, [left, right]) in audio.iter().copied().enumerate() {
            waveform[left_pad + i] = left;
            waveform[SEGMENT + left_pad + i] = right;
        }
        let spec = transform.analyze(&waveform);
        let outputs = session.run(ort::inputs![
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
        let mut tracks = vec![vec![[0.; 2]; audio.len()]; 4];
        for (track, out) in tracks.iter_mut().enumerate() {
            for channel in 0..2 {
                let c = track * 2 + channel;
                let freq = transform.synthesize(&spec[c * 2 * SPEC..][..2 * SPEC]);
                let time = &wave[c * SEGMENT..][..SEGMENT];
                for (i, frame) in out.iter_mut().enumerate() {
                    let j = left_pad + i;
                    frame[channel] = time[j] + freq[j];
                }
            }
        }
        Ok(tracks)
    }

    pub fn render(
        &mut self,
        input: impl Iterator<Item = Stereo>,
        mut checkpoint: impl FnMut() -> bool,
        mut write: impl FnMut(&[&[Stereo]]) -> Result<()>,
    ) -> Result<()> {
        let mut input = input.peekable();
        let segment = self.variant.segment();
        let overlap = if self.variant == Variant::MelBandRoformer {
            segment / 2
        } else {
            segment / 4
        };
        let stride = segment - overlap;
        let mut chunk: Vec<_> = input.by_ref().take(segment).collect();
        ensure!(!chunk.is_empty(), "This file has no audio to separate");
        let mut previous: Vec<Vec<Stereo>> = Vec::new();
        loop {
            ensure!(checkpoint(), "Stem separation cancelled");
            let mut separated = self.separate(&chunk)?;
            ensure!(checkpoint(), "Stem separation cancelled");
            for (previous, samples) in previous.iter().zip(&mut separated) {
                for (i, (old, new)) in previous.iter().zip(samples.iter_mut()).enumerate() {
                    let amount = (i + 1) as f32 / (overlap + 1) as f32;
                    for channel in 0..2 {
                        new[channel] = old[channel] * (1. - amount) + new[channel] * amount;
                    }
                }
            }
            let done = input.peek().is_none();
            let count = if done { chunk.len() } else { stride };
            write(
                &separated
                    .iter()
                    .map(|samples| &samples[..count])
                    .collect::<Vec<_>>(),
            )?;
            if done {
                return Ok(());
            }
            previous = separated
                .into_iter()
                .map(|mut samples| samples.split_off(stride))
                .collect();
            chunk.drain(..stride);
            chunk.extend(input.by_ref().take(stride));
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
    if len <= 1 {
        return 0;
    }
    let repeat = 2 * (len - 1);
    let index = index.rem_euclid(repeat as isize) as usize;
    index.min(repeat - index)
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
