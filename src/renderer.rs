use std::borrow::Cow;

use crate::camera::Camera;
use crate::fractal::{FractalParams, LightParams, LookParams, RenderSettings};

const COMMON_SRC: &str = include_str!("shaders/common.wgsl");
const RAYMARCH_SRC: &str = include_str!("shaders/raymarch.wgsl");
const VOXEL_SRC: &str = include_str!("shaders/voxel.wgsl");
const VOXEL_BAKE_SRC: &str = include_str!("shaders/voxel_bake.wgsl");
const TONEMAP_SRC: &str = include_str!("shaders/tonemap.wgsl");

pub const ACCUM_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const EXPORT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// z-slices baked per frame; full grid finishes in res/BAKE_SLAB frames.
pub const BAKE_SLAB: u32 = 64;

/// GPU uniform block. Field order/layout must match `Params` in common.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct RawParams {
    pub cam_pos: [f32; 4],
    pub cam_right: [f32; 4],
    pub cam_up: [f32; 4],
    pub cam_fwd: [f32; 4],
    pub resolution: [f32; 4],
    pub fractal: [f32; 4],
    pub julia: [f32; 4],
    pub boxp: [f32; 4],
    pub light: [f32; 4],
    pub light_color: [f32; 4],
    pub render: [f32; 4],
    pub shading: [f32; 4],
    pub colorp: [f32; 4],
    pub glowfog: [f32; 4],
    pub post: [f32; 4],
    pub jitter: [f32; 4],
    pub voxel: [f32; 4],
}

pub fn halton(mut i: u32, b: u32) -> f32 {
    let mut f = 1.0f32;
    let mut r = 0.0f32;
    while i > 0 {
        f /= b as f32;
        r += f * (i % b) as f32;
        i /= b;
    }
    r
}

/// Everything the shaders need to know about the scene this frame.
pub struct SceneState<'a> {
    pub cam: &'a Camera,
    pub fractal: &'a FractalParams,
    pub look: &'a LookParams,
    pub light: &'a LightParams,
    pub rset: &'a RenderSettings,
    pub voxel_res: u32,
    pub voxel_shadows: bool,
    pub time: f32,
}

pub fn build_params(
    s: &SceneState,
    render_w: u32,
    render_h: u32,
    out_w: u32,
    out_h: u32,
    sample: u32,
    bake_z: u32,
) -> RawParams {
    let (right, up, fwd) = s.cam.basis();
    let pos = s.cam.pos;
    let tanf = (s.cam.fov_deg.to_radians() * 0.5).tan();
    let (jx, jy) = if sample == 0 {
        (0.0, 0.0)
    } else {
        (halton(sample + 1, 2) - 0.5, halton(sample + 1, 3) - 0.5)
    };
    let ldir = s.light.dir();
    let f = s.fractal;
    let lk = s.look;
    let lt = s.light;
    let rs = s.rset;

    RawParams {
        cam_pos: [pos.x, pos.y, pos.z, tanf],
        cam_right: [right.x, right.y, right.z, render_w as f32 / render_h as f32],
        cam_up: [up.x, up.y, up.z, s.time],
        cam_fwd: [fwd.x, fwd.y, fwd.z, 0.0],
        resolution: [
            render_w as f32,
            render_h as f32,
            1.0 / render_w as f32,
            1.0 / render_h as f32,
        ],
        fractal: [f.power, f.iterations as f32, f.bailout, f.kind as u32 as f32],
        julia: [f.julia_c.x, f.julia_c.y, f.julia_c.z, f.julia as u32 as f32],
        boxp: [f.box_scale, f.box_min_radius, f.box_fold, f.bounds()],
        light: [ldir.x, ldir.y, ldir.z, lt.intensity],
        light_color: [lt.color[0], lt.color[1], lt.color[2], lt.ambient],
        render: [rs.max_steps as f32, rs.de_stop, rs.max_dist, rs.step_scale],
        shading: [lt.ao, lt.shadow_soft, lt.specular, lt.rim],
        colorp: [
            lk.palette as f32,
            lk.color_shift,
            lk.saturation,
            lk.trap_scale,
        ],
        glowfog: [
            lk.glow,
            lk.fog,
            lk.bg_brightness,
            lk.reflections as u32 as f32,
        ],
        post: [lk.exposure, lk.vignette, lk.grain, 0.0],
        jitter: [jx, jy, out_w as f32, out_h as f32],
        voxel: [
            s.voxel_res as f32,
            bake_z as f32,
            s.voxel_shadows as u32 as f32,
            0.0,
        ],
    }
}

