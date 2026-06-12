use glam::Vec3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FractalKind {
    Mandelbulb = 0,
    Mandelbox = 1,
    Menger = 2,
    Sierpinski = 3,
    PseudoKleinian = 4,
}

pub const KIND_NAMES: [&str; 5] = [
    "Mandelbulb",
    "Mandelbox",
    "Menger Sponge",
    "Sierpinski Tetrahedron",
    "Pseudo-Kleinian",
];

pub const PALETTE_NAMES: [&str; 8] = [
    "Nebula", "Molten", "Glacier", "Verdant", "Aurora", "Candy", "Pearl", "Sunset",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FractalParams {
    pub kind: FractalKind,
    pub power: f32,
    pub iterations: u32,
    pub bailout: f32,
    pub julia: bool,
    pub julia_c: Vec3,
    pub box_scale: f32,
    pub box_min_radius: f32,
    pub box_fold: f32,
}

impl Default for FractalParams {
    fn default() -> Self {
        Self {
            kind: FractalKind::Mandelbulb,
            power: 8.0,
            iterations: 12,
            bailout: 4.0,
            julia: false,
            julia_c: Vec3::new(0.45, 0.25, -0.50),
            box_scale: 2.2,
            box_min_radius: 0.5,
            box_fold: 1.0,
        }
    }
}

impl FractalParams {
    /// Half-extent of the cube that encloses the structure (raymarch culling,
    /// voxel grid extent, fog/shadow scale).
    pub fn bounds(&self) -> f32 {
        match self.kind {
            FractalKind::Mandelbulb => 1.5,
            FractalKind::Mandelbox => 6.0,
            FractalKind::Menger => 1.15,
            FractalKind::Sierpinski => 1.35,
            FractalKind::PseudoKleinian => 2.4,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LookParams {
    pub palette: u32,
    pub color_shift: f32,
    pub saturation: f32,
    pub trap_scale: f32,
    pub glow: f32,
    pub fog: f32,
    pub bg_brightness: f32,
    pub exposure: f32,
    pub vignette: f32,
    pub grain: f32,
    pub reflections: bool,
}

impl Default for LookParams {
    fn default() -> Self {
        Self {
            palette: 0,
            color_shift: 0.0,
            saturation: 1.0,
            trap_scale: 1.2,
            glow: 0.35,
            fog: 0.04,
            bg_brightness: 1.0,
            exposure: 1.0,
            vignette: 0.35,
            grain: 0.5,
            reflections: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LightParams {
    pub azimuth: f32,
    pub elevation: f32,
    pub intensity: f32,
    pub color: [f32; 3],
    pub ambient: f32,
    pub ao: f32,
    pub shadow_soft: f32,
    pub specular: f32,
    pub rim: f32,
}

impl Default for LightParams {
    fn default() -> Self {
        Self {
            azimuth: 35.0,
            elevation: 40.0,
            intensity: 2.4,
            color: [1.0, 0.93, 0.82],
            ambient: 0.16,
            ao: 1.0,
            shadow_soft: 18.0,
            specular: 0.55,
            rim: 0.30,
        }
    }
}

impl LightParams {
    pub fn dir(&self) -> Vec3 {
        let az = self.azimuth.to_radians();
        let el = self.elevation.to_radians();
        Vec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos()).normalize()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RenderSettings {
    pub max_steps: u32,
    pub de_stop: f32,
    pub max_dist: f32,
    pub step_scale: f32,
    pub render_scale: f32,
    pub accumulate: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            max_steps: 220,
            de_stop: 0.8,
            max_dist: 40.0,
            step_scale: 0.9,
            render_scale: 1.0,
            accumulate: true,
        }
    }
}

// ------------------------------------------------------------------ presets

pub struct Preset {
    pub name: &'static str,
    pub blurb: &'static str,
    pub fractal: FractalParams,
    pub look: LookParams,
    pub light: LightParams,
    pub cam_pos: Vec3,
    pub cam_target: Vec3,
    pub fov: f32,
}

pub fn presets() -> Vec<Preset> {
    let f = FractalParams::default;
    let lk = LookParams::default;
    let lt = LightParams::default;

    vec![
        Preset {
            name: "Classic Mandelbulb",
            blurb: "The icon. Power-8 triplex bulb.",
            fractal: f(),
            look: lk(),
            light: lt(),
            cam_pos: Vec3::new(0.55, 1.05, -2.45),
            cam_target: Vec3::ZERO,
            fov: 65.0,
        },
        Preset {
            name: "Molten Julia Bulb",
            blurb: "Power-8 Julia set, lava palette.",
            fractal: FractalParams {
                julia: true,
                julia_c: Vec3::new(0.45, 0.25, -0.50),
                ..f()
            },
            look: LookParams {
                palette: 1,
                glow: 0.6,
                trap_scale: 1.6,
                ..lk()
            },
            light: LightParams {
                azimuth: -60.0,
                elevation: 25.0,
                color: [1.0, 0.72, 0.45],
                ..lt()
            },
            cam_pos: Vec3::new(-1.4, 0.7, -2.0),
            cam_target: Vec3::ZERO,
            fov: 65.0,
        },
        Preset {
            name: "Trinity Bulb",
            blurb: "Power 3 — smooth alien anatomy.",
            fractal: FractalParams {
                power: 3.0,
                iterations: 14,
                ..f()
            },
            look: LookParams {
                palette: 4,
                trap_scale: 1.8,
                glow: 0.45,
                ..lk()
            },
            light: lt(),
            cam_pos: Vec3::new(1.7, 0.9, -1.9),
            cam_target: Vec3::ZERO,
            fov: 65.0,
        },
        Preset {
            name: "Quantum Bloom",
            blurb: "Power-6 bulb in candy colors.",
            fractal: FractalParams {
                power: 6.0,
                ..f()
            },
            look: LookParams {
                palette: 5,
                color_shift: 0.15,
                glow: 0.5,
                ..lk()
            },
            light: LightParams {
                azimuth: 165.0,
                elevation: 18.0,
                ambient: 0.26,
                ..lt()
            },
            cam_pos: Vec3::new(-0.4, -1.4, 2.1),
            cam_target: Vec3::ZERO,
            fov: 65.0,
        },
        Preset {
            name: "Mandelbox Citadel",
            blurb: "Scale 2.2 box fold megastructure.",
            fractal: FractalParams {
                kind: FractalKind::Mandelbox,
                iterations: 14,
                ..f()
            },
            look: LookParams {
                palette: 2,
                trap_scale: 0.35,
                fog: 0.004,
                glow: 0.25,
                ..lk()
            },
            light: LightParams {
                elevation: 30.0,
                ..lt()
            },
            cam_pos: Vec3::new(7.5, 4.5, -9.0),
            cam_target: Vec3::ZERO,
            fov: 70.0,
        },
        Preset {
            name: "Negabox Reactor",
            blurb: "Negative-scale Mandelbox lattice.",
            fractal: FractalParams {
                kind: FractalKind::Mandelbox,
                box_scale: -1.75,
                iterations: 12,
                ..f()
            },
            look: LookParams {
                palette: 1,
                trap_scale: 0.5,
                glow: 0.7,
                fog: 0.006,
                ..lk()
            },
            light: LightParams {
                azimuth: 80.0,
                elevation: 50.0,
                color: [0.85, 0.9, 1.0],
                ..lt()
            },
            cam_pos: Vec3::new(0.4, 2.0, -5.6),
            cam_target: Vec3::ZERO,
            fov: 70.0,
        },
        Preset {
            name: "Menger Cathedral",
            blurb: "Infinite holes, marble light.",
            fractal: FractalParams {
                kind: FractalKind::Menger,
                iterations: 6,
                ..f()
            },
            look: LookParams {
                palette: 6,
                trap_scale: 1.4,
                glow: 0.25,
                fog: 0.06,
                ..lk()
            },
            light: LightParams {
                azimuth: 55.0,
                elevation: 35.0,
                color: [1.0, 0.9, 0.75],
                ..lt()
            },
            cam_pos: Vec3::new(1.9, 1.25, -2.4),
            cam_target: Vec3::ZERO,
            fov: 60.0,
        },
        Preset {
            name: "Sierpinski Spire",
            blurb: "Tetrahedral folding at sunset.",
            fractal: FractalParams {
                kind: FractalKind::Sierpinski,
                iterations: 14,
                ..f()
            },
            look: LookParams {
                palette: 7,
                trap_scale: 1.0,
                glow: 0.4,
                ..lk()
            },
            light: LightParams {
                azimuth: -120.0,
                elevation: 12.0,
                color: [1.0, 0.6, 0.35],
                intensity: 3.0,
                ..lt()
            },
            cam_pos: Vec3::new(1.8, 1.1, -2.1),
            cam_target: Vec3::new(0.3, 0.4, 0.3),
            fov: 60.0,
        },
        Preset {
            name: "Kleinian Dreams",
            blurb: "Pseudo-Kleinian caves — fly inside.",
            fractal: FractalParams {
                kind: FractalKind::PseudoKleinian,
                iterations: 9,
                ..f()
            },
            look: LookParams {
                palette: 4,
                trap_scale: 0.9,
                fog: 0.12,
                glow: 0.55,
                ..lk()
            },
            light: LightParams {
                azimuth: 0.0,
                elevation: 65.0,
                ambient: 0.28,
                ..lt()
            },
            cam_pos: Vec3::new(0.15, 0.55, -1.45),
            cam_target: Vec3::new(0.0, 0.4, 0.0),
            fov: 75.0,
        },
    ]
}

// ----------------------------------------------------------------- CPU DEs
// Mirror of the WGSL estimators; used for surface-aware fly speed and HUD.

pub fn cpu_de(p: Vec3, f: &FractalParams) -> f32 {
    match f.kind {
        FractalKind::Mandelbulb => de_mandelbulb(p, f),
        FractalKind::Mandelbox => de_mandelbox(p, f),
        FractalKind::Menger => de_menger(p, f),
        FractalKind::Sierpinski => de_sierpinski(p, f),
        FractalKind::PseudoKleinian => de_kleinian(p, f),
    }
}

fn de_mandelbulb(p: Vec3, f: &FractalParams) -> f32 {
    let c = if f.julia { f.julia_c } else { p };
    let mut z = p;
    let mut dr = 1.0f32;
    let mut r = z.length();
    for _ in 0..f.iterations {
        r = z.length().max(1e-9);
        if r > f.bailout {
            break;
        }
        let theta = (z.z / r).clamp(-1.0, 1.0).acos() * f.power;
        let phi = z.y.atan2(z.x) * f.power;
        dr = r.powf(f.power - 1.0) * f.power * dr + 1.0;
        let zr = r.powf(f.power);
        z = zr * Vec3::new(theta.sin() * phi.cos(), theta.sin() * phi.sin(), theta.cos()) + c;
    }
    0.5 * r.max(1e-9).ln() * r / dr
}

fn de_mandelbox(p: Vec3, f: &FractalParams) -> f32 {
    let mr2 = f.box_min_radius * f.box_min_radius;
    let c = if f.julia { f.julia_c } else { p };
    let mut z = p;
    let mut dr = 1.0f32;
    for _ in 0..f.iterations {
        z = z.clamp(Vec3::splat(-f.box_fold), Vec3::splat(f.box_fold)) * 2.0 - z;
        let r2 = z.length_squared();
        if r2 < mr2 {
            let s = 1.0 / mr2;
            z *= s;
            dr *= s;
        } else if r2 < 1.0 {
            let s = 1.0 / r2;
            z *= s;
            dr *= s;
        }
        z = z * f.box_scale + c;
        dr = dr * f.box_scale.abs() + 1.0;
        if z.length_squared() > 4000.0 {
            break;
        }
    }
    z.length() / dr.abs()
}

fn sd_box(p: Vec3, b: Vec3) -> f32 {
    let q = p.abs() - b;
    q.max(Vec3::ZERO).length() + q.x.max(q.y.max(q.z)).min(0.0)
}

fn de_menger(p: Vec3, f: &FractalParams) -> f32 {
    let mut d = sd_box(p, Vec3::ONE);
    let mut s = 1.0f32;
    for _ in 0..f.iterations.min(8) {
        let q = p * s * 0.5;
        let a = (q - q.floor()) * 2.0 - 1.0;
        s *= 3.0;
        let r = (Vec3::ONE - 3.0 * a.abs()).abs();
        let da = r.x.max(r.y);
        let db = r.y.max(r.z);
        let dc = r.z.max(r.x);
        let c = (da.min(db).min(dc) - 1.0) / s;
        d = d.max(c);
    }
    d
}

fn de_sierpinski(p: Vec3, f: &FractalParams) -> f32 {
    let scale = 2.0f32;
    let offset = Vec3::ONE;
    let iters = f.iterations.min(20);
    let mut z = p;
    for _ in 0..iters {
        if z.x + z.y < 0.0 {
            z = Vec3::new(-z.y, -z.x, z.z);
        }
        if z.x + z.z < 0.0 {
            z = Vec3::new(-z.z, z.y, -z.x);
        }
        if z.y + z.z < 0.0 {
            z = Vec3::new(z.x, -z.z, -z.y);
        }
        z = z * scale - offset * (scale - 1.0);
    }
    z.length() * scale.powi(-(iters as i32))
}

fn de_kleinian(p_in: Vec3, f: &FractalParams) -> f32 {
    let csize = Vec3::new(0.92436, 0.90756, 0.92436);
    let c = if f.julia { f.julia_c * 0.2 } else { Vec3::ZERO };
    let mut p = p_in;
    let mut defac = 1.0f32;
    for _ in 0..f.iterations.min(14) {
        p = 2.0 * p.clamp(-csize, csize) - p;
        let r2 = p.length_squared().max(1e-9);
        let k = (1.0 / r2).max(1.0);
        p *= k;
        defac *= k;
        p += c;
    }
    let rxy = (p.x * p.x + p.y * p.y).sqrt();
    (rxy - 0.92784).max((rxy * p.z).abs() / p.length().max(1e-9)) / defac
}
