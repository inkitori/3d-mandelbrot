use glam::Vec3;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

/// Free-fly camera, Y-up, yaw/pitch. Velocity is smoothed so motion eases
/// in/out, and the caller scales speed by the distance to the fractal surface
/// so deep zooms stay controllable.
pub struct Camera {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_deg: f32,
    pub base_speed: f32,
    vel: Vec3,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            pos: Vec3::new(0.0, 1.0, -2.5),
            yaw: 0.0,
            pitch: -0.35,
            fov_deg: 65.0,
            base_speed: 0.9,
            vel: Vec3::ZERO,
        }
    }
}

impl Camera {
    /// (right, up, forward)
    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let fwd = Vec3::new(cp * sy, sp, -cp * cy);
        let right = Vec3::new(cy, 0.0, sy);
        let up = right.cross(fwd).normalize();
        (right, up, fwd)
    }

    pub fn forward(&self) -> Vec3 {
        self.basis().2
    }

    pub fn look_at(&mut self, pos: Vec3, target: Vec3) {
        self.pos = pos;
        let d = (target - pos).normalize_or(Vec3::NEG_Z);
        self.pitch = d.y.clamp(-1.0, 1.0).asin();
        self.yaw = d.x.atan2(-d.z);
    }

    pub fn look(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * 0.0028;
        self.pitch = (self.pitch - dy * 0.0028).clamp(-1.553, 1.553);
    }

    /// Returns true if the camera actually moved this frame.
    pub fn update(&mut self, dt: f32, keys: &HashSet<KeyCode>, speed_scale: f32) -> bool {
        let (right, _up, fwd) = self.basis();
        let mut wish = Vec3::ZERO;
        if keys.contains(&KeyCode::KeyW) {
            wish += fwd;
        }
        if keys.contains(&KeyCode::KeyS) {
            wish -= fwd;
        }
        if keys.contains(&KeyCode::KeyD) {
            wish += right;
        }
        if keys.contains(&KeyCode::KeyA) {
            wish -= right;
        }
        if keys.contains(&KeyCode::KeyE) {
            wish += Vec3::Y;
        }
        if keys.contains(&KeyCode::KeyQ) {
            wish -= Vec3::Y;
        }
        let boost = if keys.contains(&KeyCode::ShiftLeft) || keys.contains(&KeyCode::ShiftRight) {
            5.0
        } else {
            1.0
        };
        let target_vel = wish.normalize_or_zero() * self.base_speed * boost * speed_scale;

        let blend = 1.0 - (-dt * 10.0).exp();
        self.vel = self.vel.lerp(target_vel, blend);
        if self.vel.length_squared() < 1e-12 {
            self.vel = Vec3::ZERO;
            return false;
        }
        self.pos += self.vel * dt;
        true
    }

    pub fn stop(&mut self) {
        self.vel = Vec3::ZERO;
    }
}
