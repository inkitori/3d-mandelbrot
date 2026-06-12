mod animation;
mod camera;
mod fractal;
mod renderer;
mod ui;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use animation::{CameraPath, Keyframe};
use camera::Camera;
use fractal::{
    cpu_de, presets, FractalKind, FractalParams, LightParams, LookParams, Preset, RenderSettings,
};
use renderer::{RawParams, Renderer, BAKE_SLAB};

pub const RES_OPTIONS: [(u32, u32, &str); 4] = [
    (1920, 1080, "1080p"),
    (2560, 1440, "1440p"),
    (3840, 2160, "4K"),
    (7680, 4320, "8K"),
];

pub const VOXEL_RES_OPTIONS: [u32; 6] = [64, 128, 192, 256, 320, 384];

pub struct ExportJob {
    pub frame: u32,
    pub total: u32,
    pub w: u32,
    pub h: u32,
}

/// Everything that, when changed, should restart progressive accumulation.
#[derive(PartialEq, Clone, Copy)]
struct Snapshot {
    fractal: FractalParams,
    look: LookParams,
    light: LightParams,
    rset: RenderSettings,
    voxel_mode: bool,
    voxel_res: u32,
    voxel_shadows: bool,
    cam_pos: Vec3,
    yaw: f32,
    pitch: f32,
    fov: f32,
}

pub struct App {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,

    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,

    pub cam: Camera,
    pub fractal: FractalParams,
    pub look: LookParams,
    pub light: LightParams,
    pub rset: RenderSettings,
    pub presets: Vec<Preset>,
    pub preset_idx: usize,

    pub voxel_mode: bool,
    pub voxel_res: u32,
    pub voxel_shadows: bool,
    bake_cursor: Option<u32>,

    pub show_ui: bool,
    pub show_help: bool,
    pub toasts: Vec<(String, Instant)>,

    keys: HashSet<KeyCode>,
    looking: bool,

    samples_done: u32,
    prev_snapshot: Option<Snapshot>,

    start: Instant,
    last_frame: Instant,
    pub fps: f32,
    pub de_dist: f32,

    pub demo: bool,
    pub demo_speed: f32,
    pub demo_morph: bool,
    demo_t: f32,
    demo_radius: f32,
    demo_base_power: f32,

    pub path: CameraPath,
    pub playing: bool,
    pub play_t: f32,

    pub shot_res_idx: usize,
    pub shot_samples: u32,
    pub req_screenshot: bool,

    pub export: Option<ExportJob>,
    pub export_dir: String,
    pub export_res_idx: usize,
    pub export_fps: u32,
    pub export_samples: u32,
    pub req_export: bool,
}

