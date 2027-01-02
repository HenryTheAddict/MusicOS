//! Whole-frame cost at the size the app uses: simulation, preset and window pass.
//! Pass a preset id to measure only that one.
//! Runs offscreen; never opens the app, its library or audio.
use musicos_visualizer::{
    catalog,
    engine::Engine,
    gpu::Gpu,
    model::Audio,
    renderer::{Finish, Image, Presenter},
};
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    let gpu = pollster::block_on(Gpu::new(None, Gpu::instance()))?;
    let window = Image::new(&gpu.device, 2560, 1600);
    let present = Presenter::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let frames = 330;
    let (mut all_cpu, mut all_total) = (0., 0.);
    let only = std::env::args().nth(1);
    let mut presets = catalog::catalog();
    presets.retain(|preset| only.as_ref().is_none_or(|id| *id == preset.id));
    for preset in &presets {
        let mut engine = Engine::new(&gpu, &preset.id, 1728, 1080, 42)?;
        let mut audio = Audio::default();
        let (mut cpu, mut total) = (0., 0.);
        let mut pending = std::collections::VecDeque::new();
        for frame in 0..frames {
            let t = frame as f32 / 60.;
            for c in 0..2 {
                for i in 0..512 {
                    let phase = t * 48000. + i as f32 * 2.;
                    audio.waveform[c][i] =
                        (phase * std::f32::consts::TAU * (110. + c as f32 * 55.) / 48000.).sin()
                            * 0.4;
                    audio.spectrum[c][i] = 0.2;
                }
            }
            audio.bands = [1. + (t * 4.).sin() as f64 * 0.4, 1., 1.];
            audio.attenuated = [1.; 3];
            let begin = Instant::now();
            engine.render(&gpu, 1. / 60., &audio, 0.)?;
            engine.present(
                &gpu,
                &present,
                &window.view,
                None,
                Finish::Standard { frame },
            );
            let submitted = begin.elapsed().as_secs_f64() * 1000.;
            // Stay two frames ahead like the window does, so the GPU keeps its clock up.
            pending.push_back(gpu.queue.submit([]));
            if pending.len() > 2 {
                let oldest = pending.pop_front().unwrap();
                gpu.device.poll(wgpu::PollType::WaitForSubmissionIndex(oldest))?;
            }
            if frame >= 30 {
                cpu += submitted;
                total += begin.elapsed().as_secs_f64() * 1000.;
            }
        }
        let count = (frames - 30) as f64;
        println!(
            "{:<28} submit {:.3} ms  frame {:.3} ms",
            preset.id,
            cpu / count,
            total / count
        );
        all_cpu += cpu / count;
        all_total += total / count;
    }
    let count = presets.len() as f64;
    println!(
        "{:<28} submit {:.3} ms  frame {:.3} ms",
        "mean",
        all_cpu / count,
        all_total / count
    );
    Ok(())
}
