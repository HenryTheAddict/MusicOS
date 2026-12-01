use anyhow::{ensure, Result};
use musicos_desktop::local::{
    ai_stems::{Model, Variant, SAMPLE_RATE},
    decoded_audio,
    resample::ResampledFrames,
    stems::{StemSeparator, Stems},
};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
};

fn write_frames(writer: &mut impl Write, frames: &[[f32; 2]]) -> Result<()> {
    for frame in frames {
        for sample in frame {
            writer.write_all(&sample.to_le_bytes())?;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    ensure!(
        args.len() == 5,
        "Usage: stem_comparison VARIANT MODEL ONNX_RUNTIME INPUT OUTPUT_DIR"
    );
    let [variant, model, runtime, input, output] = &args[..] else {
        unreachable!()
    };
    let variant: Variant = serde_json::from_value(serde_json::Value::String(
        variant.to_string_lossy().into_owned(),
    ))?;
    let mut model = Model::load(variant, model, runtime)?;
    let open = |name: &str| {
        Ok::<_, anyhow::Error>(BufWriter::new(File::create(
            output.join(format!("{name}.f32")),
        )?))
    };
    let mut mix = open("mix")?;
    let input_44 = ResampledFrames::<_, 2>::new(decoded_audio::open(input)?, SAMPLE_RATE);
    let mut outputs = variant
        .sources()
        .iter()
        .map(|name| open(name))
        .collect::<Result<Vec<_>>>()?;
    let start = std::time::Instant::now();
    let mut frames = 0;
    model.render(
        input_44
            .skip(22 * SAMPLE_RATE as usize)
            .take(12 * SAMPLE_RATE as usize)
            .inspect(|_| frames += 1),
        || true,
        |stems| {
            for (file, stem) in outputs.iter_mut().zip(stems) {
                write_frames(file, stem)?;
            }
            Ok(())
        },
    )?;
    for mut output in outputs {
        output.flush()?;
    }
    println!(
        "{variant:?} separated {frames} stereo frames into {} stems in {:.2}s",
        variant.sources().len(),
        start.elapsed().as_secs_f32()
    );
    let excerpt: Vec<_> = ResampledFrames::<_, 2>::new(decoded_audio::open(input)?, SAMPLE_RATE)
        .skip(22 * SAMPLE_RATE as usize)
        .take(frames)
        .collect();
    write_frames(&mut mix, &excerpt)?;
    mix.flush()?;
    let audio = ResampledFrames::<_, 2>::new(decoded_audio::open(input)?, 48_000);
    let mut fft = StemSeparator::default();
    fft.set(Stems::Vocals);
    let delay = fft.latency();
    let vocals: Vec<_> = audio
        .skip(22 * 48_000)
        .take(12 * 48_000)
        .chain(std::iter::repeat_n([0.; 2], delay))
        .map(|frame| fft.process(frame))
        .skip(delay)
        .collect();
    let mut output_fft = open("fft-vocals-48000")?;
    write_frames(&mut output_fft, &vocals)?;
    output_fft.flush()?;
    Ok(())
}