impl App {
    fn new(event_loop: &ActiveEventLoop) -> Self {
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("Mandelbulb — 3D Fractal Explorer")
                        .with_inner_size(LogicalSize::new(1500.0, 950.0)),
                )
                .expect("failed to create window"),
        );

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(window.clone())
            .expect("failed to create surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("no suitable GPU adapter found");
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: None,
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        ))
        .expect("failed to create device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let renderer = Renderer::new(&device, format);

        let egui_ctx = egui::Context::default();
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(2048),
        );
        let egui_renderer = egui_wgpu::Renderer::new(&device, format, None, 1, false);

        let mut app = Self {
            window,
            surface,
            device,
            queue,
            config,
            renderer,
            egui_ctx,
            egui_state,
            egui_renderer,
            cam: Camera::default(),
            fractal: FractalParams::default(),
            look: LookParams::default(),
            light: LightParams::default(),
            rset: RenderSettings::default(),
            presets: presets(),
            preset_idx: 0,
            voxel_mode: false,
            voxel_res: 192,
            voxel_shadows: true,
            bake_cursor: None,
            show_ui: true,
            show_help: false,
            toasts: Vec::new(),
            keys: HashSet::new(),
            looking: false,
            samples_done: 0,
            prev_snapshot: None,
            start: Instant::now(),
            last_frame: Instant::now(),
            fps: 60.0,
            de_dist: 1.0,
            demo: false,
            demo_speed: 1.0,
            demo_morph: false,
            demo_t: 0.0,
            demo_radius: 2.5,
            demo_base_power: 8.0,
            path: CameraPath::default(),
            playing: false,
            play_t: 0.0,
            shot_res_idx: 2,
            shot_samples: 48,
            req_screenshot: false,
            export: None,
            export_dir: "flythrough".to_string(),
            export_res_idx: 0,
            export_fps: 30,
            export_samples: 12,
            req_export: false,
        };
        app.apply_preset(0);
        app
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toasts.push((msg.into(), Instant::now()));
    }

    pub fn samples_display(&self) -> u32 {
        self.samples_done.max(1)
    }

    pub fn apply_preset(&mut self, idx: usize) {
        let p = &self.presets[idx];
        self.fractal = p.fractal;
        self.look = p.look;
        self.light = p.light;
        let (pos, target, fov) = (p.cam_pos, p.cam_target, p.fov);
        self.cam.look_at(pos, target);
        self.cam.fov_deg = fov;
        self.cam.stop();
        self.preset_idx = idx;
        self.samples_done = 0;
        if self.voxel_mode {
            self.start_bake();
        }
    }

    pub fn reset_camera(&mut self) {
        let p = &self.presets[self.preset_idx];
        let (pos, target, fov) = (p.cam_pos, p.cam_target, p.fov);
        self.cam.look_at(pos, target);
        self.cam.fov_deg = fov;
        self.cam.stop();
    }

    pub fn start_bake(&mut self) {
        self.bake_cursor = Some(0);
    }

    pub fn bake_progress(&self) -> Option<f32> {
        self.bake_cursor.map(|z| z as f32 / self.voxel_res as f32)
    }

    pub fn toggle_voxel_mode(&mut self) {
        self.voxel_mode = !self.voxel_mode;
        if self.voxel_mode {
            self.start_bake();
            self.toast("Voxel mode — baking grid…");
        } else {
            self.toast("Raymarch mode");
        }
    }

    pub fn toggle_demo(&mut self) {
        self.demo = !self.demo;
        if self.demo {
            let bounds = self.fractal.bounds();
            self.demo_radius = self.cam.pos.length().clamp(bounds * 1.3, bounds * 2.6);
            self.demo_base_power = self.fractal.power;
            self.demo_t = 0.0;
            self.playing = false;
            self.toast("Demo orbit — press O to stop");
        } else {
            self.fractal.power = self.demo_base_power;
        }
    }

    pub fn add_keyframe(&mut self) {
        self.path.keys.push(Keyframe {
            pos: self.cam.pos.to_array(),
            yaw: self.cam.yaw,
            pitch: self.cam.pitch,
            fov: self.cam.fov_deg,
        });
        self.toast(format!("Keyframe {} added", self.path.keys.len()));
    }

    pub fn save_path(&mut self) {
        match serde_json::to_string_pretty(&self.path) {
            Ok(json) => match std::fs::write("camera_path.json", json) {
                Ok(_) => self.toast("Saved camera_path.json"),
                Err(e) => self.toast(format!("Save failed: {e}")),
            },
            Err(e) => self.toast(format!("Serialize failed: {e}")),
        }
    }

    pub fn load_path(&mut self) {
        match std::fs::read_to_string("camera_path.json") {
            Ok(json) => match serde_json::from_str::<CameraPath>(&json) {
                Ok(p) => {
                    let n = p.keys.len();
                    self.path = p;
                    self.toast(format!("Loaded path ({n} keyframes)"));
                }
                Err(e) => self.toast(format!("Parse failed: {e}")),
            },
            Err(e) => self.toast(format!("Load failed: {e}")),
        }
    }

    fn build_params(
        &self,
        render_w: u32,
        render_h: u32,
        out_w: u32,
        out_h: u32,
        sample: u32,
        bake_z: u32,
    ) -> RawParams {
        let scene = renderer::SceneState {
            cam: &self.cam,
            fractal: &self.fractal,
            look: &self.look,
            light: &self.light,
            rset: &self.rset,
            voxel_res: self.voxel_res,
            voxel_shadows: self.voxel_shadows,
            time: self.start.elapsed().as_secs_f32(),
        };
        renderer::build_params(&scene, render_w, render_h, out_w, out_h, sample, bake_z)
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            fractal: self.fractal,
            look: self.look,
            light: self.light,
            rset: self.rset,
            voxel_mode: self.voxel_mode,
            voxel_res: self.voxel_res,
            voxel_shadows: self.voxel_shadows,
            cam_pos: self.cam.pos,
            yaw: self.cam.yaw,
            pitch: self.cam.pitch,
            fov: self.cam.fov_deg,
        }
    }

    /// Run all remaining bake slabs synchronously (used before offscreen
    /// renders in voxel mode so exports never show a half-baked grid).
    fn finish_bake_now(&mut self) {
        while let Some(z) = self.bake_cursor {
            let params = self.build_params(
                self.renderer.accum_size.0,
                self.renderer.accum_size.1,
                self.config.width,
                self.config.height,
                0,
                z,
            );
            self.queue
                .write_buffer(&self.renderer.params_buf, 0, bytemuck::bytes_of(&params));
            let mut encoder = self.device.create_command_encoder(&Default::default());
            if z == 0 {
                self.renderer.clear_voxels(&mut encoder);
            }
            self.renderer.bake_slab(&mut encoder, BAKE_SLAB);
            self.queue.submit([encoder.finish()]);
            let next = z + BAKE_SLAB;
            self.bake_cursor = if next >= self.voxel_res {
                None
            } else {
                Some(next)
            };
        }
    }

    fn save_png(&mut self, w: u32, h: u32, rgba: Vec<u8>, path: &std::path::Path) -> bool {
        match image::RgbaImage::from_raw(w, h, rgba) {
            Some(img) => match img.save(path) {
                Ok(_) => true,
                Err(e) => {
                    self.toast(format!("PNG save failed: {e}"));
                    false
                }
            },
            None => {
                self.toast("PNG buffer size mismatch");
                false
            }
        }
    }

    fn do_screenshot(&mut self) {
        let (w, h, label) = RES_OPTIONS[self.shot_res_idx];
        if self.voxel_mode {
            self.finish_bake_now();
        }
        let samples = self.shot_samples.max(1);
        let params: Vec<RawParams> = (0..samples)
            .map(|s| self.build_params(w, h, w, h, s, 0))
            .collect();
        let rgba =
            self.renderer
                .render_offscreen(&self.device, &self.queue, w, h, self.voxel_mode, &params);
        let _ = std::fs::create_dir_all("screenshots");
        let name = format!(
            "screenshots/fractal_{}.png",
            chrono::Local::now().format("%Y%m%d_%H%M%S")
        );
        if self.save_png(w, h, rgba, std::path::Path::new(&name)) {
            self.toast(format!("Saved {label} shot → {name}"));
        }
    }

    fn start_export(&mut self) {
        if self.path.keys.len() < 2 {
            self.toast("Need at least 2 keyframes (press K while flying)");
            return;
        }
        let (w, h, _) = RES_OPTIONS[self.export_res_idx];
        let total = ((self.path.duration * self.export_fps as f32).ceil() as u32).max(2);
        if std::fs::create_dir_all(&self.export_dir).is_err() {
            self.toast("Could not create export directory");
            return;
        }
        if self.voxel_mode {
            self.finish_bake_now();
        }
        self.demo = false;
        self.playing = false;
        self.export = Some(ExportJob {
            frame: 0,
            total,
            w,
            h,
        });
        self.toast(format!("Exporting {total} frames to {}/", self.export_dir));
    }

    fn run_export_frame(&mut self) {
        let Some(job) = self.export.take() else {
            return;
        };
        let t = job.frame as f32 / (job.total - 1) as f32;
        if let Some(k) = self.path.eval(t) {
            self.cam.pos = Vec3::from_array(k.pos);
            self.cam.yaw = k.yaw;
            self.cam.pitch = k.pitch;
            self.cam.fov_deg = k.fov;
            self.cam.stop();
        }
        let samples = self.export_samples.max(1);
        let params: Vec<RawParams> = (0..samples)
            .map(|s| self.build_params(job.w, job.h, job.w, job.h, s, 0))
            .collect();
        let rgba = self.renderer.render_offscreen(
            &self.device,
            &self.queue,
            job.w,
            job.h,
            self.voxel_mode,
            &params,
        );
        let path =
            std::path::PathBuf::from(&self.export_dir).join(format!("frame_{:05}.png", job.frame));
        self.save_png(job.w, job.h, rgba, &path);

        let next = job.frame + 1;
        if next < job.total {
            self.export = Some(ExportJob { frame: next, ..job });
        } else {
            let total = job.total;
            let fps = self.export_fps;
            let dir = self.export_dir.clone();
            self.toast(format!(
                "Export done: {total} frames. Make a video with: ffmpeg -framerate {fps} -i {dir}/frame_%05d.png -pix_fmt yuv420p flight.mp4"
            ));
        }
    }

    fn set_looking(&mut self, on: bool) {
        self.looking = on;
        if on {
            let _ = self
                .window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined));
            self.window.set_cursor_visible(false);
        } else {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
            self.window.set_cursor_visible(true);
        }
    }

    fn on_key(&mut self, code: KeyCode, pressed: bool, repeat: bool, event_loop: &ActiveEventLoop) {
        if pressed {
            self.keys.insert(code);
        } else {
            self.keys.remove(&code);
        }
        if !pressed || repeat {
            return;
        }
        match code {
            KeyCode::Tab => self.show_ui = !self.show_ui,
            KeyCode::KeyV => self.toggle_voxel_mode(),
            KeyCode::KeyO => self.toggle_demo(),
            KeyCode::KeyK => self.add_keyframe(),
            KeyCode::KeyP | KeyCode::F12 => self.req_screenshot = true,
            KeyCode::KeyR => self.reset_camera(),
            KeyCode::F1 | KeyCode::KeyH => self.show_help = !self.show_help,
            KeyCode::Space => {
                if self.path.keys.len() >= 2 {
                    self.playing = !self.playing;
                    if self.playing {
                        self.demo = false;
                        self.play_t = 0.0;
                    }
                } else {
                    self.toast("Add ≥2 keyframes first (K)");
                }
            }
            KeyCode::Escape => {
                if self.export.is_some() {
                    self.export = None;
                    self.toast("Export cancelled");
                } else if self.playing || self.demo {
                    self.playing = false;
                    self.demo = false;
                } else if self.looking {
                    self.set_looking(false);
                } else {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        if dt > 0.0 {
            self.fps = self.fps * 0.95 + 0.05 / dt.max(1e-6);
        }

        // ---- camera / animation update ----------------------------------
        if self.export.is_some() {
            self.run_export_frame();
        } else if self.demo {
            self.demo_t += dt * self.demo_speed;
            let az = self.demo_t * 0.22;
            let el = 0.32 + 0.28 * (self.demo_t * 0.13).sin();
            let r = self.demo_radius * (1.0 + 0.12 * (self.demo_t * 0.071).sin());
            let pos = Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos()) * r;
            self.cam.look_at(pos, Vec3::ZERO);
            if self.demo_morph && self.fractal.kind == FractalKind::Mandelbulb {
                self.fractal.power = self.demo_base_power + 2.5 * (self.demo_t * 0.09).sin();
            }
        } else if self.playing {
            self.play_t += dt / self.path.duration.max(0.1);
            if self.play_t >= 1.0 {
                if self.path.looped {
                    self.play_t -= 1.0;
                } else {
                    self.play_t = 1.0;
                    self.playing = false;
                }
            }
            if let Some(k) = self.path.eval(self.play_t) {
                self.cam.pos = Vec3::from_array(k.pos);
                self.cam.yaw = k.yaw;
                self.cam.pitch = k.pitch;
                self.cam.fov_deg = k.fov;
            }
        } else {
            let de = cpu_de(self.cam.pos, &self.fractal).abs();
            let bounds = self.fractal.bounds();
            let speed_scale = de.clamp(bounds * 5e-4, bounds * 1.2);
            self.cam.update(dt, &self.keys, speed_scale);
        }
        self.de_dist = cpu_de(self.cam.pos, &self.fractal).abs();

        // ---- egui frame --------------------------------------------------
        let raw_input = self.egui_state.take_egui_input(&self.window);
        let egui_ctx = self.egui_ctx.clone();
        let full_output = egui_ctx.run(raw_input, |ctx| {
            ui::draw(self, ctx);
        });
        self.egui_state
            .handle_platform_output(&self.window, full_output.platform_output);
        let paint_jobs = egui_ctx.tessellate(full_output.shapes, full_output.pixels_per_point);

        // ---- react to state changes --------------------------------------
        if self.renderer.voxel_res != self.voxel_res {
            self.renderer.set_voxel_res(&self.device, self.voxel_res);
            self.start_bake();
        }
        let snap = self.snapshot();
        let changed = self.prev_snapshot.map_or(true, |p| p != snap);
        if changed {
            self.samples_done = 0;
            if self
                .prev_snapshot
                .map_or(false, |p| p.fractal != snap.fractal)
                && self.voxel_mode
            {
                self.start_bake();
            }
        }
        self.prev_snapshot = Some(snap);

        // ---- deferred heavyweight jobs ------------------------------------
        if self.req_screenshot {
            self.req_screenshot = false;
            self.do_screenshot();
        }
        if self.req_export {
            self.req_export = false;
            self.start_export();
        }

        // ---- internal render target size ----------------------------------
        let rw = ((self.config.width as f32 * self.rset.render_scale) as u32).max(16);
        let rh = ((self.config.height as f32 * self.rset.render_scale) as u32).max(16);
        if self.renderer.accum_size != (rw, rh) {
            self.renderer.resize_accum(&self.device, rw, rh);
            self.samples_done = 0;
        }

        // ---- voxel bake slab ----------------------------------------------
        let bake_z = self.bake_cursor;
        if bake_z.is_some() {
            self.samples_done = 0; // grid is mutating under us
        }

        // ---- encode the frame ----------------------------------------------
        let sample = if self.rset.accumulate {
            self.samples_done
        } else {
            0
        };
        let params = self.build_params(
            rw,
            rh,
            self.config.width,
            self.config.height,
            sample,
            bake_z.unwrap_or(0),
        );
        self.queue
            .write_buffer(&self.renderer.params_buf, 0, bytemuck::bytes_of(&params));

        let surface_tex = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            Err(e) => {
                log::error!("surface error: {e}");
                event_loop.exit();
                return;
            }
        };
        let surface_view = surface_tex.texture.create_view(&Default::default());

        let mut encoder = self.device.create_command_encoder(&Default::default());

        if let Some(z) = bake_z {
            if z == 0 {
                self.renderer.clear_voxels(&mut encoder);
            }
            self.renderer.bake_slab(&mut encoder, BAKE_SLAB);
            let next = z + BAKE_SLAB;
            self.bake_cursor = if next >= self.voxel_res {
                None
            } else {
                Some(next)
            };
        }

        self.renderer
            .frame(&mut encoder, &surface_view, sample, self.voxel_mode);

        // egui on top
        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point: full_output.pixels_per_point,
        };
        for (id, image_delta) in &full_output.textures_delta.set {
            self.egui_renderer
                .update_texture(&self.device, &self.queue, *id, image_delta);
        }
        let egui_cmds = self.egui_renderer.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            &paint_jobs,
            &screen_desc,
        );
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &surface_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                })
                .forget_lifetime();
            self.egui_renderer
                .render(&mut pass, &paint_jobs, &screen_desc);
        }
        for id in &full_output.textures_delta.free {
            self.egui_renderer.free_texture(id);
        }

        self.queue
            .submit(egui_cmds.into_iter().chain(std::iter::once(encoder.finish())));
        surface_tex.present();

        if self.rset.accumulate {
            self.samples_done = (self.samples_done + 1).min(1 << 14);
        }
    }
}

