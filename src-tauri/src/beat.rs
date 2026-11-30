//! Local onset/tempo/beat estimates, using a dynamic-programming beat path.
//! Method reference: Ellis, Beat Tracking by Dynamic Programming (2007).
//! Original Rust implementation; no Python or external beat-tracker runtime.
#[derive(Debug, Default)]
pub struct Evidence {
    pub bpm: Option<f32>,
    pub confidence: f32,
    pub beats: Vec<f32>,
}
pub fn track(flux: &[f32], step: f32, hint: Option<f32>) -> Evidence {
    track_with_min_beats(flux, step, hint, 16)
}

pub(crate) fn excerpt_tempo(flux: &[f32], step: f32) -> Option<(f32, f32)> {
    let evidence = track_with_min_beats(flux, step, None, 8);
    evidence
        .bpm
        .filter(|_| evidence.confidence >= 0.5)
        .map(|bpm| (bpm, evidence.confidence))
}

fn track_with_min_beats(flux: &[f32], step: f32, hint: Option<f32>, min_beats: usize) -> Evidence {
    if flux.len() < 32 || !step.is_finite() || step <= 0. {
        return Evidence::default();
    }
    // Remove slow loudness changes before measuring rhythmic periodicity.
    let radius = (0.5 / step).round().max(1.) as usize;
    let mut prefix = vec![0.; flux.len() + 1];
    for (i, &v) in flux.iter().enumerate() {
        prefix[i + 1] = prefix[i] + v;
    }
    let centered = flux
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let a = i.saturating_sub(radius);
            let b = (i + radius + 1).min(flux.len());
            v - (prefix[b] - prefix[a]) / (b - a) as f32
        })
        .collect::<Vec<_>>();
    let variance = centered.iter().map(|v| v * v).sum::<f32>() / flux.len() as f32;
    if variance < 1e-8 {
        return Evidence::default();
    }
    let scale = variance.sqrt();
    let onsets = centered
        .iter()
        .map(|v| (v / scale).max(0.).min(8.))
        .collect::<Vec<_>>();
    let lag_min = (60. / 200. / step).floor().max(2.) as usize;
    let lag_max = (60. / 60. / step).ceil() as usize;
    let correlation = |lag: f32| {
        let low = lag.floor() as usize;
        let part = lag.fract();
        let (mut cross, mut aa, mut bb) = (0., 0., 0.);
        for i in low + 1..centered.len() {
            let a = centered[i];
            let b = centered[i - low] * (1. - part) + centered[i - low - 1] * part;
            cross += a * b;
            aa += a * a;
            bb += b * b;
        }
        if aa * bb > 1e-12 {
            (cross / (aa * bb).sqrt()).max(0.)
        } else {
            0.
        }
    };
    let mut best = (0., 0., f32::NEG_INFINITY);
    for quarter in lag_min * 4..=lag_max * 4 {
        let lag = quarter as f32 / 4.;
        let bpm = 60. / (lag * step);
        if !(60. ..=200.).contains(&bpm) {
            continue;
        }
        let corr = correlation(lag);
        let prior = hint
            .filter(|v| v.is_finite() && (60. ..=200.).contains(v))
            .unwrap_or(120.);
        let score = corr - 0.025 * (bpm / prior).ln().abs();
        if score > best.2 {
            best = (lag, corr, score);
        }
    }
    if best.1 < 0.12 {
        return Evidence::default();
    }
    // Alternating accents and hop rounding can make two beats correlate better
    // than one. Prefer the denser pulse only with substantial independent support;
    // a slow pulse without intervening attacks must not be doubled by the prior.
    let half = best.0 / 2.;
    let bpm = 60. / (best.0 * step);
    // Preserve an explicit matching slow tempo even when subdivisions are strong.
    let hinted_slow = hint.is_some_and(|v| {
        v.is_finite() && (60. ..=200.).contains(&v) && (bpm / v - 1.).abs() <= 0.03
    });
    if !hinted_slow && 60. / (half * step) <= 200. {
        let corr = correlation(half);
        if corr >= 0.5 && corr >= best.1 * 0.65 {
            best = (half, corr, best.2);
        }
    }
    let period = best.0;
    let min_gap = (period * 0.65).floor().max(1.) as usize;
    let max_gap = (period * 1.4).ceil() as usize;
    let mut scores = vec![0_f32; flux.len()];
    let mut previous = vec![usize::MAX; flux.len()];
    for i in 0..flux.len() {
        let mut best_prev = (0., usize::MAX);
        for gap in min_gap..=max_gap.min(i) {
            let p = i - gap;
            let transition = -35. * (gap as f32 / period).ln().powi(2);
            let value = scores[p] + transition;
            if value > best_prev.0 {
                best_prev = (value, p);
            }
        }
        scores[i] = onsets[i] + best_prev.0;
        previous[i] = best_prev.1;
    }
    let Some(mut i) = (0..scores.len()).max_by(|a, b| scores[*a].total_cmp(&scores[*b])) else {
        return Evidence::default();
    };
    let mut indices = vec![i];
    while previous[i] != usize::MAX {
        i = previous[i];
        indices.push(i);
    }
    indices.reverse();
    // Trim unsupported tails, rather than inventing beats into silence.
    while indices.first().is_some_and(|i| onsets[*i] < 0.5) {
        indices.remove(0);
    }
    while indices.last().is_some_and(|i| onsets[*i] < 0.5) {
        indices.pop();
    }
    if indices.len() < min_beats {
        return Evidence::default();
    }
    let support =
        indices.iter().filter(|i| onsets[**i] >= 0.5).count() as f32 / indices.len() as f32;
    let intervals = indices
        .windows(2)
        .map(|p| (p[1] - p[0]) as f32)
        .collect::<Vec<_>>();
    let consistent = intervals
        .iter()
        .filter(|v| (**v / period - 1.).abs() < 0.15)
        .count() as f32
        / intervals.len() as f32;
    // Confidence requires independent periodicity, observed attacks, and stable
    // intervals. It is an estimate, not a calibrated probability of correctness.
    let confidence = (best.1.sqrt() * support * consistent).clamp(0., 1.);
    // Average stable gaps so alternating rounded hop counts retain fractional tempo.
    let stable = intervals
        .iter()
        .filter(|v| (**v / period - 1.).abs() < 0.15)
        .copied()
        .collect::<Vec<_>>();
    let spacing = if stable.is_empty() {
        period
    } else {
        stable.iter().sum::<f32>() / stable.len() as f32
    };
    Evidence {
        bpm: Some(60. / (spacing * step)),
        confidence,
        beats: indices.into_iter().map(|i| i as f32 * step).collect(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture_flux(bpm: f32, seconds: f32, melodic: bool) -> Vec<f32> {
        use rustfft::{num_complex::Complex, FftPlanner};
        let mut seed = 0x5eed_u32;
        let pcm = (0..(seconds * 11025.) as usize)
            .map(|i| {
                let t = i as f32 / 11025.;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (seed as f64 / u32::MAX as f64 * 2. - 1.) as f32;
                let beat = (t * bpm / 60.).fract() * 60. / bpm;
                let phase = |hz: f32| (std::f32::consts::TAU * hz * t).sin();
                let kick = 0.28
                    * (-beat * 32.).exp()
                    * (std::f32::consts::TAU * (52. * beat + 2. * (1. - (-beat * 45.).exp())))
                        .sin();
                let pad = 0.09 * (phase(220.) + phase(261.6256) + phase(329.6276));
                let note = [440., 523.251, 659.255, 587.33][((t * 2.) as usize / 2) % 4];
                let voice =
                    0.10 * (phase(note) + 0.32 * phase(note * 2.) + 0.15 * phase(note * 3.));
                kick + noise * 0.035 * (-beat * 65.).exp() + if melodic { pad + voice } else { 0. }
            })
            .collect::<Vec<_>>();
        let fft = FftPlanner::<f32>::new().plan_fft_forward(2048);
        let mut previous = vec![0.; 1024];
        let mut buffer = vec![Complex::default(); 2048];
        pcm.windows(2048)
            .step_by(256)
            .map(|frame| {
                for (i, &v) in frame.iter().enumerate() {
                    buffer[i] = Complex::new(
                        v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / 2048.).cos()),
                        0.,
                    );
                }
                fft.process(&mut buffer);
                let mut flux = 0.;
                for k in 1..1024 {
                    let log = (1. + buffer[k].norm()).ln();
                    flux += (log - previous[k]).max(0.);
                    previous[k] = log;
                }
                flux
            })
            .collect()
    }
    #[test]
    fn synthetic_tempos_keep_the_beat_octave() {
        let mut failures = Vec::new();
        for (bpm, melodic) in [
            (120., true),
            (122., true),
            (72., false),
            (60., false),
            (174., false),
        ] {
            let flux = fixture_flux(bpm, 45., melodic);
            for hint in [None, Some(bpm)] {
                let e = track(&flux, 256. / 11025., hint);
                println!(
                    "expected {bpm}, hint {hint:?}, detected {:?}, confidence {}",
                    e.bpm, e.confidence
                );
                if !e.bpm.is_some_and(|v| (v - bpm).abs() <= 1.) {
                    failures.push(bpm);
                }
            }
        }
        assert!(failures.is_empty(), "wrong tempo for {failures:?}");
    }
    #[test]
    fn matching_slow_hint_preserves_accented_beats() {
        let step = 256. / 11025.;
        let mut flux = vec![0.; (90. / step) as usize];
        for i in 0..215 {
            let t = 0.2 + i as f32 * 60. / 144.;
            flux[(t / step).round() as usize] = if i % 2 == 0 { 1. } else { 0.7 };
        }
        for (hint, expected) in [
            (Some(72.), 72.),
            (Some(73.5), 72.),
            (Some(144.), 144.),
            (None, 144.),
        ] {
            let e = track(&flux, step, hint);
            println!("accented fixture hint {hint:?}, detected {:?}", e.bpm);
            assert!(
                e.bpm.is_some_and(|bpm| (bpm - expected).abs() < 1.),
                "{e:?}"
            );
        }
    }
    #[test]
    #[ignore = "manual analysis timing"]
    fn analysis_cost() {
        let flux = fixture_flux(122., 180., true);
        let mut times = Vec::new();
        for _ in 0..7 {
            let start = std::time::Instant::now();
            std::hint::black_box(track(std::hint::black_box(&flux), 256. / 11025., None));
            times.push(start.elapsed().as_secs_f64() * 1000.);
        }
        times.sort_by(f64::total_cmp);
        println!(
            "beat analysis 180s median ms: {:.3}; runs: {times:?}",
            times[3]
        );
    }
    #[test]
    fn tracks_fractional_clicks_through_missing_attacks() {
        let step = 256_f32 / 11025.;
        let period = 60_f32 / 117.5;
        let mut flux = vec![0.; (180. / step) as usize];
        let mut t = 0.2;
        let mut count = 0;
        while t < 180. {
            if count % 7 != 0 {
                flux[(t / step).round() as usize] = 1.;
            }
            count += 1;
            t += period;
        }
        let e = track(&flux, step, Some(117.5));
        assert!(e.confidence > 0.5, "{e:?}");
        assert!((e.bpm.unwrap() - 117.5).abs() < 5.);
        let matched = e
            .beats
            .iter()
            .filter(|b| {
                let phase = ((**b - 0.2) / period).round();
                (**b - (0.2 + phase * period)).abs() < 0.06
            })
            .count();
        assert!(matched as f32 / e.beats.len() as f32 > 0.9);
    }
    #[test]
    fn silence_constant_and_random_noise_are_not_confident() {
        for flux in [vec![0.; 8000], vec![1.; 8000], {
            let mut seed = 13_u32;
            (0..8000)
                .map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (seed >> 8) as f32 / 16777216.
                })
                .collect()
        }] {
            assert!(track(&flux, 256. / 11025., None).confidence < 0.5);
        }
    }
}
