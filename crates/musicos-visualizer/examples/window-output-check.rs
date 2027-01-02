//! Reads back the last pass: HDR keeps ordinary tones, and flat bands dissolve.
use musicos_visualizer::{
    gpu::Gpu,
    renderer::{Finish, Image, Presenter, OUTPUT},
};
fn read(gpu: &Gpu, image: &Image, pixel: u32) -> anyhow::Result<Vec<u8>> {
    let row = (image.width * pixel).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * image.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        image.texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(image.height),
            },
        },
        image.texture.size(),
    );
    gpu.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::Wait)?;
    let mapped = buffer.slice(..).get_mapped_range();
    Ok(mapped
        .chunks_exact(row as usize)
        .flat_map(|line| line[..(image.width * pixel) as usize].to_vec())
        .collect())
}
fn half(bytes: &[u8]) -> f32 {
    let bits = u16::from_le_bytes([bytes[0], bytes[1]]);
    let (exponent, fraction) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    if exponent == 0 {
        fraction * 2_f32.powi(-24)
    } else {
        (1. + fraction / 1024.) * 2_f32.powi(exponent - 15)
    }
}
fn encode(value: f32) -> [u8; 2] {
    // Positive, normal half floats are enough for this fixture.
    if value <= 0. {
        return [0; 2];
    }
    let exponent = value.log2().floor();
    let fraction = (value / exponent.exp2() - 1.) * 1024.;
    ((((exponent as i32 + 15) as u16) << 10) | fraction.round() as u16).to_le_bytes()
}
fn fill(gpu: &Gpu, image: &Image, color: impl Fn(u32, u32) -> f32) {
    let bytes: Vec<u8> = (0..image.height)
        .flat_map(|y| (0..image.width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let v = encode(color(x, y));
            let one = encode(1.);
            [v, v, v, one].concat()
        })
        .collect();
    gpu.queue.write_texture(
        image.texture.as_image_copy(),
        &bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(image.width * 8),
            rows_per_image: Some(image.height),
        },
        image.texture.size(),
    );
}
fn main() -> anyhow::Result<()> {
    let gpu = pollster::block_on(Gpu::new(None, Gpu::instance()))?;
    let source = Image::output(&gpu.device, 256, 64);
    let hdr = Presenter::new(&gpu.device, OUTPUT);
    let wide = Image::output(&gpu.device, 256, 64);
    // Mostly mid-gray, with one small patch the preset drove far above white.
    fill(&gpu, &source, |x, y| {
        if x < 16 && y < 16 {
            2.5
        } else if x < 32 {
            0.
        } else {
            0.5
        }
    });
    let frame = Finish::Extended { frame: 7, peak: 4. };
    hdr.draw_finished(&gpu, &wide.view, [&source; 2], 0., 1., None, frame);
    let bytes = read(&gpu, &wide, 8)?;
    let at = |x: usize, y: usize| half(&bytes[(y * 256 + x) * 8..]);
    println!("patch {:.3}, mid {:.4}, black {:.5}", at(4, 4), at(160, 40), at(24, 40));
    assert!(at(4, 4) > 2. && at(4, 4) <= 4.01);
    assert!((at(160, 40) - 0.2140).abs() < 0.008);
    assert_eq!(at(24, 40), 0.);
    // A slow 8-bit ramp, 16 pixels per step: every step is a visible band.
    let gray = |x: u32| (40 + x / 16) as f32 / 255.;
    fill(&gpu, &source, |x, _| gray(x));
    let standard = Presenter::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let window = Image::new(&gpu.device, 256, 64);
    let step = |finish| -> anyhow::Result<f32> {
        standard.draw_finished(&gpu, &window.view, [&source; 2], 0., 1., None, finish);
        let bytes = read(&gpu, &window, 4)?;
        let column = |x: usize| {
            (0..64).map(|y| f32::from(bytes[(y * 256 + x) * 4])).sum::<f32>() / 64.
        };
        // Largest jump between neighboring columns, away from the picture's edge.
        Ok((32..224).map(|x| (column(x) - column(x - 1)).abs()).fold(0., f32::max))
    };
    let (banded, smooth) = (step(Finish::Exact)?, step(Finish::Standard { frame: 7 })?);
    println!("largest step between columns: {banded:.2} before, {smooth:.2} after");
    assert!(banded > 0.99 && smooth < 0.6);
    Ok(())
}