#[derive(Default)]
struct Handler {
    app: Option<App>,
}

impl ApplicationHandler for Handler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.app.is_none() {
            self.app = Some(App::new(event_loop));
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        let response = app.egui_state.on_window_event(&app.window, &event);

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => app.resize(size.width, size.height),
            WindowEvent::RedrawRequested => app.redraw(event_loop),
            _ if response.consumed => {}
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    app.on_key(code, event.state.is_pressed(), event.repeat, event_loop);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Right {
                    let wants = app.egui_ctx.wants_pointer_input();
                    if state.is_pressed() && !wants {
                        app.set_looking(true);
                    } else if !state.is_pressed() {
                        app.set_looking(false);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if !app.egui_ctx.wants_pointer_input() {
                    let scroll = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                    };
                    app.cam.base_speed =
                        (app.cam.base_speed * 1.12f32.powf(scroll)).clamp(0.005, 50.0);
                }
            }
            WindowEvent::Focused(false) => {
                app.keys.clear();
                app.set_looking(false);
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        if let DeviceEvent::MouseMotion { delta } = event {
            if app.looking {
                app.cam.look(delta.0 as f32, delta.1 as f32);
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(app) = self.app.as_ref() {
            app.window.request_redraw();
        }
    }
}

fn main() {
    env_logger::init();
    let event_loop = EventLoop::new().expect("failed to create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut handler = Handler::default();
    event_loop.run_app(&mut handler).expect("event loop error");
}
