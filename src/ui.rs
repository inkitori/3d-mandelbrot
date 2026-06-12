use std::time::Instant;

use crate::fractal::{FractalKind, KIND_NAMES, PALETTE_NAMES};
use crate::{App, RES_OPTIONS, VOXEL_RES_OPTIONS};

const KINDS: [FractalKind; 5] = [
    FractalKind::Mandelbulb,
    FractalKind::Mandelbox,
    FractalKind::Menger,
    FractalKind::Sierpinski,
    FractalKind::PseudoKleinian,
];

pub fn draw(app: &mut App, ctx: &egui::Context) {
    if app.show_ui {
        side_panel(app, ctx);
        hud(app, ctx);
    }
    help_window(app, ctx);
    export_overlay(app, ctx);
    toasts(app, ctx);
}

fn section(ui: &mut egui::Ui, title: &str, default_open: bool, body: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(egui::RichText::new(title).strong())
        .default_open(default_open)
        .show(ui, body);
    ui.add_space(2.0);
}

fn side_panel(app: &mut App, ctx: &egui::Context) {
    let frame = egui::Frame::side_top_panel(&ctx.style())
        .fill(egui::Color32::from_rgba_unmultiplied(13, 13, 20, 235));
    egui::SidePanel::left("controls")
        .frame(frame)
        .default_width(295.0)
        .show(ctx, |ui| {
            ui.add_space(6.0);
            ui.heading("✦ Fractal Explorer");
            ui.label(
                egui::RichText::new("RMB drag look · WASD/QE fly · Shift boost · Tab hide UI · F1 help")
                    .small()
                    .weak(),
            );
            ui.separator();

            egui::ScrollArea::vertical().show(ui, |ui| {
                preset_section(app, ui);
                fractal_section(app, ui);
                look_section(app, ui);
                light_section(app, ui);
                render_section(app, ui);
                voxel_section(app, ui);
                camera_section(app, ui);
                animation_section(app, ui);
                capture_section(app, ui);
                ui.add_space(12.0);
            });
        });
}

fn preset_section(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Presets", true, |ui| {
        let mut choice = app.preset_idx;
        egui::ComboBox::from_id_salt("preset")
            .width(240.0)
            .selected_text(app.presets[choice].name)
            .show_ui(ui, |ui| {
                for (i, p) in app.presets.iter().enumerate() {
                    ui.selectable_value(&mut choice, i, p.name);
                }
            });
        ui.label(
            egui::RichText::new(app.presets[app.preset_idx].blurb)
                .small()
                .italics()
                .weak(),
        );
        if choice != app.preset_idx {
            app.apply_preset(choice);
        }
    });
}

fn fractal_section(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Fractal", true, |ui| {
        let mut kind = app.fractal.kind;
        egui::ComboBox::from_id_salt("kind")
            .width(240.0)
            .selected_text(KIND_NAMES[kind as usize])
            .show_ui(ui, |ui| {
                for (k, name) in KINDS.iter().zip(KIND_NAMES.iter()) {
                    ui.selectable_value(&mut kind, *k, *name);
                }
            });
        app.fractal.kind = kind;

        let iter_max = match kind {
            FractalKind::Menger => 8,
            FractalKind::PseudoKleinian => 14,
            FractalKind::Sierpinski => 20,
            _ => 30,
        };
        app.fractal.iterations = app.fractal.iterations.min(iter_max);
        ui.add(
            egui::Slider::new(&mut app.fractal.iterations, 2..=iter_max).text("iterations"),
        );

        match kind {
            FractalKind::Mandelbulb => {
                ui.add(egui::Slider::new(&mut app.fractal.power, 1.0..=16.0).text("power"));
                ui.add(egui::Slider::new(&mut app.fractal.bailout, 1.5..=16.0).text("bailout"));
            }
            FractalKind::Mandelbox => {
                ui.add(egui::Slider::new(&mut app.fractal.box_scale, -3.0..=3.5).text("scale"));
                ui.add(
                    egui::Slider::new(&mut app.fractal.box_min_radius, 0.05..=1.5)
                        .text("min radius"),
                );
                ui.add(egui::Slider::new(&mut app.fractal.box_fold, 0.5..=2.0).text("fold"));
            }
            _ => {}
        }

        if matches!(
            kind,
            FractalKind::Mandelbulb | FractalKind::Mandelbox | FractalKind::PseudoKleinian
        ) {
            ui.checkbox(&mut app.fractal.julia, "Julia mode (fixed seed)");
            if app.fractal.julia {
                ui.add(egui::Slider::new(&mut app.fractal.julia_c.x, -1.5..=1.5).text("seed x"));
                ui.add(egui::Slider::new(&mut app.fractal.julia_c.y, -1.5..=1.5).text("seed y"));
                ui.add(egui::Slider::new(&mut app.fractal.julia_c.z, -1.5..=1.5).text("seed z"));
            }
        }
    });
}

