//! 3인칭 궤도 카메라: 플레이어 주위를 돌며 따라간다.
//! 스크롤로 끝까지 당기면 1인칭(캐릭터의 눈)이 되고, 다시 밀면 3인칭으로 돌아간다.

use terrive_math::{Vec3, lerp};
use terrive_render::Camera;

const MIN_DIST: f32 = 2.0;
const MAX_DIST: f32 = 25.0;
const MIN_PITCH: f32 = -0.15;
const MAX_PITCH: f32 = 1.35;
/// 카메라가 바라보는 높이 (발에서): 어깨쯤
const LOOK_HEIGHT: f32 = 1.15;
/// 1인칭 눈높이 (발에서)
const EYE_HEIGHT: f32 = 1.42;
/// 1인칭에서 올려다보고 내려다보는 한계
const FP_MIN_PITCH: f32 = -1.2;
const FP_MAX_PITCH: f32 = 1.3;

pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// 1인칭 (캐릭터의 눈으로 본다, 내 캐릭터는 그리지 않는다)
    pub first_person: bool,
    target: Vec3,
}

impl OrbitCamera {
    pub fn new() -> Self {
        Self {
            yaw: 0.0,
            // 사람 눈높이 가까이 등 뒤에서: 거리와 건물이 실제 크기로 크게 보이게
            pitch: 0.22,
            distance: 5.5,
            first_person: false,
            target: Vec3::new(0.0, LOOK_HEIGHT, 0.0),
        }
    }

    pub fn rotate(&mut self, d_yaw: f32, d_pitch: f32) {
        self.yaw += d_yaw;
        let (lo, hi) = if self.first_person {
            (FP_MIN_PITCH, FP_MAX_PITCH)
        } else {
            (MIN_PITCH, MAX_PITCH)
        };
        self.pitch = (self.pitch + d_pitch).clamp(lo, hi);
    }

    /// 스크롤: 가장 가까이에서 더 당기면 1인칭, 1인칭에서 밀면 다시 3인칭
    pub fn zoom(&mut self, lines: f32) {
        if lines > 0.0 && self.distance <= MIN_DIST + 1e-3 {
            self.first_person = true;
            return;
        }
        if self.first_person {
            if lines < 0.0 {
                self.first_person = false;
                self.distance = MIN_DIST;
                self.pitch = self.pitch.clamp(MIN_PITCH, MAX_PITCH);
            }
            return;
        }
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
        let goal = player_pos + Vec3::Y * LOOK_HEIGHT;
        let t = 1.0 - (-12.0 * dt).exp();
        self.target = self.target.lerp(goal, t);
    }

    pub fn camera(&self) -> Camera {
        // 3인칭에서 카메라 쪽을 향하는 방향 (1인칭은 그 반대를 본다)
        let back = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        );
        if self.first_person {
            // 눈은 얼굴 살짝 앞 (머리 속이 비치지 않게)
            let eye = self.target + Vec3::Y * (EYE_HEIGHT - LOOK_HEIGHT) + self.forward() * 0.12;
            return Camera {
                position: eye,
                target: eye - back,
                fov_y: 1.15,
            };
        }
        let offset = back * self.distance;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_in_past_closest_goes_first_person_and_back() {
        let mut c = OrbitCamera::new();
        for _ in 0..40 {
            c.zoom(1.0);
        }
        assert!(c.first_person);
        // 1인칭: 카메라가 눈높이에서 앞을 본다
        let cam = c.camera();
        assert!((cam.position.y - EYE_HEIGHT).abs() < 0.3);
        assert!((cam.target - cam.position).dot(c.forward()) > 0.0);
        c.zoom(-1.0);
        assert!(!c.first_person);
        assert!((c.distance - MIN_DIST).abs() < 1e-3);
    }
}
