use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Keyframe {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CameraPath {
    pub keys: Vec<Keyframe>,
    pub duration: f32,
    #[serde(default)]
    pub looped: bool,
}

impl Default for CameraPath {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            duration: 15.0,
            looped: false,
        }
    }
}

fn catmull(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

impl CameraPath {
    /// Smoothly evaluate the path at t in [0, 1] (Catmull-Rom with clamped
    /// endpoints). Yaw is unwrapped so the camera never spins the long way
    /// around between keyframes.
    pub fn eval(&self, t: f32) -> Option<Keyframe> {
        let n = self.keys.len();
        if n == 0 {
            return None;
        }
        if n == 1 {
            return Some(self.keys[0]);
        }

        // unwrap yaw across the sequence
        let mut yaws = Vec::with_capacity(n);
        yaws.push(self.keys[0].yaw);
        for i in 1..n {
            let prev: f32 = yaws[i - 1];
            let mut y = self.keys[i].yaw;
            while y - prev > std::f32::consts::PI {
                y -= std::f32::consts::TAU;
            }
            while y - prev < -std::f32::consts::PI {
                y += std::f32::consts::TAU;
            }
            yaws.push(y);
        }

        let t = t.clamp(0.0, 1.0);
        let seg = t * (n - 1) as f32;
        let i = (seg.floor() as usize).min(n - 2);
        let u = seg - i as f32;

        let idx = |j: isize| -> usize { j.clamp(0, (n - 1) as isize) as usize };
        let i0 = idx(i as isize - 1);
        let i1 = i;
        let i2 = i + 1;
        let i3 = idx(i as isize + 2);

        let k0 = &self.keys[i0];
        let k1 = &self.keys[i1];
        let k2 = &self.keys[i2];
        let k3 = &self.keys[i3];

        Some(Keyframe {
            pos: [
                catmull(k0.pos[0], k1.pos[0], k2.pos[0], k3.pos[0], u),
                catmull(k0.pos[1], k1.pos[1], k2.pos[1], k3.pos[1], u),
                catmull(k0.pos[2], k1.pos[2], k2.pos[2], k3.pos[2], u),
            ],
            yaw: catmull(yaws[i0], yaws[i1], yaws[i2], yaws[i3], u),
            pitch: catmull(k0.pitch, k1.pitch, k2.pitch, k3.pitch, u),
            fov: catmull(k0.fov, k1.fov, k2.fov, k3.fov, u),
        })
    }
}
