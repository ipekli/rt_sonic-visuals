//! The particles and their trail, on the graphics card.

use std::error::Error;

use crate::scenes::Species;

/// What the shaders know of a video frame: `Frame` of common.wgsl, where the fields are explained.
/// Lengths are in units, 1080 over the height of the wall; [`Simulation::draw`] turns them into
/// pixels, and fills in `size` and `ids`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Frame {
    pub size: [f32; 4],
    pub time: [f32; 4],
    pub music: [f32; 4],
    pub look: [f32; 4],
    pub ids: [u32; 4],
    pub a: Species,
    pub b: Species,
    pub waves: [[f32; 4]; 6],
    pub bursts: [[f32; 4]; 2],
    pub palette: [[f32; 4]; 4],
}

const TRAIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Bytes of a particle.
const PARTICLE_SIZE: u64 = 16;
/// Particles moved by a workgroup, and pixels along its side for the trail: as in the shaders.
const MOVE_GROUP: u32 = 256;
const TRAIL_GROUP: u32 = 8;
/// Particles per pixel for which the species were tuned.
const TUNED_DENSITY: f32 = 1.2;
/// Most particles a single dispatch can move.
pub const MAX_PARTICLES: u32 = 65535 * MOVE_GROUP;

/// Opens the graphics card, the one that drives `surface` if given.
pub fn open(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), Box<dyn Error>> {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: surface,
        ..Default::default()
    }))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        // the particles need a large buffer
        required_limits: adapter.limits(),
        ..Default::default()
    }))?;
    Ok((adapter, device, queue))
}

/// A wall full of particles.
pub struct Simulation {
    width: u32,
    height: u32,
    particles: u32,
    frame: wgpu::Buffer,
    moving: wgpu::ComputePipeline,
    trail: wgpu::ComputePipeline,
    display: wgpu::RenderPipeline,
    /// Bindings of the three shaders, for even and odd steps: the two trail textures swap roles.
    move_groups: [wgpu::BindGroup; 2],
    trail_groups: [wgpu::BindGroup; 2],
    display_groups: [wgpu::BindGroup; 2],
    step: u32,
}

impl Simulation {
    /// Creates `particles` particles on a wall of `width` x `height` pixels, to be shown on a
    /// texture of format `output`.
    pub fn new(
        device: &wgpu::Device,
        output: wgpu::TextureFormat,
        (width, height): (u32, u32),
        particles: u32,
    ) -> Self {
        let particles = particles.clamp(1, MAX_PARTICLES);
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let frame = buffer(
            "frame",
            size_of::<Frame>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let storage = wgpu::BufferUsages::STORAGE;
        let particle_buffer = buffer("particles", u64::from(particles) * PARTICLE_SIZE, storage);
        let counts = buffer("counts", u64::from(width) * u64::from(height) * 4, storage);
        let trails = ["trail 0", "trail 1"].map(|label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: TRAIL_FORMAT,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let module = |label, source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(
                    [include_str!("shaders/common.wgsl"), source]
                        .concat()
                        .into(),
                ),
            })
        };
        let compute = |label, entry_point, module: &wgpu::ShaderModule| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: None,
                module,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let moving = compute(
            "move",
            "move_particles",
            &module("move", include_str!("shaders/move.wgsl")),
        );
        let trail = compute(
            "trail",
            "update_trail",
            &module("trail", include_str!("shaders/trail.wgsl")),
        );
        let display_module = module("display", include_str!("shaders/display.wgsl"));
        let display = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("display"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &display_module,
                entry_point: Some("cover"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &display_module,
                entry_point: Some("colour"),
                compilation_options: Default::default(),
                targets: &[Some(output.into())],
            }),
            multiview_mask: None,
            cache: None,
        });

        let group = |label, layout: wgpu::BindGroupLayout, resources: &[wgpu::BindingResource]| {
            let entries: Vec<_> = (0..)
                .zip(resources)
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding,
                    resource: resource.clone(),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &layout,
                entries: &entries,
            })
        };
        let view = wgpu::BindingResource::TextureView;
        let move_groups = [0, 1].map(|old| {
            group(
                "move",
                moving.get_bind_group_layout(0),
                &[
                    frame.as_entire_binding(),
                    particle_buffer.as_entire_binding(),
                    counts.as_entire_binding(),
                    view(&trails[old]),
                ],
            )
        });
        let trail_groups = [0, 1].map(|old| {
            group(
                "trail",
                trail.get_bind_group_layout(0),
                &[
                    frame.as_entire_binding(),
                    counts.as_entire_binding(),
                    view(&trails[old]),
                    view(&trails[1 - old]),
                ],
            )
        });
        let display_groups = [0, 1].map(|latest| {
            group(
                "display",
                display.get_bind_group_layout(0),
                &[
                    frame.as_entire_binding(),
                    view(&trails[latest]),
                    wgpu::BindingResource::Sampler(&sampler),
                ],
            )
        });

        Self {
            width,
            height,
            particles,
            frame,
            moving,
            trail,
            display,
            move_groups,
            trail_groups,
            display_groups,
            step: 0,
        }
    }

    /// Scatters the particles again at the next step.
    pub fn scatter(&mut self) {
        self.step = 0;
    }

    /// Moves the particles by one step if `advance`, then draws the wall on `output`.
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        output: &wgpu::TextureView,
        frame: Frame,
        advance: bool,
    ) {
        let scale = self.height as f32 / 1080.0;
        let to_pixels =
            |[x, y, radius, last]: [f32; 4]| [x * scale, y * scale, radius * scale, last];
        let density = self.particles as f32 / (self.width * self.height) as f32;
        // fewer particles leave more trail each: the count changes the grain, not the behaviour
        let weight = (TUNED_DENSITY / density).sqrt();
        queue.write_buffer(
            &self.frame,
            0,
            bytemuck::bytes_of(&Frame {
                size: [self.width as f32, self.height as f32, scale, weight],
                ids: [self.particles, self.step, u32::from(self.step == 0), 0],
                waves: frame.waves.map(to_pixels),
                bursts: frame.bursts.map(to_pixels),
                ..frame
            }),
        );

        let mut encoder = device.create_command_encoder(&Default::default());
        if advance {
            let old = (self.step % 2) as usize;
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.moving);
            pass.set_bind_group(0, &self.move_groups[old], &[]);
            pass.dispatch_workgroups(self.particles.div_ceil(MOVE_GROUP), 1, 1);
            pass.set_pipeline(&self.trail);
            pass.set_bind_group(0, &self.trail_groups[old], &[]);
            pass.dispatch_workgroups(
                self.width.div_ceil(TRAIL_GROUP),
                self.height.div_ceil(TRAIL_GROUP),
                1,
            );
            drop(pass);
            // even after years of steps, 0 only comes back with `scatter`
            self.step = self.step.checked_add(1).unwrap_or(2);
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("display"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.display);
        pass.set_bind_group(0, &self.display_groups[(self.step % 2) as usize], &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        queue.submit([encoder.finish()]);
    }
}
