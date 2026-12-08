use anyhow::{ensure, Result};
use musicos_desktop::local::{
    ai_stems::{
        progressive::{block_at, block_seconds, Cache, PlayableCaches, Source},
        Model, Variant, MAX_DURATION,
    },
    decoded_audio, dj_audio,
    resample::ResampledFrames,
    stems::Stems,
};
use std::{path::PathBuf, sync::Arc, time::Instant};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [variant, model, runtime, input, output] = &args[..] else {
        anyhow::bail!("Usage: stem_playback_render VARIANT MODEL ONNX_RUNTIME INPUT OUTPUT_DIR")
    };
    let variant: Variant = serde_json::from_value(serde_json::Value::String(
        variant.to_string_lossy().into_owned(),
    ))?;
    let scratch = tempfile::tempdir_in(output)?;
    let start = Instant::now();
    let mut model = Model::load(variant, model, runtime)?;
    let cache = Arc::new(Cache::open(scratch.path(), input, variant, || true)?);
    let caches = PlayableCaches::default();
    caches.replace(Arc::new([cache.clone()]));
    for block in 0..block_at(MAX_DURATION.as_secs_f32()) {
        if cache.eof_before(block) {
            break;
        }
        cache.render(&mut model, block, || true)?;
        println!(
            "Cached block beginning at {}s in {:.2}s",
            block_seconds(block),
            start.elapsed().as_secs_f32()
        );
    }
    println!(
        "{variant:?} playback WAV render in {:.2}s",
        start.elapsed().as_secs_f32()
    );
    for (name, mode) in [
        ("mix", Stems::Mix),
        ("vocals", Stems::Vocals),
        ("instrumental", Stems::Instrumental),
    ] {
        let frames = ResampledFrames::<_, 2>::new(decoded_audio::open(input)?, dj_audio::RATE);
        let frames: Box<dyn Iterator<Item = ([f32; 2], bool)>> = if mode == Stems::Mix {
            Box::new(frames.map(|frame| (frame, false)))
        } else {
            Box::new(Source::new(
                frames,
                caches.clone(),
                input.clone(),
                mode,
                0.,
                dj_audio::RATE,
            ))
        };
        let mut wav = hound::WavWriter::create(
            output.join(format!("{name}.wav")),
            hound::WavSpec {
                channels: 2,
                sample_rate: dj_audio::RATE,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )?;
        let mut count = 0;
        let mut ai = 0;
        for (frame, separated) in frames {
            for sample in frame {
                wav.write_sample(sample)?;
            }
            count += 1;
            ai += usize::from(separated);
        }
        ensure!(count > 0, "Empty decoded {name}");
        wav.finalize()?;
        println!(
            "{name}: {count} decoded stereo frames at {} Hz ({ai} AI frames)",
            dj_audio::RATE
        );
    }
    Ok(())
}
