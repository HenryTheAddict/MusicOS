use super::{reflect, Stereo};
use anyhow::{ensure, Result};
use ort::{session::Session, value::Tensor};
use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use std::sync::Arc;

const FFT: usize = 7680;
const HOP: usize = 1024;
const BINS: usize = 3072;
const FRAMES: usize = 256;
const SPECTRUM: usize = BINS * FRAMES;
pub(super) const SEGMENT: usize = (FRAMES - 1) * HOP;
pub(super) const KIM_VOCAL_2_COMPENSATION: f32 = 1.009;

fn subtract_vocals(mix: Stereo, vocal: Stereo, compensation: f32) -> Stereo {
    [
        mix[0] - vocal[0] * compensation,
        mix[1] - vocal[1] * compensation,
    ]
}

pub(super) struct Spectrogram {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    envelope: Vec<f32>,
}

impl Spectrogram {
    pub(super) fn new() -> Self {
        let mut planner = FftPlanner::new();
        let window: Vec<_> = (0..FFT)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos())
            .collect();
        let mut envelope = vec![0.; SEGMENT + FFT];
        for f in 0..FRAMES {
            for (weight, w) in envelope[f * HOP..][..FFT].iter_mut().zip(&window) {
                *weight += w * w;
            }
        }
        Self {
            forward: planner.plan_fft_forward(FFT),
            inverse: planner.plan_fft_inverse(FFT),
            window,
            envelope,
        }
    }

    fn analyze(&self, audio: &[Stereo]) -> Vec<f32> {
        let mut out = vec![0.; 4 * SPECTRUM];
        let mut frame = vec![Complex32::default(); FFT];
        let mut scratch = vec![Complex32::default(); self.forward.get_inplace_scratch_len()];
        for channel in 0..2 {
            for f in 0..FRAMES {
                for (i, (bin, w)) in frame.iter_mut().zip(&self.window).enumerate() {
                    let j = reflect((f * HOP + i) as isize - (FFT / 2) as isize, SEGMENT);
                    let sample = audio.get(j).map_or(0., |sample| sample[channel]);
                    *bin = Complex32::new(sample * w, 0.);
                }
                self.forward.process_with_scratch(&mut frame, &mut scratch);
                for (b, bin) in frame[..BINS].iter().enumerate() {
                    out[channel * 2 * SPECTRUM + b * FRAMES + f] = bin.re;
                    out[(channel * 2 + 1) * SPECTRUM + b * FRAMES + f] = bin.im;
                }
            }
        }
        out
    }

    fn synthesize(&self, spectrum: &[f32], frames: usize) -> Vec<Stereo> {
        let mut audio = vec![[0.; 2]; frames];
        let mut frame = vec![Complex32::default(); FFT];
        let mut scratch = vec![Complex32::default(); self.inverse.get_inplace_scratch_len()];
        for channel in 0..2 {
            let mut out = vec![0.; self.envelope.len()];
            let spectrum = &spectrum[channel * 2 * SPECTRUM..][..2 * SPECTRUM];
            for f in 0..FRAMES {
                frame.fill(Complex32::default());
                for b in 0..BINS {
                    let i = b * FRAMES + f;
                    frame[b] = Complex32::new(spectrum[i], spectrum[SPECTRUM + i]);
                    if b > 0 {
                        frame[FFT - b] = frame[b].conj();
                    }
                }
                self.inverse.process_with_scratch(&mut frame, &mut scratch);
                for ((sample, value), w) in out[f * HOP..][..FFT]
                    .iter_mut()
                    .zip(&frame)
                    .zip(&self.window)
                {
                    *sample += value.re * w / FFT as f32;
                }
            }
            for (i, (frame, sample)) in audio.iter_mut().zip(&out[FFT / 2..]).enumerate() {
                frame[channel] = sample / self.envelope[FFT / 2 + i];
            }
        }
        audio
    }

    pub(super) fn separate(
        &self,
        session: &mut Session,
        mix: &[Stereo],
        compensation: f32,
    ) -> Result<Vec<Vec<Stereo>>> {
        let mut input = self.analyze(mix);
        for channel in input.chunks_exact_mut(SPECTRUM) {
            channel[..3 * FRAMES].fill(0.);
        }
        let output = session.run(ort::inputs![Tensor::from_array((
            [1, 4, BINS, FRAMES],
            input.into_boxed_slice()
        ))?])?;
        let (shape, spectrum) = output[0].try_extract_tensor::<f32>()?;
        ensure!(
            &shape[..] == [1, 4, BINS as i64, FRAMES as i64],
            "Unexpected MDX-Net output shape: {shape:?}"
        );
        let vocals = self.synthesize(spectrum, mix.len());
        let instrumental = mix
            .iter()
            .zip(&vocals)
            .map(|(&mix, &vocal)| subtract_vocals(mix, vocal, compensation))
            .collect();
        Ok(vec![vocals, instrumental])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kim_vocal_2_compensates_both_channels_in_the_residual() {
        let [left, right] = subtract_vocals([0.75, -0.75], [0.5, -0.25], KIM_VOCAL_2_COMPENSATION);
        assert!((left - 0.2455).abs() < 1e-6);
        assert!((right + 0.49775).abs() < 1e-6);
    }

    #[test]
    fn stereo_transform_preserves_in_band_tones() {
        let spec = Spectrogram::new();
        let audio: Vec<_> = (0..SEGMENT)
            .map(|i| [(i as f32 * 0.04).sin(), (i as f32 * 0.13).cos()])
            .collect();
        let reconstructed = spec.synthesize(&spec.analyze(&audio), audio.len());
        assert!(audio[FFT..SEGMENT - FFT]
            .iter()
            .zip(&reconstructed[FFT..])
            .all(|(a, b)| { (a[0] - b[0]).abs() < 0.001 && (a[1] - b[1]).abs() < 0.001 }));
    }
}
