//! Renders the demo without a window: raw RGBA frames, 1920x1080 at 60 fps, on stdout.
//!
//! `cargo run --release --example offline -- <seconds> [millions of particles] | ffmpeg -f rawvideo
//! -pix_fmt rgba -s 1920x1080 -r 60 -i - demo.mp4`

use std::error::Error;
use std::io::Write;
use std::time::{Duration, Instant};

use visuals::demo;
use visuals::gpu::{self, Simulation};
use visuals::show::Show;

const SIZE: (u32, u32) = (1920, 1080);
const DT: f32 = 1.0 / 60.0;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let seconds: f32 = args.next().ok_or("how many seconds?")?.parse()?;
    let millions: f32 = args.next().map_or(Ok(2.0), |m| m.parse())?;

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let (_, device, queue) = gpu::open(&instance, None)?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("output"),
        size: wgpu::Extent3d {
            width: SIZE.0,
            height: SIZE.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    let row = SIZE.0 * 4; // a multiple of 256, as copies need
    let pixels = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("pixels"),
        size: u64::from(row * SIZE.1),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let wait = || device.poll(wgpu::PollType::wait_indefinitely());

    let mut simulation = Simulation::new(&device, format, SIZE, (millions * 1e6) as u32);
    let mut show = Show::new(SIZE.0 as f32 / SIZE.1 as f32, demo::MIN_PEAK);
    let mut stdout = std::io::stdout().lock();
    let frames = (seconds / DT) as u32;
    let mut busy = Duration::ZERO;
    for i in 0..frames {
        let frame = show.update(&demo::reading(i as f32 * DT, DT), DT);
        let start = Instant::now();
        simulation.draw(&device, &queue, &view, frame, true);
        wait()?;
        busy += start.elapsed();

        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &pixels,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        queue.submit([encoder.finish()]);
        pixels.map_async(wgpu::MapMode::Read, .., |_| {});
        wait()?;
        stdout.write_all(&pixels.get_mapped_range(..)?)?;
        pixels.unmap();
    }
    eprintln!(
        "{:.1} ms per frame",
        busy.as_secs_f64() * 1e3 / f64::from(frames)
    );
    Ok(())
}
