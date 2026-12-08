use anyhow::{ensure, Result};
use musicos_desktop::local::{
    ai_stems::{preflight, Model, Render, Variant},
    decoded_audio, dj_audio,
    resample::ResampledFrames,
    stems::Stems,
};
use std::{path::PathBuf, time::Instant};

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
    preflight(input, || true)?;
    let mut model = Model::load(variant, model, runtime)?;
    let render = Render::create(&mut model, input, scratch.path(), || true, |_| {})?;
    println!(
        "{variant:?} playback WAV render in {:.2}s",
        start.elapsed().as_secs_f32()
    );
    for (name, source) in [
        ("mix", input.clone()),
        ("vocals", render.path(Stems::Vocals).unwrap()),
        ("instrumental", render.path(Stems::Instrumental).unwrap()),
    ] {
        let frames = ResampledFrames::<_, 2>::new(decoded_audio::open(&source)?, dj_audio::RATE);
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
        for frame in frames {
            for sample in frame {
                wav.write_sample(sample)?;
            }
            count += 1;
        }
        ensure!(count > 0, "Empty decoded {name}");
        wav.finalize()?;
        println!(
            "{name}: {count} decoded stereo frames at {} Hz",
            dj_audio::RATE
        );
    }
    Ok(())
}
