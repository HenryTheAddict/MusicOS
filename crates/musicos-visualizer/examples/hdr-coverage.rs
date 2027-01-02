//! How much of each preset rises above ordinary white when HDR is on.
//! Runs offscreen; never opens the app, its library or audio.
use musicos_visualizer::{
    catalog,
    engine::Engine,
    gpu::Gpu,
    model::Audio,
    renderer::{Finish, Image, Presenter, OUTPUT},
};
fn half(bytes: &[u8]) -> f32 {
    let bits = u16::from_le_bytes([bytes[0], bytes[1]]);
    let (exponent, fraction) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    if exponent == 0 {
        fraction * 2_f32.powi(-24)
    } else {
        (1. + fraction / 1024.) * 2_f32.powi(exponent - 15)
    }
}
fn main() -> anyhow::Result<()> {
    let gpu = pollster::block_on(Gpu::new(None, Gpu::instance()))?;
    let (width, height) = (640, 400);
    let window = Image::output(&gpu.device, width, height);
    let present = Presenter::new(&gpu.device, OUTPUT);
    let row = (width * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    println!("{:<14} {:>9} {:>9} {:>9}", "preset", "over 1x", "over 1.5x", "brightest");
    for preset in catalog::catalog() {
        let mut engine = Engine::new(&gpu, &preset.id, width, height, 42)?;
        engine.set_ceiling(4.);
        let mut audio = Audio::default();
        let (mut over, mut strong, mut brightest, mut count) = (0, 0, 0_f32, 0);
        for frame in 0..420_u64 {
            let t = frame as f32 / 60.;
            for c in 0..2 {
                for i in 0..512 {
                    let phase = t * 48000. + i as f32 * 2.;
                    audio.waveform[c][i] =
                        (phase * std::f32::consts::TAU * (110. + c as f32 * 55.) / 48000.).sin() * 0.4;
                    audio.spectrum[c][i] = 0.2;
                }
            }
            audio.bands = [1. + (t * 4.).sin() as f64 * 0.4, 1., 1.];
            audio.attenuated = [1.; 3];
            engine.render(&gpu, 1. / 60., &audio, 0.)?;
            if frame < 120 || frame % 30 != 0 {
                continue;
            }
            engine.present(&gpu, &present, &window.view, None, Finish::Extended { frame, peak: 4. });
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(row * height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                window.texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: Some(height),
                    },
                },
                window.texture.size(),
            );
            gpu.queue.submit([encoder.finish()]);
            buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            gpu.device.poll(wgpu::PollType::Wait)?;
            let mapped = buffer.slice(..).get_mapped_range();
            for pixel in mapped.chunks_exact(row as usize).flat_map(|l| l[..width as usize * 8].chunks_exact(8)) {
                let light = half(pixel).max(half(&pixel[2..])).max(half(&pixel[4..]));
                over += usize::from(light > 1.02);
                strong += usize::from(light > 1.5);
                brightest = brightest.max(light);
                count += 1;
            }
        }
        let share = |n: usize| n as f64 * 100. / count as f64;
        println!("{:<14} {:>8.2}% {:>8.2}% {:>9.2}", preset.id, share(over), share(strong), brightest);
    }
    Ok(())
}