fn make_module(device: &wgpu::Device, label: &str, body: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(Cow::Owned(format!("{COMMON_SRC}\n{body}"))),
    })
}

/// Averaging blend: out = src * C + dst * (1 - C), with C set per-pass to
/// 1/(sample_index + 1). Turns the accumulation target into a running mean.
fn accum_blend() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Constant,
            dst_factor: wgpu::BlendFactor::OneMinusConstant,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::Zero,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

pub struct Renderer {
    pub params_buf: wgpu::Buffer,
    params_bg: wgpu::BindGroup,

    raymarch_pipeline: wgpu::RenderPipeline,
    voxel_pipeline: wgpu::RenderPipeline,
    bake_pipeline: wgpu::ComputePipeline,
    tonemap_surface: wgpu::RenderPipeline,
    tonemap_export: wgpu::RenderPipeline,

    tonemap_bgl: wgpu::BindGroupLayout,
    voxel_read_bgl: wgpu::BindGroupLayout,
    voxel_write_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,

    pub voxel_res: u32,
    voxel_buf: wgpu::Buffer,
    voxel_read_bg: wgpu::BindGroup,
    voxel_write_bg: wgpu::BindGroup,

    accum_view: wgpu::TextureView,
    tonemap_bg: wgpu::BindGroup,
    pub accum_size: (u32, u32),
}