fn look_section(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Look & Color", true, |ui| {
        let mut pal = app.look.palette as usize;
        egui::ComboBox::from_id_salt("palette")
            .width(240.0)
            .selected_text(PALETTE_NAMES[pal.min(7)])
            .show_ui(ui, |ui| {
                for (i, name) in PALETTE_NAMES.iter().enumerate() {
                    ui.selectable_value(&mut pal, i, *name);
                }
            });
        app.look.palette = pal as u32;

        ui.add(egui::Slider::new(&mut app.look.color_shift, -1.0..=1.0).text("hue shift"));
        ui.add(egui::Slider::new(&mut app.look.saturation, 0.0..=1.6).text("saturation"));
        ui.add(
            egui::Slider::new(&mut app.look.trap_scale, 0.1..=4.0)
                .logarithmic(true)
                .text("trap scale"),
        );
        ui.add(egui::Slider::new(&mut app.look.glow, 0.0..=2.0).text("glow"));
        ui.add(
            egui::Slider::new(&mut app.look.fog, 0.0..=0.5)
                .logarithmic(true)
                .text("fog"),
        );
        ui.add(egui::Slider::new(&mut app.look.bg_brightness, 0.0..=2.0).text("background"));
        ui.add(
            egui::Slider::new(&mut app.look.exposure, 0.1..=4.0)
                .logarithmic(true)
                .text("exposure"),
        );
        ui.add(egui::Slider::new(&mut app.look.vignette, 0.0..=1.0).text("vignette"));
        ui.add(egui::Slider::new(&mut app.look.grain, 0.0..=2.0).text("grain"));
        ui.checkbox(&mut app.look.reflections, "Reflections (1 bounce, costly)");
    });
}

fn light_section(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Lighting", false, |ui| {
        ui.add(egui::Slider::new(&mut app.light.azimuth, -180.0..=180.0).text("sun azimuth"));
        ui.add(egui::Slider::new(&mut app.light.elevation, -5.0..=89.0).text("sun elevation"));
        ui.add(egui::Slider::new(&mut app.light.intensity, 0.0..=8.0).text("intensity"));
        ui.horizontal(|ui| {
            ui.color_edit_button_rgb(&mut app.light.color);
            ui.label("sun color");
        });
        ui.add(egui::Slider::new(&mut app.light.ambient, 0.0..=1.0).text("ambient"));
        ui.add(egui::Slider::new(&mut app.light.ao, 0.0..=1.5).text("ambient occlusion"));
        ui.add(
            egui::Slider::new(&mut app.light.shadow_soft, 2.0..=64.0)
                .logarithmic(true)
                .text("shadow softness"),
        );
        ui.add(egui::Slider::new(&mut app.light.specular, 0.0..=2.0).text("specular"));
        ui.add(egui::Slider::new(&mut app.light.rim, 0.0..=2.0).text("rim light"));
    });
}

fn render_section(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Render Quality", false, |ui| {
        ui.add(
            egui::Slider::new(&mut app.rset.render_scale, 0.25..=1.0)
                .text("resolution scale"),
        );
        ui.add(egui::Slider::new(&mut app.rset.max_steps, 48..=600).text("max ray steps"));
        ui.add(egui::Slider::new(&mut app.rset.de_stop, 0.25..=2.0).text("detail (lower = finer)"));
        ui.add(egui::Slider::new(&mut app.rset.step_scale, 0.5..=1.0).text("step relax"));
        ui.checkbox(&mut app.rset.accumulate, "Progressive anti-aliasing");
        if app.rset.accumulate {
            ui.label(
                egui::RichText::new("Hold still and the image refines itself.")
                    .small()
                    .weak(),
            );
        }
    });
}

