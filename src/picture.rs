//! Draws the water without a window and saves it, to look at a change:
//! `cargo test --release -- --ignored`. The pictures are target/picture-*.png.

use crate::gpu::Gpu;
use crate::options::{Options, QUALITIES};
use crate::sim::{STEP, Tank};

const WIDTH: u32 = 1720;
const HEIGHT: u32 = 720;
const SECONDS: f32 = 20.0;

fn picture(gpu: &Gpu, options: &Options, step: f32, brightness: f64) -> Vec<u8> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut tank = Tank::new(gpu, options, (WIDTH, HEIGHT), format, 7);
    for i in 0..(SECONDS / step) as u32 {
        tank.step(gpu, step);
        if i % 60 == 59 {
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
        }
    }

    let size = wgpu::Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    tank.draw(gpu, &target.create_view(&Default::default()), brightness);

    let row = (WIDTH * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * HEIGHT),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        size,
    );
    gpu.queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    let data = buffer.slice(..).get_mapped_range().expect("readback");
    data.chunks(row as usize)
        .flat_map(|line| &line[..(WIDTH * 4) as usize])
        .copied()
        .collect()
}

#[test]
#[ignore = "needs a graphics card, and is for looking at"]
fn every_quality_draws_ink() {
    let gpu = Gpu::new().unwrap();
    let plugged = QUALITIES.iter().map(|q| (q, q.name, STEP, 1.0));
    let battery = (&QUALITIES[0], "Battery", 2.0 * STEP, 0.65);
    for (quality, name, step, brightness) in plugged.chain([battery]) {
        let options = Options {
            quality: quality.name.to_string(),
            ..Options::default()
        };
        let pixels = picture(&gpu, &options, step, brightness);
        gpu.check().unwrap();
        // Clear water is nearly black.
        let inked = pixels
            .chunks(4)
            .filter(|p| p[..3].iter().any(|&c| c > 60))
            .count();
        assert!(
            inked > (WIDTH * HEIGHT / 50) as usize,
            "{name} drew {inked}"
        );

        let path = format!(
            "{}/target/picture-{}.png",
            env!("CARGO_MANIFEST_DIR"),
            name.to_lowercase()
        );
        let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        let mut png = png::Encoder::new(file, WIDTH, HEIGHT);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
}
