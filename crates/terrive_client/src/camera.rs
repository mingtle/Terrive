//! 3인칭 궤도 카메라: 플레이어 주위를 돌며 따라간다.

use terrive_math::{Vec3, lerp};
use terrive_render::Camera;

const MIN_DIST: f32 = 3.5;
const MAX_DIST: f32 = 25.0;
const MIN_PITCH: f32 = -0.15;
const MAX_PITCH: f32 = 1.35;

pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    target: Vec3,
}

impl OrbitCamera {
    pub fn new() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.45,
            distance: 10.0,
            target: Vec3::new(0.0, 1.3, 0.0),
        }
    }

    pub fn rotate(&mut self, d_yaw: f32, d_pitch: f32) {
        self.yaw += d_yaw;
        self.pitch = (self.pitch + d_pitch).clamp(MIN_PITCH, MAX_PITCH);
    }

    pub fn zoom(&mut self, lines: f32) {
        self.distance = (self.distance * 0.9f32.powf(lines)).clamp(MIN_DIST, MAX_DIST);
    }

    /// 카메라가 바라보는 수평 앞 방향 (W키 방향)
    pub fn forward(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos())
    }

    pub fn right(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())
    }

    pub fn follow(&mut self, player_pos: Vec3, dt: f32) {
        let goal = player_pos + Vec3::Y * 1.3;
        let t = 1.0 - (-12.0 * dt).exp();
        self.target = self.target.lerp(goal, t);
    }

    pub fn camera(&self) -> Camera {
        let offset = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        ) * self.distance;
        let mut position = self.target + offset;
        position.y = position.y.max(0.3); // 땅 밑으로 들어가지 않게
        let fov_y = lerp(
            0.95,
            0.8,
            ((self.distance - MIN_DIST) / (MAX_DIST - MIN_DIST)).clamp(0.0, 1.0),
        );
        Camera {
            position,
            target: self.target,
            fov_y,
        }
    }
}