fn voxel_section(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Voxel Engine", false, |ui| {
        let mut on = app.voxel_mode;
        ui.checkbox(&mut on, "Voxel mode  (V)");
        if on != app.voxel_mode {
            app.toggle_voxel_mode();
        }
        let mut res = app.voxel_res;
        egui::ComboBox::from_id_salt("voxres")
            .selected_text(format!("{res}³ grid"))
            .show_ui(ui, |ui| {
                for r in VOXEL_RES_OPTIONS {
                    ui.selectable_value(&mut res, r, format!("{r}³"));
                }
            });
        app.voxel_res = res;
        ui.checkbox(&mut app.voxel_shadows, "Voxel shadows");
        if ui.button("⟳ Rebake grid").clicked() {
            app.start_bake();
        }
        if let Some(p) = app.bake_progress() {
            ui.add(egui::ProgressBar::new(p).text("baking…"));
        }
    });
}

fn camera_section(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Camera & Demo", false, |ui| {
        ui.add(egui::Slider::new(&mut app.cam.fov_deg, 30.0..=110.0).text("fov"));
        ui.add(
            egui::Slider::new(&mut app.cam.base_speed, 0.01..=20.0)
                .logarithmic(true)
                .text("fly speed (scroll)"),
        );
        if ui.button("⌂ Reset camera  (R)").clicked() {
            app.reset_camera();
        }
        ui.separator();
        let mut demo = app.demo;
        ui.checkbox(&mut demo, "Auto-orbit demo  (O)");
        if demo != app.demo {
            app.toggle_demo();
        }
        ui.add(egui::Slider::new(&mut app.demo_speed, 0.1..=4.0).text("orbit speed"));
        ui.checkbox(&mut app.demo_morph, "Morph power while orbiting");
    });
}

fn animation_section(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Camera Path", false, |ui| {
        ui.horizontal(|ui| {
            if ui.button("＋ Keyframe (K)").clicked() {
                app.add_keyframe();
            }
            if ui.button("Clear").clicked() {
                app.path.keys.clear();
                app.playing = false;
            }
        });

        let mut remove: Option<usize> = None;
        for (i, k) in app.path.keys.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{}  ({:.2}, {:.2}, {:.2})",
                        i + 1,
                        k.pos[0],
                        k.pos[1],
                        k.pos[2]
                    ))
                    .small()
                    .monospace(),
                );
                if ui.small_button("✕").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            app.path.keys.remove(i);
        }

        ui.add(egui::Slider::new(&mut app.path.duration, 2.0..=120.0).text("duration (s)"));
        ui.checkbox(&mut app.path.looped, "Loop playback");
        ui.horizontal(|ui| {
            let label = if app.playing { "■ Stop" } else { "▶ Play (Space)" };
            if ui.button(label).clicked() && app.path.keys.len() >= 2 {
                app.playing = !app.playing;
                if app.playing {
                    app.play_t = 0.0;
                    app.demo = false;
                }
            }
            if ui.button("Save").clicked() {
                app.save_path();
            }
            if ui.button("Load").clicked() {
                app.load_path();
            }
        });

        ui.separator();
        ui.label(egui::RichText::new("Export flythrough as PNG frames").strong());
        ui.horizontal(|ui| {
            let mut idx = app.export_res_idx;
            egui::ComboBox::from_id_salt("expres")
                .selected_text(RES_OPTIONS[idx].2)
                .show_ui(ui, |ui| {
                    for (i, r) in RES_OPTIONS.iter().enumerate() {
                        ui.selectable_value(&mut idx, i, r.2);
                    }
                });
            app.export_res_idx = idx;
            let mut fps = app.export_fps;
            egui::ComboBox::from_id_salt("expfps")
                .selected_text(format!("{fps} fps"))
                .show_ui(ui, |ui| {
                    for f in [24u32, 30, 60] {
                        ui.selectable_value(&mut fps, f, format!("{f} fps"));
                    }
                });
            app.export_fps = fps;
        });
        ui.add(egui::Slider::new(&mut app.export_samples, 1..=64).text("samples/frame"));
        ui.horizontal(|ui| {
            ui.label("dir:");
            ui.text_edit_singleline(&mut app.export_dir);
        });
        if app.export.is_none() {
            if ui.button("⏺ Export frames").clicked() {
                app.req_export = true;
            }
        }
    });
}