impl Renderer {
    pub fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
        let params_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("params"),
            size: std::mem::size_of::<RawParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let params_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("params bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let params_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("params bg"),
            layout: &params_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params_buf.as_entire_binding(),
            }],
        });

        let storage_bgl = |read_only: bool, visibility: wgpu::ShaderStages, label: &str| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            })
        };
        let voxel_read_bgl = storage_bgl(true, wgpu::ShaderStages::FRAGMENT, "voxel read bgl");
        let voxel_write_bgl = storage_bgl(false, wgpu::ShaderStages::COMPUTE, "voxel write bgl");

        let tonemap_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tonemap bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let raymarch_mod = make_module(device, "raymarch", RAYMARCH_SRC);
        let voxel_mod = make_module(device, "voxel", VOXEL_SRC);
        let bake_mod = make_module(device, "voxel bake", VOXEL_BAKE_SRC);
        let tonemap_mod = make_module(device, "tonemap", TONEMAP_SRC);

        let fractal_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("raymarch layout"),
            bind_group_layouts: &[&params_bgl],
            push_constant_ranges: &[],
        });
        let voxel_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("voxel layout"),
            bind_group_layouts: &[&params_bgl, &voxel_read_bgl],
            push_constant_ranges: &[],
        });
        let bake_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bake layout"),
            bind_group_layouts: &[&params_bgl, &voxel_write_bgl],
            push_constant_ranges: &[],
        });
        let tonemap_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tonemap layout"),
            bind_group_layouts: &[&params_bgl, &tonemap_bgl],
            push_constant_ranges: &[],
        });

        let fullscreen_pipeline = |label: &str,
                                   layout: &wgpu::PipelineLayout,
                                   module: &wgpu::ShaderModule,
                                   format: wgpu::TextureFormat,
                                   blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let raymarch_pipeline = fullscreen_pipeline(
            "raymarch",
            &fractal_layout,
            &raymarch_mod,
            ACCUM_FORMAT,
            Some(accum_blend()),
        );
        let voxel_pipeline = fullscreen_pipeline(
            "voxel",
            &voxel_layout,
            &voxel_mod,
            ACCUM_FORMAT,
            Some(accum_blend()),
        );
        let tonemap_surface = fullscreen_pipeline(
            "tonemap surface",
            &tonemap_layout,
            &tonemap_mod,
            surface_format,
            None,
        );
        let tonemap_export = fullscreen_pipeline(
            "tonemap export",
            &tonemap_layout,
            &tonemap_mod,
            EXPORT_FORMAT,
            None,
        );

        let bake_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("voxel bake"),
            layout: Some(&bake_layout),
            module: &bake_mod,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        let voxel_res = 192;
        let (voxel_buf, voxel_read_bg, voxel_write_bg) = Self::make_voxel_buffer(
            device,
            &voxel_read_bgl,
            &voxel_write_bgl,
            voxel_res,
        );

        let (accum_view, tonemap_bg) =
            Self::make_accum(device, &tonemap_bgl, &sampler, 1280, 800);

        Self {
            params_buf,
            params_bg,
            raymarch_pipeline,
            voxel_pipeline,
            bake_pipeline,
            tonemap_surface,
            tonemap_export,
            tonemap_bgl,
            voxel_read_bgl,
            voxel_write_bgl,
            sampler,
            voxel_res,
            voxel_buf,
            voxel_read_bg,
            voxel_write_bg,
            accum_view,
            tonemap_bg,
            accum_size: (1280, 800),
        }
    }

    fn make_voxel_buffer(
        device: &wgpu::Device,
        read_bgl: &wgpu::BindGroupLayout,
        write_bgl: &wgpu::BindGroupLayout,
        res: u32,
    ) -> (wgpu::Buffer, wgpu::BindGroup, wgpu::BindGroup) {
        assert!(res % 64 == 0, "voxel res must be a multiple of 64");
        let size = (res as u64).pow(3); // one byte per cell, packed in u32s
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("voxel grid"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let read_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("voxel read bg"),
            layout: read_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buf.as_entire_binding(),
            }],
        });
        let write_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("voxel write bg"),
            layout: write_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buf.as_entire_binding(),
            }],
        });
        (buf, read_bg, write_bg)
    }

    fn make_accum(
        device: &wgpu::Device,
        tonemap_bgl: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        w: u32,
        h: u32,
    ) -> (wgpu::TextureView, wgpu::BindGroup) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("accum"),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: ACCUM_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tonemap bg"),
            layout: tonemap_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        (view, bg)
    }

    pub fn resize_accum(&mut self, device: &wgpu::Device, w: u32, h: u32) {
        if self.accum_size == (w, h) {
            return;
        }
        let (view, bg) = Self::make_accum(device, &self.tonemap_bgl, &self.sampler, w, h);
        self.accum_view = view;
        self.tonemap_bg = bg;
        self.accum_size = (w, h);
    }

    pub fn set_voxel_res(&mut self, device: &wgpu::Device, res: u32) {
        if self.voxel_res == res {
            return;
        }
        let (buf, read_bg, write_bg) =
            Self::make_voxel_buffer(device, &self.voxel_read_bgl, &self.voxel_write_bgl, res);
        self.voxel_buf = buf;
        self.voxel_read_bg = read_bg;
        self.voxel_write_bg = write_bg;
        self.voxel_res = res;
    }

    pub fn clear_voxels(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.clear_buffer(&self.voxel_buf, 0, None);
    }

    /// Dispatch one z-slab of the voxel bake. `P.voxel.y` must already hold
    /// the slab offset.
    pub fn bake_slab(&self, encoder: &mut wgpu::CommandEncoder, slab_slices: u32) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("voxel bake"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.bake_pipeline);
        pass.set_bind_group(0, &self.params_bg, &[]);
        pass.set_bind_group(1, &self.voxel_write_bg, &[]);
        // workgroup_size(8, 8, 4); x covers res/4 packed words
        pass.dispatch_workgroups(self.voxel_res / 32, self.voxel_res / 8, slab_slices / 4);
    }

    fn fractal_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        sample_index: u32,
        voxel_mode: bool,
    ) {
        let alpha = 1.0 / (sample_index as f64 + 1.0);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("fractal"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        if voxel_mode {
            pass.set_pipeline(&self.voxel_pipeline);
            pass.set_bind_group(0, &self.params_bg, &[]);
            pass.set_bind_group(1, &self.voxel_read_bg, &[]);
        } else {
            pass.set_pipeline(&self.raymarch_pipeline);
            pass.set_bind_group(0, &self.params_bg, &[]);
        }
        pass.set_blend_constant(wgpu::Color {
            r: alpha,
            g: alpha,
            b: alpha,
            a: alpha,
        });
        pass.draw(0..3, 0..1);
    }

    fn tonemap_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        accum_bg: &wgpu::BindGroup,
        target: &wgpu::TextureView,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tonemap"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.params_bg, &[]);
        pass.set_bind_group(1, accum_bg, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Encode the viewport frame: fractal sample into the accumulation
    /// target, then tonemap-resolve onto the surface.
    pub fn frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
        sample_index: u32,
        voxel_mode: bool,
    ) {
        self.fractal_pass(encoder, &self.accum_view, sample_index, voxel_mode);
        self.tonemap_pass(encoder, &self.tonemap_surface, &self.tonemap_bg, surface_view);
    }

    /// Offscreen render used by screenshots and animation export. Accumulates
    /// `params_per_sample.len()` jittered samples at (w, h), tonemaps, reads
    /// back, and returns tightly packed RGBA8 bytes (sRGB-encoded).
    pub fn render_offscreen(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        w: u32,
        h: u32,
        voxel_mode: bool,
        params_per_sample: &[RawParams],
    ) -> Vec<u8> {
        let (accum_view, accum_bg) =
            Self::make_accum(device, &self.tonemap_bgl, &self.sampler, w, h);

        let export_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("export"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: EXPORT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let export_view = export_tex.create_view(&Default::default());

        for (i, params) in params_per_sample.iter().enumerate() {
            queue.write_buffer(&self.params_buf, 0, bytemuck::bytes_of(params));
            let mut encoder = device.create_command_encoder(&Default::default());
            self.fractal_pass(&mut encoder, &accum_view, i as u32, voxel_mode);
            queue.submit([encoder.finish()]);
        }

        // tonemap with the last sample's params (post/jitter fields are what
        // matter here and are identical across samples)
        let mut encoder = device.create_command_encoder(&Default::default());
        self.tonemap_pass(&mut encoder, &self.tonemap_export, &accum_bg, &export_view);

        let bytes_per_row_unpadded = w * 4;
        let bytes_per_row = bytes_per_row_unpadded.div_ceil(256) * 256;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (bytes_per_row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &export_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .expect("map_async callback dropped")
            .expect("buffer map failed");

        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h {
            let start = (row * bytes_per_row) as usize;
            out.extend_from_slice(&data[start..start + bytes_per_row_unpadded as usize]);
        }
        drop(data);
        readback.unmap();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    /// Headless smoke test: builds every pipeline so naga validates all WGSL,
    /// then runs one offscreen sample of each render mode end to end.
    #[test]
    fn shaders_compile_and_render() {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(
            instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .expect("no GPU adapter for test");
        let (device, queue) = pollster::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor::default(), None),
        )
        .expect("no device");
        device.on_uncaptured_error(Box::new(|e| panic!("wgpu validation error: {e}")));

        let renderer = Renderer::new(&device, wgpu::TextureFormat::Bgra8UnormSrgb);

        let mut params = RawParams::zeroed();
        params.cam_pos = [0.0, 1.0, -2.5, 0.6];
        params.cam_right = [1.0, 0.0, 0.0, 1.0];
        params.cam_up = [0.0, 1.0, 0.0, 0.0];
        params.cam_fwd = [0.0, -0.37, 0.93, 0.0];
        params.resolution = [64.0, 64.0, 1.0 / 64.0, 1.0 / 64.0];
        params.fractal = [8.0, 10.0, 4.0, 0.0];
        params.boxp = [2.2, 0.5, 1.0, 1.5];
        params.light = [0.3, 0.8, -0.5, 2.0];
        params.light_color = [1.0, 0.95, 0.85, 0.2];
        params.render = [80.0, 0.8, 40.0, 0.9];
        params.shading = [1.0, 16.0, 0.5, 0.3];
        params.colorp = [0.0, 0.0, 1.0, 1.2];
        params.glowfog = [0.3, 0.04, 1.0, 0.0];
        params.post = [1.0, 0.3, 0.5, 0.0];
        params.jitter = [0.0, 0.0, 64.0, 64.0];
        params.voxel = [64.0, 0.0, 1.0, 0.0];

        // bake the (64³) voxel grid in one slab
        queue.write_buffer(&renderer.params_buf, 0, bytemuck::bytes_of(&params));
        let mut encoder = device.create_command_encoder(&Default::default());
        renderer.clear_voxels(&mut encoder);
        renderer.bake_slab(&mut encoder, 64);
        queue.submit([encoder.finish()]);

        // one sample of each mode
        let img = renderer.render_offscreen(&device, &queue, 64, 64, false, &[params]);
        assert_eq!(img.len(), 64 * 64 * 4);
        let img = renderer.render_offscreen(&device, &queue, 64, 64, true, &[params]);
        assert_eq!(img.len(), 64 * 64 * 4);

        let _ = device.poll(wgpu::Maintain::Wait);
    }

    /// Renders every preset to target/previews/*.png for eyeballing.
    /// Run with: cargo test render_preset_previews -- --ignored
    #[test]
    #[ignore]
    fn render_preset_previews() {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(
            instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .expect("no GPU adapter for test");
        let (device, queue) = pollster::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor::default(), None),
        )
        .expect("no device");
        device.on_uncaptured_error(Box::new(|e| panic!("wgpu validation error: {e}")));

        let mut renderer = Renderer::new(&device, wgpu::TextureFormat::Bgra8UnormSrgb);
        std::fs::create_dir_all("target/previews").unwrap();

        let (w, h) = (640u32, 400u32);
        let rset = RenderSettings::default();

        for (i, preset) in crate::fractal::presets().iter().enumerate() {
            let mut cam = Camera::default();
            cam.look_at(preset.cam_pos, preset.cam_target);
            cam.fov_deg = preset.fov;
            let scene = SceneState {
                cam: &cam,
                fractal: &preset.fractal,
                look: &preset.look,
                light: &preset.light,
                rset: &rset,
                voxel_res: 192,
                voxel_shadows: true,
                time: 1.0,
            };
            let params: Vec<RawParams> = (0..8)
                .map(|s| build_params(&scene, w, h, w, h, s, 0))
                .collect();
            let rgba = renderer.render_offscreen(&device, &queue, w, h, false, &params);
            image::RgbaImage::from_raw(w, h, rgba)
                .unwrap()
                .save(format!("target/previews/{i:02}_{}.png", preset.name.replace(' ', "_")))
                .unwrap();
        }

        // voxel-mode preview of the classic bulb
        renderer.set_voxel_res(&device, 192);
        let presets = crate::fractal::presets();
        let preset = &presets[0];
        let mut cam = Camera::default();
        cam.look_at(preset.cam_pos, preset.cam_target);
        cam.fov_deg = preset.fov;
        let scene = SceneState {
            cam: &cam,
            fractal: &preset.fractal,
            look: &preset.look,
            light: &preset.light,
            rset: &rset,
            voxel_res: 192,
            voxel_shadows: true,
            time: 1.0,
        };
        let mut z = 0;
        while z < 192 {
            let p = build_params(&scene, w, h, w, h, 0, z);
            queue.write_buffer(&renderer.params_buf, 0, bytemuck::bytes_of(&p));
            let mut encoder = device.create_command_encoder(&Default::default());
            if z == 0 {
                renderer.clear_voxels(&mut encoder);
            }
            renderer.bake_slab(&mut encoder, BAKE_SLAB);
            queue.submit([encoder.finish()]);
            z += BAKE_SLAB;
        }
        let params: Vec<RawParams> = (0..8)
            .map(|s| build_params(&scene, w, h, w, h, s, 0))
            .collect();
        let rgba = renderer.render_offscreen(&device, &queue, w, h, true, &params);
        image::RgbaImage::from_raw(w, h, rgba)
            .unwrap()
            .save("target/previews/99_voxel_mode.png")
            .unwrap();

        let _ = device.poll(wgpu::Maintain::Wait);
    }

    /// Renders the curated README hero shots to assets/.
    /// Run with: cargo test render_readme_shots -- --ignored
    #[test]
    #[ignore]
    fn render_readme_shots() {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(
            instance.request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .expect("no GPU adapter for test");
        let (device, queue) = pollster::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor::default(), None),
        )
        .expect("no device");
        device.on_uncaptured_error(Box::new(|e| panic!("wgpu validation error: {e}")));

        let mut renderer = Renderer::new(&device, wgpu::TextureFormat::Bgra8UnormSrgb);
        std::fs::create_dir_all("assets").unwrap();

        let (w, h) = (1280u32, 800u32);
        let samples = 48u32;
        let rset = RenderSettings {
            max_steps: 320,
            ..Default::default()
        };
        let presets = crate::fractal::presets();

        // (preset index, output file, camera zoom toward target)
        let shots = [
            (0usize, "mandelbulb.png", 1.0f32),
            (1, "molten_julia.png", 1.0),
            (5, "negabox_reactor.png", 1.0),
            (7, "sierpinski_spire.png", 1.0),
            (8, "kleinian_dreams.png", 1.0),
        ];

        for (idx, file, zoom) in shots {
            let preset = &presets[idx];
            let mut cam = Camera::default();
            let pos = preset.cam_target + (preset.cam_pos - preset.cam_target) * zoom;
            cam.look_at(pos, preset.cam_target);
            cam.fov_deg = preset.fov;
            let scene = SceneState {
                cam: &cam,
                fractal: &preset.fractal,
                look: &preset.look,
                light: &preset.light,
                rset: &rset,
                voxel_res: 192,
                voxel_shadows: true,
                time: 1.0,
            };
            let params: Vec<RawParams> = (0..samples)
                .map(|s| build_params(&scene, w, h, w, h, s, 0))
                .collect();
            let rgba = renderer.render_offscreen(&device, &queue, w, h, false, &params);
            image::RgbaImage::from_raw(w, h, rgba)
                .unwrap()
                .save(format!("assets/{file}"))
                .unwrap();
        }

        // voxel-mode shot: classic bulb, chunky grid, close enough that the
        // cubes read but the silhouette still shows
        let vres = 128u32;
        renderer.set_voxel_res(&device, vres);
        let preset = &presets[0];
        let mut cam = Camera::default();
        let pos = preset.cam_target + (preset.cam_pos - preset.cam_target) * 0.7;
        cam.look_at(pos, preset.cam_target);
        cam.fov_deg = preset.fov;
        let scene = SceneState {
            cam: &cam,
            fractal: &preset.fractal,
            look: &preset.look,
            light: &preset.light,
            rset: &rset,
            voxel_res: vres,
            voxel_shadows: true,
            time: 1.0,
        };
        let mut z = 0;
        while z < vres {
            let p = build_params(&scene, w, h, w, h, 0, z);
            queue.write_buffer(&renderer.params_buf, 0, bytemuck::bytes_of(&p));
            let mut encoder = device.create_command_encoder(&Default::default());
            if z == 0 {
                renderer.clear_voxels(&mut encoder);
            }
            renderer.bake_slab(&mut encoder, BAKE_SLAB);
            queue.submit([encoder.finish()]);
            z += BAKE_SLAB;
        }
        let params: Vec<RawParams> = (0..samples)
            .map(|s| build_params(&scene, w, h, w, h, s, 0))
            .collect();
        let rgba = renderer.render_offscreen(&device, &queue, w, h, true, &params);
        image::RgbaImage::from_raw(w, h, rgba)
            .unwrap()
            .save("assets/voxel_mode.png")
            .unwrap();

        let _ = device.poll(wgpu::Maintain::Wait);
    }
}
