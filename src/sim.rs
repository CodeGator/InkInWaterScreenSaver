//! GPU side: fields, compute passes and the final draw.

use crate::gpu::Gpu;
use crate::ink::{Globals, Inkwell};
use crate::options::Options;

const FIELD_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const STEP: f32 = 1.0 / 60.0;

struct Pipelines {
    advect_velocity: wgpu::ComputePipeline,
    forces: wgpu::ComputePipeline,
    divergence: wgpu::ComputePipeline,
    jacobi: wgpu::ComputePipeline,
    project: wgpu::ComputePipeline,
    advect_dye: wgpu::ComputePipeline,
    correct_dye: wgpu::ComputePipeline,
}

const DIMMED: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::Constant,
    dst_factor: wgpu::BlendFactor::Zero,
    operation: wgpu::BlendOperation::Add,
};

/// One tank of water. Each monitor gets its own.
pub struct Tank {
    pipes: Pipelines,
    draw: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    globals: wgpu::Buffer,
    // [0] holds the current value between steps.
    velocity: [wgpu::TextureView; 2],
    pressure: [wgpu::TextureView; 2],
    divergence: wgpu::TextureView,
    dye: [wgpu::TextureView; 3],
    sim_size: (u32, u32),
    dye_size: (u32, u32),
    aspect: f32,
    pressure_passes: usize,
    inkwell: Inkwell,
}

fn field(device: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FIELD_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default())
}

impl Tank {
    pub fn new(
        gpu: &Gpu,
        options: &Options,
        (width, height): (u32, u32),
        target: wgpu::TextureFormat,
        seed: u64,
    ) -> Tank {
        let quality = options.quality();
        let device = &gpu.device;
        let aspect = width.max(1) as f32 / height.max(1) as f32;
        let sized = |h: u32| (((h as f32 * aspect).round() as u32).clamp(8, 4096), h);
        let sim_size = sized(quality.water_rows);
        let dye_size = sized(height.clamp(180, quality.ink_rows));

        let fluid = device.create_shader_module(wgpu::include_wgsl!("fluid.wgsl"));
        let compute = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &fluid,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pipes = Pipelines {
            advect_velocity: compute("advect_velocity"),
            forces: compute("forces"),
            divergence: compute("divergence"),
            jacobi: compute("jacobi"),
            project: compute("project"),
            advect_dye: compute("advect_dye"),
            correct_dye: compute("correct_dye"),
        };

        let render = device.create_shader_module(wgpu::include_wgsl!("render.wgsl"));
        let draw = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("draw"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &render,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &render,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                // Scales what the shader writes by the brightness given when drawing.
                targets: &[Some(wgpu::ColorTargetState {
                    format: target,
                    blend: Some(wgpu::BlendState {
                        color: DIMMED,
                        alpha: wgpu::BlendComponent::REPLACE,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // New textures start zeroed, which is still, clear water.
        Tank {
            pipes,
            draw,
            sampler,
            globals,
            velocity: [field(device, sim_size), field(device, sim_size)],
            pressure: [field(device, sim_size), field(device, sim_size)],
            divergence: field(device, sim_size),
            dye: [
                field(device, dye_size),
                field(device, dye_size),
                field(device, dye_size),
            ],
            sim_size,
            dye_size,
            aspect,
            pressure_passes: quality.pressure_passes,
            inkwell: Inkwell::new(seed, options),
        }
    }

    /// Advance the water by `seconds`, normally `STEP`.
    pub fn step(&mut self, gpu: &Gpu, seconds: f32) {
        let globals = self.inkwell.step(seconds, self.aspect);
        gpu.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let uniform = || (0, self.globals.as_entire_binding());
        let sampler = || (1, wgpu::BindingResource::Sampler(&self.sampler));
        fn tex(binding: u32, view: &wgpu::TextureView) -> (u32, wgpu::BindingResource<'_>) {
            (binding, wgpu::BindingResource::TextureView(view))
        }

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            let mut run = |pipe: &wgpu::ComputePipeline,
                           size: (u32, u32),
                           bindings: &[(u32, wgpu::BindingResource)]| {
                let entries: Vec<_> = bindings
                    .iter()
                    .map(|(binding, resource)| wgpu::BindGroupEntry {
                        binding: *binding,
                        resource: resource.clone(),
                    })
                    .collect();
                let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &pipe.get_bind_group_layout(0),
                    entries: &entries,
                });
                pass.set_pipeline(pipe);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(size.0.div_ceil(8), size.1.div_ceil(8), 1);
            };
            let p = &self.pipes;
            let [v0, v1] = &self.velocity;
            let [p0, p1] = &self.pressure;
            let [d0, d1, d2] = &self.dye;
            let s = self.sim_size;

            run(
                &p.advect_velocity,
                s,
                &[uniform(), sampler(), tex(2, v0), tex(5, v1)],
            );
            run(
                &p.forces,
                s,
                &[uniform(), sampler(), tex(2, v1), tex(3, d0), tex(5, v0)],
            );
            run(&p.divergence, s, &[tex(2, v0), tex(5, &self.divergence)]);
            // Even count, so the result lands back in p0 and seeds the next step.
            for i in 0..self.pressure_passes {
                let (from, to) = if i % 2 == 0 { (p0, p1) } else { (p1, p0) };
                run(
                    &p.jacobi,
                    s,
                    &[tex(2, from), tex(3, &self.divergence), tex(5, to)],
                );
            }
            run(&p.project, s, &[tex(2, p0), tex(3, v0), tex(5, v1)]);
            let dye = self.dye_size;
            run(
                &p.advect_dye,
                dye,
                &[uniform(), sampler(), tex(2, v1), tex(3, d0), tex(5, d1)],
            );
            run(
                &p.correct_dye,
                dye,
                &[
                    uniform(),
                    sampler(),
                    tex(2, v1),
                    tex(3, d0),
                    tex(4, d1),
                    tex(5, d2),
                ],
            );
        }
        gpu.queue.submit([encoder.finish()]);

        // Projected velocity and new dye become current.
        self.velocity.swap(0, 1);
        self.dye.swap(0, 2);
    }

    /// Draws the ink at a brightness from 0 to 1.
    pub fn draw(&self, gpu: &Gpu, target: &wgpu::TextureView, brightness: f64) {
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.draw.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.dye[0]),
                },
            ],
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.draw);
            pass.set_blend_constant(wgpu::Color {
                r: brightness,
                g: brightness,
                b: brightness,
                a: 1.0,
            });
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([encoder.finish()]);
    }
}