fn capture_section(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Screenshot", false, |ui| {
        let mut idx = app.shot_res_idx;
        egui::ComboBox::from_id_salt("shotres")
            .selected_text(RES_OPTIONS[idx].2)
            .show_ui(ui, |ui| {
                for (i, r) in RES_OPTIONS.iter().enumerate() {
                    ui.selectable_value(&mut idx, i, r.2);
                }
            });
        app.shot_res_idx = idx;
        ui.add(egui::Slider::new(&mut app.shot_samples, 1..=256).text("samples"));
        if ui.button("📸 Capture (P)").clicked() {
            app.req_screenshot = true;
        }
        ui.label(
            egui::RichText::new("Saved to ./screenshots — 8K with many samples can take a while.")
                .small()
                .weak(),
        );
    });
}

fn hud(app: &App, ctx: &egui::Context) {
    egui::Area::new(egui::Id::new("hud"))
        .anchor(egui::Align2::LEFT_BOTTOM, [10.0, -10.0])
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.style())
                .fill(egui::Color32::from_rgba_unmultiplied(10, 10, 16, 200))
                .show(ui, |ui| {
                    let mode = if app.voxel_mode { "VOXEL" } else { "RAYMARCH" };
                    let p = app.cam.pos;
                    ui.label(
                        egui::RichText::new(format!(
                            "{:>5.0} fps │ {} │ {} samples\npos ({:+.3}, {:+.3}, {:+.3})  de {:.5}",
                            app.fps,
                            mode,
                            app.samples_display(),
                            p.x,
                            p.y,
                            p.z,
                            app.de_dist
                        ))
                        .monospace()
                        .small(),
                    );
                });
        });
}

fn help_window(app: &mut App, ctx: &egui::Context) {
    let mut open = app.show_help;
    egui::Window::new("Controls & Help")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new(
                    "Right mouse drag    look around\n\
                     W A S D             fly\n\
                     Q / E               down / up\n\
                     Shift               5× speed boost\n\
                     Mouse wheel         adjust fly speed\n\
                     V                   toggle voxel engine\n\
                     O                   auto-orbit demo\n\
                     K                   drop camera keyframe\n\
                     Space               play / stop camera path\n\
                     P or F12            high-res screenshot\n\
                     R                   reset camera to preset\n\
                     Tab                 show / hide UI\n\
                     F1 or H             this help\n\
                     Esc                 cancel / release / quit",
                )
                .monospace(),
            );
            ui.separator();
            ui.label("Tip: hold still — the image progressively anti-aliases. Fly speed automatically slows near the surface, so you can dive into crevices.");
        });
    app.show_help = open;
}

fn export_overlay(app: &mut App, ctx: &egui::Context) {
    let info = app.export.as_ref().map(|j| (j.frame, j.total));
    if let Some((frame, total)) = info {
        egui::Window::new("Exporting flythrough")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 24.0])
            .show(ctx, |ui| {
                ui.add(
                    egui::ProgressBar::new(frame as f32 / total as f32)
                        .text(format!("frame {frame} / {total}")),
                );
                if ui.button("Cancel (Esc)").clicked() {
                    app.export = None;
                }
            });
    }
}

fn toasts(app: &mut App, ctx: &egui::Context) {
    let now = Instant::now();
    app.toasts
        .retain(|(_, t)| now.duration_since(*t).as_secs_f32() < 4.5);
    if app.toasts.is_empty() {
        return;
    }
    egui::Area::new(egui::Id::new("toasts"))
        .anchor(egui::Align2::RIGHT_BOTTOM, [-10.0, -10.0])
        .show(ctx, |ui| {
            for (msg, t) in &app.toasts {
                let age = now.duration_since(*t).as_secs_f32();
                let alpha = ((4.5 - age) / 0.8).clamp(0.0, 1.0);
                let a = (alpha * 220.0) as u8;
                egui::Frame::popup(&ctx.style())
                    .fill(egui::Color32::from_rgba_unmultiplied(20, 20, 30, a))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(msg).small());
                    });
            }
        });
}
