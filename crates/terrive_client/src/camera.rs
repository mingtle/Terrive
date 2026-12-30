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
/// 어깨 시점: 거리, 옆으로 비키는 만큼, 시야를 좁히는 비율
const AIM_DISTANCE: f32 = 1.9;
const AIM_SIDE: f32 = 0.5;
const AIM_FOV: f32 = 0.8;
/// 카메라가 벽에서 떨어지는 거리
const WALL_GAP: f32 = 0.2;
/// 1인칭 눈높이 (발에서)
const EYE_HEIGHT: f32 = 1.42;
/// 1인칭에서 올려다보고 내려다보는 한계
const FP_MIN_PITCH: f32 = -1.2;
const FP_MAX_PITCH: f32 = 1.3;

/// 몸 자세와 설정에 따라 카메라가 가려는 모습
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Framing {
    /// 눈높이가 내려온 만큼 (m)
    pub drop: f32,
    /// 옆으로 기울인 만큼 (m, + 오른쪽)
    pub lean: f32,
    /// 어깨 시점인 정도 (0~1)
    pub aim: f32,
    /// 어깨 시점에서 캐릭터를 비키는 쪽 (+1 캐릭터가 왼쪽에 보인다)
    pub side: f32,
    /// 시야각 배율
    pub fov: f32,
}

impl Default for Framing {
    fn default() -> Self {
        Self {
            drop: 0.0,
            lean: 0.0,
            aim: 0.0,
            side: 1.0,
            fov: 1.0,
        }
    }
}

pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// 1인칭 (캐릭터의 눈으로 본다, 내 캐릭터는 그리지 않는다)
    pub first_person: bool,
    target: Vec3,
    /// 꾸미는 동안 볼 곳: (바라보는 높이, 거리). 부드럽게 옮겨 간다
    pub focus: Option<(f32, f32)>,
    /// 가려는 모습과 지금 모습
    pub want: Framing,
    now: Framing,
    /// 벽에 막히지 않은 거리
    clear: f32,
    /// 둘러보기: 걷는 방향의 기준이 되는 (yaw, pitch). 놓으면 여기로 돌아온다
    base: Option<(f32, f32)>,
    looking: bool,
    /// 말을 건 상대 쪽으로 돌아가는 중인 yaw
    turn: Option<f32>,
    /// 지난 프레임에 있던 구역
    pub zone: Option<terrive_shared::map::ZoneId>,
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
            focus: None,
            want: Framing::default(),
            now: Framing::default(),
            clear: f32::INFINITY,
            base: None,
            looking: false,
            turn: None,
            zone: None,
        }
    }

    /// 몸이 `facing`을 보는 등 뒤로 부드럽게 돈다. 손으로 시점을 돌리면 그만둔다
    pub fn face(&mut self, facing: f32) {
        self.turn = Some(facing + std::f32::consts::PI);
    }

    /// 문을 지나왔다: 몸이 보는 쪽(`facing`)을 등 뒤에서 바로 본다
    pub fn arrive(&mut self, position: Vec3, facing: Option<f32>) {
        self.target = position + Vec3::Y * LOOK_HEIGHT;
        self.clear = f32::INFINITY;
        if let Some(yaw) = facing {
            self.yaw = yaw + std::f32::consts::PI;
            self.base = None;
            self.turn = None;
            self.looking = false;
        }
    }

    /// 1인칭 ↔ 3인칭
    pub fn switch_view(&mut self) {
        if self.focus.is_some() {
            return;
        }
        self.first_person = !self.first_person;
        if !self.first_person {
            self.pitch = self.pitch.clamp(MIN_PITCH, MAX_PITCH);
        }
    }

    /// 벽에 밀려 카메라가 몸 속으로 들어갈 만큼 가깝다
    pub fn too_close(&self) -> bool {
        self.clear < 0.7
    }

    /// 둘러보기 키를 누르고 있는 동안에는 걷는 방향을 그대로 두고 시점만 돌린다
    pub fn free_look(&mut self, on: bool) {
        if on && self.base.is_none() {
            self.base = Some((self.yaw, self.pitch));
        }
        if !on && self.looking {
            // 가까운 쪽으로 돌아온다
            if let Some((y, _)) = &mut self.base {
                *y += ((self.yaw - *y) / std::f32::consts::TAU).round() * std::f32::consts::TAU;
            }
        }
        self.looking = on;
    }

    /// 걷는 방향·몸이 향하는 쪽의 기준
    pub fn heading(&self) -> (f32, f32) {
        self.base.unwrap_or((self.yaw, self.pitch))
    }

    pub fn rotate(&mut self, d_yaw: f32, d_pitch: f32) {
        if d_yaw != 0.0 || d_pitch != 0.0 {
            self.turn = None;
        }
        self.yaw += d_yaw;
        // 돌아오는 중에 움직이면 기준도 함께 돈다
        if !self.looking
            && let Some((y, _)) = &mut self.base
        {
            *y += d_yaw;
        }
        let (lo, hi) = if self.first_person {
            (FP_MIN_PITCH, FP_MAX_PITCH)
        } else {
            (MIN_PITCH, MAX_PITCH)
        };
        self.pitch = (self.pitch + d_pitch).clamp(lo, hi);
    }

    /// 스크롤: 가장 가까이에서 더 당기면 1인칭, 1인칭에서 밀면 다시 3인칭
    pub fn zoom(&mut self, lines: f32) {
        if let Some((_, d)) = &mut self.focus {
            *d = (*d * 0.9f32.powf(lines)).clamp(0.7, 6.0);
            return;
        }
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
        let yaw = self.heading().0;
        Vec3::new(-yaw.sin(), 0.0, -yaw.cos())
    }

    pub fn right(&self) -> Vec3 {
        let yaw = self.heading().0;
        Vec3::new(yaw.cos(), 0.0, -yaw.sin())
    }

    /// 화면의 오른쪽
    fn screen_right(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())
    }

    pub fn follow(&mut self, player_pos: Vec3, dt: f32) {
        let height = self.focus.map_or(LOOK_HEIGHT, |f| f.0);
        let goal = player_pos + Vec3::Y * height;
        let t = 1.0 - (-if self.focus.is_some() { 7.0 } else { 12.0 } * dt).exp();
        if let Some((_, d)) = self.focus {
            self.distance += (d - self.distance) * t;
        }
        self.target = self.target.lerp(goal, t);
        // 자세·어깨 시점은 부드럽게 옮겨 간다
        let k = 1.0 - (-10.0 * dt).exp();
        let (n, w) = (&mut self.now, self.want);
        n.drop += (w.drop - n.drop) * k;
        n.lean += (w.lean - n.lean) * k;
        n.aim += (w.aim - n.aim) * k;
        n.side += (w.side - n.side) * k;
        n.fov += (w.fov - n.fov) * k * 0.6;
        if let Some(to) = self.turn {
            use std::f32::consts::{PI, TAU};
            let left = (to - self.yaw + PI).rem_euclid(TAU) - PI;
            self.yaw += left * (1.0 - (-7.0 * dt).exp());
            self.pitch += (0.16 - self.pitch) * (1.0 - (-7.0 * dt).exp());
            if left.abs() < 0.01 {
                self.turn = None;
            }
        }
        if !self.looking
            && let Some((y, p)) = self.base
        {
            self.yaw += (y - self.yaw) * k;
            self.pitch += (p - self.pitch) * k;
            if (y - self.yaw).abs() + (p - self.pitch).abs() < 0.003 {
                self.base = None;
            }
        }
    }

    /// 바라보는 점과, 막히는 것이 없을 때 카메라까지의 (방향, 거리)
    fn boom(&self) -> (Vec3, Vec3, f32) {
        let back = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        );
        let n = self.now;
        let target = self.target - Vec3::Y * n.drop
            + self.screen_right() * (n.lean + n.aim * n.side * AIM_SIDE)
            + Vec3::Y * (n.aim * 0.15);
        let distance = lerp(self.distance, self.distance.min(AIM_DISTANCE), n.aim);
        (target, back, distance)
    }

    /// 벽에 가리지 않게 당긴다. `hit(시작, 방향, 거리)`는 막힌 곳까지의 거리 (없으면 None).
    /// 막히면 바로 당기고, 트이면 천천히 물러난다
    pub fn avoid_walls(&mut self, dt: f32, hit: impl Fn(Vec3, Vec3, f32) -> Option<f32>) {
        let (from, dir, far) = self.boom();
        let free = match hit(from, dir, far + WALL_GAP) {
            Some(d) if self.focus.is_none() => (d - WALL_GAP).max(0.4),
            _ => far,
        };
        let was = self.clear.min(far);
        self.clear = if free < was {
            free
        } else {
            was + (free - was) * (1.0 - (-5.0 * dt).exp())
        };
        if self.clear > far - 0.01 {
            self.clear = f32::INFINITY;
        }
    }

    pub fn camera(&self) -> Camera {
        // back: 3인칭에서 카메라 쪽을 향하는 방향 (1인칭은 그 반대를 본다)
        let (target, back, distance) = self.boom();
        let n = self.now;
        let widen = |fov: f32, k: f32| 2.0 * ((fov * 0.5).tan() * k).atan();
        if self.first_person {
            // 눈은 얼굴 살짝 앞 (머리 속이 비치지 않게)
            let ahead = Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos());
            let eye = self.target
                + Vec3::Y * (EYE_HEIGHT - LOOK_HEIGHT - n.drop)
                + self.screen_right() * n.lean
                + ahead * 0.12;
            return Camera {
                position: eye,
                target: eye - back,
                fov_y: widen(1.15, n.fov * lerp(1.0, 0.7, n.aim)),
            };
        }
        let mut position = target + back * distance.min(self.clear);
        position.y = position.y.max(0.3); // 땅 밑으로 들어가지 않게
        let fov_y = lerp(
            0.95,
            0.8,
            ((self.distance - MIN_DIST) / (MAX_DIST - MIN_DIST)).clamp(0.0, 1.0),
        );
        Camera {
            position,
            target,
            fov_y: widen(fov_y, n.fov * lerp(1.0, AIM_FOV, n.aim)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_look_keeps_the_walking_direction() {
        let mut c = OrbitCamera::new();
        let ahead = c.forward();
        c.free_look(true);
        c.rotate(2.5, 0.2);
        assert!((c.forward() - ahead).length() < 1e-5);
        c.free_look(false);
        for _ in 0..120 {
            c.follow(Vec3::ZERO, 1.0 / 60.0);
        }
        assert!(c.yaw.abs() < 0.01 && c.base.is_none());
    }

    #[test]
    fn arriving_looks_the_way_the_body_faces() {
        use std::f32::consts::PI;
        for facing in [0.0, PI] {
            let mut c = OrbitCamera::new();
            c.free_look(true);
            c.rotate(1.3, 0.0);
            c.arrive(Vec3::new(4.0, 0.0, 9.0), Some(facing));
            let body = Vec3::new(facing.sin(), 0.0, facing.cos());
            assert!((c.forward() - body).length() < 1e-4);
            let cam = c.camera();
            assert!((cam.target - cam.position).dot(body) > 0.0);
        }
    }

    #[test]
    fn turns_to_a_partner_the_short_way_and_yields_to_the_hand() {
        let mut c = OrbitCamera::new();
        c.yaw = 3.0;
        c.face(0.2); // 카메라 yaw로는 -2.94쪽: 가까운 길은 +0.34
        for _ in 0..90 {
            c.follow(Vec3::ZERO, 1.0 / 60.0);
        }
        assert!((c.yaw - (0.2 + std::f32::consts::PI)).abs() < 0.02);
        c.face(1.5);
        c.rotate(0.1, 0.0);
        assert!(c.turn.is_none());
    }

    #[test]
    fn walls_pull_the_camera_in_and_let_go_slowly() {
        let mut c = OrbitCamera::new();
        c.follow(Vec3::ZERO, 10.0);
        let dist = |c: &OrbitCamera| {
            let cam = c.camera();
            (cam.position - cam.target).length()
        };
        c.avoid_walls(0.016, |_, _, _| Some(2.0));
        assert!((dist(&c) - 1.8).abs() < 0.01);
        c.avoid_walls(0.016, |_, _, _| None);
        assert!(dist(&c) < 2.5, "갑자기 멀어지지 않는다");
        for _ in 0..200 {
            c.avoid_walls(0.016, |_, _, _| None);
        }
        assert!((dist(&c) - c.distance).abs() < 0.02);
    }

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
