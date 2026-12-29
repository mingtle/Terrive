//! 캐릭터 뼈대와 모션.
//!
//! 몸은 뼈 11개(엉덩이, 가슴, 머리, 양팔·팔뚝, 양허벅지·정강이)로 되어 있고, 부위 모델은
//! 뼈에 붙어 함께 움직인다 (Blender 모델 이름 "뼈__설명", tools/blender/props.py의 character).
//!
//! 모션은 자세(서기·걷기·뛰기·점프·앉기·손 흔들기·박수·춤·낚시)마다 뼈 각도를 시간에 따라 정하는
//! 함수이고, 동작이 바뀌면 각 모션의 비중을 부드럽게 옮겨 섞는다 (갑자기 휙 바뀌지 않게).
//!
//! 각도 규칙 (라디안): x는 앞뒤로 숙이기 (위로 선 뼈는 +가 앞으로, 아래로 늘어진 팔다리는 +가 뒤로),
//! y는 좌우로 돌기, z는 옆으로 들기 (왼팔(+x쪽)은 +가 바깥, 오른팔은 -가 바깥).

use terrive_math::{Mat4, Vec3};
use terrive_shared::components::{Emote, Motion, Pose, Stance};
use terrive_shared::map::SEAT_HEIGHT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bone {
    Hips,
    Chest,
    Head,
    /// 어깨 (쇄골): 팔을 들면 따라 올라가고, 팔을 흔들면 앞뒤로 움직인다
    ShoulderL,
    ShoulderR,
    ArmL,
    ForearmL,
    ArmR,
    ForearmR,
    ThighL,
    ShinL,
    ThighR,
    ShinR,
    /// 머리카락 (머리에 매달려 출렁인다: 용수철)
    Hair,
    /// 치마 (엉덩이에 매달려 펄럭인다: 용수철)
    Skirt,
    /// 발 (발목에서 꺾인다: 뒤꿈치로 딛고 발끝으로 찬다)
    FootL,
    FootR,
    /// 손 (손목에서 꺾인다)
    HandL,
    HandR,
}

pub const BONE_COUNT: usize = 19;

pub const BONES: [Bone; BONE_COUNT] = [
    Bone::Hips,
    Bone::Chest,
    Bone::Head,
    Bone::ShoulderL,
    Bone::ShoulderR,
    Bone::ArmL,
    Bone::ForearmL,
    Bone::ArmR,
    Bone::ForearmR,
    Bone::ThighL,
    Bone::ShinL,
    Bone::ThighR,
    Bone::ShinR,
    Bone::Hair,
    Bone::Skirt,
    Bone::FootL,
    Bone::FootR,
    Bone::HandL,
    Bone::HandR,
];

impl Bone {
    pub fn index(self) -> usize {
        self as usize
    }

    /// 부모 뼈 (부모가 먼저 오도록 BONES가 정렬되어 있다)
    pub fn parent(self) -> Option<Bone> {
        Some(match self {
            Bone::Hips => return None,
            Bone::Chest | Bone::ThighL | Bone::ThighR | Bone::Skirt => Bone::Hips,
            Bone::Head | Bone::ShoulderL | Bone::ShoulderR => Bone::Chest,
            Bone::ArmL => Bone::ShoulderL,
            Bone::ArmR => Bone::ShoulderR,
            Bone::Hair => Bone::Head,
            Bone::ForearmL => Bone::ArmL,
            Bone::ForearmR => Bone::ArmR,
            Bone::ShinL => Bone::ThighL,
            Bone::ShinR => Bone::ThighR,
            Bone::FootL => Bone::ShinL,
            Bone::FootR => Bone::ShinR,
            Bone::HandL => Bone::ForearmL,
            Bone::HandR => Bone::ForearmR,
        })
    }

    /// 관절 위치 (모델 좌표, 서 있는 기본 자세). props.py의 character와 맞춘다.
    pub fn pivot(self) -> Vec3 {
        match self {
            Bone::Hips => Vec3::new(0.0, 0.5, 0.0),
            Bone::Chest => Vec3::new(0.0, 0.6, 0.0),
            Bone::Head => Vec3::new(0.0, 1.0, 0.0),
            Bone::ShoulderL => Vec3::new(0.06, 0.93, 0.0),
            Bone::ShoulderR => Vec3::new(-0.06, 0.93, 0.0),
            Bone::ArmL => Vec3::new(0.27, 0.95, 0.0),
            Bone::ForearmL => Vec3::new(0.285, 0.77, 0.0),
            Bone::ArmR => Vec3::new(-0.27, 0.95, 0.0),
            Bone::ForearmR => Vec3::new(-0.285, 0.77, 0.0),
            Bone::ThighL => Vec3::new(0.12, 0.45, 0.0),
            Bone::ShinL => Vec3::new(0.12, 0.27, 0.0),
            Bone::ThighR => Vec3::new(-0.12, 0.45, 0.0),
            Bone::ShinR => Vec3::new(-0.12, 0.27, 0.0),
            Bone::Hair => Vec3::new(0.0, 1.35, 0.0),
            Bone::Skirt => Vec3::new(0.0, 0.5, 0.0),
            Bone::FootL => Vec3::new(0.12, 0.06, 0.0),
            Bone::FootR => Vec3::new(-0.12, 0.06, 0.0),
            Bone::HandL => Vec3::new(0.3, 0.6, 0.0),
            Bone::HandR => Vec3::new(-0.3, 0.6, 0.0),
        }
    }

    /// 모델 물체 이름의 앞부분 ("arm_l__sleeve" → ArmL)
    /// 글 앞머리의 뼈 이름 (예: "forearm_l_3" → ForearmL)
    pub fn from_prefix(text: &str) -> Option<Bone> {
        const NAMES: [(&str, Bone); BONE_COUNT] = [
            ("forearm_l", Bone::ForearmL),
            ("forearm_r", Bone::ForearmR),
            ("thigh_l", Bone::ThighL),
            ("thigh_r", Bone::ThighR),
            ("shin_l", Bone::ShinL),
            ("shin_r", Bone::ShinR),
            ("arm_l", Bone::ArmL),
            ("arm_r", Bone::ArmR),
            ("hips", Bone::Hips),
            ("chest", Bone::Chest),
            ("head", Bone::Head),
            ("hair", Bone::Hair),
            ("skirt", Bone::Skirt),
            ("shoulder_l", Bone::ShoulderL),
            ("shoulder_r", Bone::ShoulderR),
            ("foot_l", Bone::FootL),
            ("foot_r", Bone::FootR),
            ("hand_l", Bone::HandL),
            ("hand_r", Bone::HandR),
        ];
        NAMES
            .iter()
            .find(|(n, _)| text.starts_with(n))
            .map(|&(_, b)| b)
    }

    pub fn from_name(name: &str) -> Option<Bone> {
        let key = name.split("__").next()?;
        Some(match key {
            "hips" => Bone::Hips,
            "chest" => Bone::Chest,
            "head" => Bone::Head,
            "arm_l" => Bone::ArmL,
            "forearm_l" => Bone::ForearmL,
            "arm_r" => Bone::ArmR,
            "forearm_r" => Bone::ForearmR,
            "thigh_l" => Bone::ThighL,
            "shin_l" => Bone::ShinL,
            "thigh_r" => Bone::ThighR,
            "shin_r" => Bone::ShinR,
            "hair" => Bone::Hair,
            "skirt" => Bone::Skirt,
            "shoulder_l" => Bone::ShoulderL,
            "shoulder_r" => Bone::ShoulderR,
            "foot_l" => Bone::FootL,
            "foot_r" => Bone::FootR,
            "hand_l" => Bone::HandL,
            "hand_r" => Bone::HandR,
            _ => return None,
        })
    }
}

/// 온몸 자세: 뼈마다 각도, 그리고 엉덩이 위치 이동
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyPose {
    pub rot: [Vec3; BONE_COUNT],
    pub offset: Vec3,
}

impl Default for BodyPose {
    fn default() -> Self {
        Self {
            rot: [Vec3::ZERO; BONE_COUNT],
            offset: Vec3::ZERO,
        }
    }
}

impl BodyPose {
    fn set(&mut self, bone: Bone, x: f32, y: f32, z: f32) {
        self.rot[bone.index()] = Vec3::new(x, y, z);
    }

    fn add(&mut self, bone: Bone, x: f32, y: f32, z: f32) {
        self.rot[bone.index()] += Vec3::new(x, y, z);
    }

    pub fn lerp(&self, other: &BodyPose, t: f32) -> BodyPose {
        let mut out = *self;
        for (a, b) in out.rot.iter_mut().zip(other.rot.iter()) {
            *a = crate::moves::blend(*a, *b, t);
        }
        out.offset = self.offset.lerp(other.offset, t);
        out
    }

    /// 뼈마다 부위 변환: 기본 자세에서 만든 부위를 이 자세로 옮기는 행렬 (기본 관절 위치)
    #[cfg(test)]
    pub fn part_matrices(&self, base: Mat4) -> [Mat4; BONE_COUNT] {
        self.part_matrices_with(base, &default_pivots())
    }

    /// 모델마다 다른 관절 위치로
    pub fn part_matrices_with(
        &self,
        base: Mat4,
        pivots: &[Vec3; BONE_COUNT],
    ) -> [Mat4; BONE_COUNT] {
        let pivot = |b: Bone| pivots[b.index()];
        let mut world = [Mat4::IDENTITY; BONE_COUNT];
        for bone in BONES {
            let r = self.rot[bone.index()];
            let rotation = Mat4::from_rotation_y(r.y)
                * Mat4::from_rotation_x(r.x)
                * Mat4::from_rotation_z(r.z);
            world[bone.index()] = match bone.parent() {
                None => base * Mat4::from_translation(pivot(bone) + self.offset) * rotation,
                Some(p) => {
                    world[p.index()] * Mat4::from_translation(pivot(bone) - pivot(p)) * rotation
                }
            };
        }
        let mut parts = world;
        for bone in BONES {
            parts[bone.index()] = world[bone.index()] * Mat4::from_translation(-pivot(bone));
        }
        parts
    }
}

/// props.py 캐릭터의 관절 위치
pub fn default_pivots() -> [Vec3; BONE_COUNT] {
    BONES.map(|b| b.pivot())
}

/// 각 동작의 비중 (0~1). 바뀔 때 부드럽게 옮겨 간다.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Blend {
    /// 걷기·뛰기에 쓰는 속력 (m/s, 부드럽게)
    pub speed: f32,
    pub air: f32,
    pub sit: f32,
    pub wave: f32,
    pub clap: f32,
    pub dance: f32,
    pub fish: f32,
    /// 벽 타기 (매달리기 포함)
    pub climb: f32,
    /// 바닥에 앉기
    pub ground: f32,
    /// 엎드리기
    pub lie: f32,
    /// 웅크리기, 엎드려 기기, 장애물 넘기
    pub crouch: f32,
    pub prone: f32,
    pub vault: f32,
    /// 넘기의 진행 (0~1)
    pub vault_at: f32,
    /// 옆으로 기울이기 (-1 왼쪽 ~ 1 오른쪽)
    pub lean: f32,
    /// 제자리에서 도는 정도 (0~1)
    pub turn: f32,
    /// 몸이 향한 쪽을 기준으로 가는 방향 (왼쪽 +, 앞 +). 앞으로만 걸으면 (0, 1)
    pub heading: [f32; 2],
    /// 몸이 향한 쪽을 기준으로 보는 방향 (왼쪽 +, 위 +, 라디안)
    pub look: [f32; 2],
    /// 감정 표현 (비중, 무엇, 시작한 지 지난 시간)과 바로 앞의 것 (사라지는 중)
    pub emote: f32,
    pub emote_now: Option<(Emote, f32)>,
    pub emote_before: Option<(Emote, f32, f32)>,
    pub last_yaw: Option<f32>,
    pub vel_body: [f32; 4],
    /// 비중이 바뀌는 빠르기 (공중, 앉기, 손 흔들기, 박수, 춤, 낚시, 바닥에 앉기, 엎드리기, 벽 타기 순)
    pub vel: [f32; 9],
}

/// 속력을 따라가는 빠르기 (1/초)
const BLEND_RATE: f32 = 10.0;
/// 동작이 바뀌는 빠르기 (임계 감쇠 용수철의 고유 진동수, rad/s): 천천히 출발해 천천히 멎는다
const BLEND_OMEGA: f32 = 13.0;
/// 땅을 박차고 뜨거나 벽에 붙을 때는 더 빠르게
const BLEND_OMEGA_FAST: f32 = 20.0;

/// 임계 감쇠 용수철을 정확히 dt만큼 (dt가 커도 넘치지 않는다)
fn critically_damped(x: &mut f32, v: &mut f32, target: f32, omega: f32, dt: f32) {
    let y = *x - target;
    let j = *v + omega * y;
    let e = (-omega * dt).exp();
    *x = target + (y + j * dt) * e;
    *v = (*v - omega * j * dt) * e;
    *x = x.clamp(0.0, 1.0);
}

impl Blend {
    /// 목표 쪽으로 dt만큼 옮긴다
    pub fn step(&mut self, pose: Pose, ground_speed: f32, on_ground: bool, dt: f32) {
        let k = 1.0 - (-BLEND_RATE * dt).exp();
        self.speed += (ground_speed - self.speed) * k;
        let is = |p: Pose| if pose == p { 1.0 } else { 0.0 };
        let targets = [
            (if on_ground { 0.0 } else { 1.0 }, BLEND_OMEGA_FAST),
            (is(Pose::Sit), BLEND_OMEGA),
            (is(Pose::Wave), BLEND_OMEGA),
            (is(Pose::Clap), BLEND_OMEGA),
            (is(Pose::Dance), BLEND_OMEGA),
            (is(Pose::Fish), BLEND_OMEGA),
            // 바닥에 앉고 엎드리는 건 몸 전체가 움직여 조금 천천히
            (is(Pose::SitGround), BLEND_OMEGA * 0.75),
            (is(Pose::Lie), BLEND_OMEGA * 0.6),
        ];
        let mut vel = self.vel;
        for (i, (value, (target, omega))) in [
            &mut self.air,
            &mut self.sit,
            &mut self.wave,
            &mut self.clap,
            &mut self.dance,
            &mut self.fish,
            &mut self.ground,
            &mut self.lie,
        ]
        .into_iter()
        .zip(targets)
        .enumerate()
        {
            critically_damped(value, &mut vel[i], target, omega, dt);
        }
        self.vel = vel;
    }

    /// 벽 타기 비중 (벽에 붙고 떨어질 때 빠르게)
    pub fn step_climb(&mut self, climbing: bool, dt: f32) {
        let target = if climbing { 1.0 } else { 0.0 };
        critically_damped(
            &mut self.climb,
            &mut self.vel[8],
            target,
            BLEND_OMEGA_FAST,
            dt,
        );
    }

    /// 신나는 동작을 하는 정도 (웃는 얼굴)
    pub fn cheerful(&self) -> f32 {
        let emote = match self.emote_now {
            Some((
                Emote::Cheer
                | Emote::Laugh
                | Emote::Heart
                | Emote::ThumbsUp
                | Emote::StepDance
                | Emote::SwayDance,
                _,
            )) => self.emote,
            _ => 0.0,
        };
        self.wave + self.clap + self.dance + emote
    }

    /// 자세·시선·가는 방향·감정 표현을 dt만큼 옮긴다
    pub fn step_body(&mut self, motion: &Motion, pose: Pose, yaw: f32, dt: f32) {
        use std::f32::consts::PI;
        let first = self.last_yaw.is_none();
        let k = |rate: f32| {
            if first { 1.0 } else { 1.0 - (-rate * dt).exp() }
        };
        let is = |on: bool| if on { 1.0 } else { 0.0 };
        let [vc, vp, vv, ve] = &mut self.vel_body;
        let prone = is(motion.stance == Stance::Prone);
        critically_damped(&mut self.prone, vp, prone, BLEND_OMEGA * 0.62, dt);
        let crouch = is(motion.stance == Stance::Crouch);
        critically_damped(&mut self.crouch, vc, crouch, BLEND_OMEGA * 0.95, dt);
        let over = is(motion.vault.is_some());
        critically_damped(&mut self.vault, vv, over, 24.0, dt);
        if let Some(v) = &motion.vault {
            // 네트워크로 듬성듬성 받아도 매끄럽게: 시간대로 나아가며 받은 값에 맞춘다
            let at = terrive_shared::movement::vault_progress(v);
            let step = dt / terrive_shared::movement::VAULT_TIME;
            self.vault_at = if self.vault < 0.3 {
                at
            } else {
                (self.vault_at + step + (at - self.vault_at) * 0.1).min(1.0)
            };
        } else {
            self.vault_at = (self.vault_at + dt * 1.5).min(1.0);
        }
        self.lean += (motion.lean as f32 - self.lean) * k(9.0);

        // 제자리에서 도는 빠르기
        let rate = self
            .last_yaw
            .map_or(0.0, |l| angle_delta(yaw, l) / dt.max(1e-4));
        self.last_yaw = Some(yaw);
        let still = 1.0 - smooth(0.2, 0.8, self.speed);
        let turning = smooth(0.4, 2.0, rate.abs()) * still * is(motion.on_ground);
        self.turn += (turning - self.turn) * k(if turning > self.turn { 16.0 } else { 7.0 });

        // 가는 방향: 거의 서 있으면 앞으로
        let v = motion.velocity;
        let speed = v.length();
        let goal = if speed > 0.3 && motion.face_look {
            let a = v.x.atan2(v.z) - yaw;
            [a.sin(), a.cos()]
        } else {
            [0.0, 1.0]
        };
        let t = k(11.0);
        // 정반대로 바뀔 때 가운데를 지나며 멈추지 않게 조금 비켜 간다
        let flip = self.heading[0] * goal[0] + self.heading[1] * goal[1] < -0.9;
        for i in 0..2 {
            self.heading[i] += (goal[i] - self.heading[i]) * t;
        }
        if flip {
            self.heading[0] += 0.12;
        }

        // 시선: 등 뒤 쪽을 보면 앞으로 되돌린다
        let look = motion.look.map_or([0.0, 0.0], |l| {
            let a = angle_delta(l.yaw, yaw);
            let w = 1.0 - smooth(1.9, 2.6, a.abs().min(PI));
            [a.clamp(-1.3, 1.3) * w, l.pitch.clamp(-0.9, 0.9) * w]
        });
        for i in 0..2 {
            self.look[i] += (look[i] - self.look[i]) * k(9.0);
        }

        // 감정 표현: 다른 것으로 바꾸면 앞의 것은 잠깐 남아 사라진다
        let now = match pose {
            Pose::Emote(e) => Some(e),
            _ => None,
        };
        if let Some((_, t)) = &mut self.emote_now {
            *t += dt;
        }
        if let Some((_, t, w)) = &mut self.emote_before {
            *t += dt;
            *w -= dt / 0.3;
            if *w <= 0.0 {
                self.emote_before = None;
            }
        }
        if let Some(e) = now
            && self
                .emote_now
                .is_none_or(|(o, _)| o != e || self.emote < 0.05)
        {
            self.emote_before = self
                .emote_now
                .filter(|_| self.emote > 0.05)
                .map(|(o, t)| (o, t, 1.0));
            self.emote_now = Some((e, 0.0));
        }
        critically_damped(&mut self.emote, ve, is(now.is_some()), BLEND_OMEGA, dt);
    }

    /// 쉬는 자세(의자·바닥에 앉기, 엎드리기)의 비중
    pub fn resting(&self) -> f32 {
        (self.sit + self.ground + self.lie).min(1.0)
    }

    /// 처음 나타날 때는 섞지 않고 바로 그 자세로
    pub fn settled(pose: Pose, ground_speed: f32, on_ground: bool) -> Blend {
        let mut b = Blend {
            heading: [0.0, 1.0],
            ..Default::default()
        };
        b.step(pose, ground_speed, on_ground, 10.0);
        b
    }

    /// 처음 나타날 때: 이동 상태까지 바로 맞춘다
    pub fn settled_with(pose: Pose, motion: &Motion, yaw: f32) -> Blend {
        let mut b = Self::settled(pose, motion.ground_speed, motion.on_ground);
        b.step_body(motion, pose, yaw, 10.0);
        if let Some((_, t)) = &mut b.emote_now {
            *t = 0.0;
        }
        b
    }
}

/// 몸의 관성 반응: 빨라지면 앞으로, 서면 뒤로 기울고, 돌면 안쪽으로 눕고, 착지하면 무릎을 굽혀 받는다.
/// 매 프레임 이동 결과(속력·방향·위아래 속력)에서 따라간다 (서버가 보내는 값만으로 남의 캐릭터도 된다).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BodyDynamics {
    /// 관절 시험: 이 뼈들만 이만큼 꺾고 나머지는 기본 자세로 (확인용 그림에서만)
    pub probe: Option<[(Bone, Vec3); 4]>,
    /// 앞뒤 기울기 (라디안, +가 앞으로)
    pub lean_forward: f32,
    /// 옆 기울기 (라디안, 도는 쪽 안으로)
    pub lean_side: f32,
    /// 고개를 도는 쪽으로 먼저 돌리는 정도 (라디안)
    pub look: f32,
    /// 착지 충격 (0~1, 금방 풀린다)
    pub land: f32,
    /// 높은 데서 떨어지며 달리던 중이면 앞구르기 (진행 0..1, 0이면 안 구름)
    pub roll: f32,
    /// 머리카락·치마 용수철 (앞뒤, 옆 각도와 각속도)
    pub hair: Spring2,
    pub skirt: Spring2,
    /// 꼬리
    pub tail: crate::cloth::TailSwing,
    /// 도는 빠르기 (rad/s, 부드럽게)
    pub spin: f32,
    /// 윗몸이 목표 자세를 늦게 따라온 각도 (처음 프레임은 None: 목표 그대로)
    pub follow: Option<Follow>,
    /// 직전 프레임 값들 (처음 프레임은 None)
    last: Option<(f32, f32, f32, bool)>,
    /// 속력 변화를 부드럽게 (m/s²)
    accel: f32,
}

/// 목표 자세를 용수철처럼 늦게 따라가는 뼈와 그 빠르기 (고유 진동수, rad/s).
/// 몸통에서 멀수록 느슨해서, 몸이 서거나 팔을 들면 팔뚝·손이 한 박자 늦게 따라와 살짝 넘쳤다가 멎는다.
/// 다리는 넣지 않는다 (디딘 발이 미끄러지지 않게)
const FOLLOW: [(Bone, f32); 10] = [
    (Bone::Chest, 38.0),
    (Bone::Head, 24.0),
    (Bone::ShoulderL, 26.0),
    (Bone::ShoulderR, 26.0),
    (Bone::ArmL, 30.0),
    (Bone::ArmR, 30.0),
    (Bone::ForearmL, 22.0),
    (Bone::ForearmR, 22.0),
    (Bone::HandL, 15.0),
    (Bone::HandR, 15.0),
];
/// 감쇠비 (1보다 작으면 살짝 넘쳤다가 멎는다)
const FOLLOW_DAMPING: f32 = 0.62;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Follow {
    rot: [Vec3; BONE_COUNT],
    vel: [Vec3; BONE_COUNT],
}

/// 두 축(앞뒤 x, 옆 z) 용수철: 목표 각도로 끌려가며 출렁인다
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spring2 {
    pub angle: [f32; 2],
    pub velocity: [f32; 2],
}

impl Spring2 {
    fn step(&mut self, target: [f32; 2], stiffness: f32, damping: f32, limit: f32, dt: f32) {
        // 프레임이 길어도 튀지 않게 잘게 나눠 푼다
        let n = (dt / (1.0 / 120.0)).ceil().clamp(1.0, 8.0);
        let h = dt / n;
        for _ in 0..n as usize {
            for i in 0..2 {
                let acc = stiffness * (target[i] - self.angle[i]) - damping * self.velocity[i];
                self.velocity[i] += acc * h;
                self.angle[i] = (self.angle[i] + self.velocity[i] * h).clamp(-limit, limit);
            }
        }
    }
}

/// 구를 만큼 빠르게 떨어진 착지 (m/s): 약 2.3m 높이
const ROLL_FALL_SPEED: f32 = 12.0;
/// 앞구르기 시간 (초)
const ROLL_TIME: f32 = 0.55;

/// 각도 차이 (-π..π)
fn angle_delta(a: f32, b: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a - b + PI).rem_euclid(TAU) - PI
}

impl BodyDynamics {
    /// 이번 프레임 이동 결과로 기울기·충격을 갱신한다
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        speed: f32,
        yaw: f32,
        vertical: f32,
        on_ground: bool,
        phase: f32,
        time: f32,
        dt: f32,
    ) {
        if dt <= 0.0 {
            return;
        }
        let Some((last_speed, last_yaw, last_vertical, was_ground)) = self.last else {
            self.last = Some((speed, yaw, vertical, on_ground));
            return;
        };
        self.last = Some((speed, yaw, vertical, on_ground));
        let k = |rate: f32| 1.0 - (-rate * dt).exp();
        self.accel += ((speed - last_speed) / dt - self.accel) * k(12.0);
        let turn = angle_delta(yaw, last_yaw) / dt;
        self.spin += (turn - self.spin) * k(14.0);
        // 빨라지면 앞으로, 급히 서면 뒤로 버틴다 (공중에서는 덜)
        let ground = if on_ground { 1.0 } else { 0.3 };
        let forward = (self.accel * 0.014).clamp(-0.22, 0.18) * ground;
        // 도는 쪽 안으로 눕는다: 원심 가속(속력 × 회전 빠르기)에 비례
        let side = (-turn * speed * 0.022).clamp(-0.30, 0.30) * ground;
        self.lean_forward += (forward - self.lean_forward) * k(9.0);
        self.lean_side += (side - self.lean_side) * k(7.0);
        self.look += ((turn * 0.12).clamp(-0.5, 0.5) - self.look) * k(10.0);
        // 착지: 떨어지던 빠르기만큼 무릎을 굽혀 받고 금방 일어선다
        let landed = on_ground && !was_ground;
        if landed {
            if -last_vertical > ROLL_FALL_SPEED && speed > 2.5 {
                // 달리다 높은 데서 떨어지면 앞으로 굴러 받는다
                self.roll = 1e-3;
            } else {
                self.land = self.land.max((-last_vertical / 13.0).clamp(0.2, 1.0));
            }
            // 착지 충격에 머리카락·치마가 튄다
            let kick = (-last_vertical / 10.0).clamp(0.0, 1.5);
            self.hair.velocity[0] -= 2.5 * kick;
            self.skirt.velocity[0] -= 3.0 * kick;
        }
        self.land *= (-7.0 * dt).exp();
        if self.roll > 0.0 {
            self.roll += dt / ROLL_TIME;
            if self.roll >= 1.0 {
                self.roll = 0.0;
            }
        }

        // 머리카락·치마: 달리면 뒤로 날리고, 빨라지면 뒤처지고 서면 앞으로 쏠리고,
        // 돌면 바깥으로 쏠리며, 걸음마다·바람에 살랑인다 (+x가 뒤로, +z가 왼쪽으로)
        let walk = (speed / 5.0).min(1.0);
        let fly = if on_ground {
            0.0
        } else {
            (-vertical * 0.015).clamp(-0.1, 0.15)
        };
        let breeze = (time * 1.3).sin() * 0.03 + (time * 2.9).sin() * 0.015;
        let hair_target = [
            speed * 0.022 + self.accel * 0.01 + fly + (2.0 * phase).cos() * 0.04 * walk,
            -turn * speed * 0.012 + breeze,
        ];
        self.hair.step(hair_target, 58.0, 5.0, 0.6, dt);
        let skirt_target = [
            speed * 0.014 + self.accel * 0.008 + fly * 1.5 + (2.0 * phase).sin() * 0.05 * walk,
            -turn * speed * 0.01 + breeze * 0.6 + phase.sin() * 0.04 * walk,
        ];
        self.skirt.step(skirt_target, 110.0, 7.0, 0.35, dt);
    }
}

impl BodyDynamics {
    /// 늦게 따라오기를 뺀 것 (목표 자세를 구할 때)
    pub fn without_follow(&self) -> BodyDynamics {
        BodyDynamics {
            follow: None,
            ..*self
        }
    }

    /// 윗몸을 목표 자세 쪽으로 dt만큼 따라가게 한다 (오래 멈췄다 오면 바로 맞춘다)
    pub fn follow_step(&mut self, target: &BodyPose, dt: f32) {
        let f = match &mut self.follow {
            Some(f) if dt < 0.1 => f,
            _ => {
                self.follow = Some(Follow {
                    rot: target.rot,
                    vel: [Vec3::ZERO; BONE_COUNT],
                });
                return;
            }
        };
        let n = (dt * 240.0).ceil().clamp(1.0, 24.0);
        let h = dt / n;
        let goal: [Vec3; BONE_COUNT] =
            std::array::from_fn(|i| crate::moves::nearest(target.rot[i], f.rot[i]));
        for _ in 0..n as usize {
            for (bone, w) in FOLLOW {
                let i = bone.index();
                let acc = (goal[i] - f.rot[i]) * (w * w) - f.vel[i] * (2.0 * FOLLOW_DAMPING * w);
                f.vel[i] += acc * h;
                f.rot[i] += f.vel[i] * h;
            }
        }
    }
}

/// 모션 입력
#[derive(Debug, Clone, Copy)]
pub struct Drive {
    pub blend: Blend,
    /// 걸음 진행 (라디안, 걸은 거리에 비례)
    pub phase: f32,
    /// 계속 흐르는 시간 (초)
    pub time: f32,
    /// 위아래 속력 (점프 중 올라가면 +)
    pub vertical: f32,
    /// 이 캐릭터의 엉덩이 관절 높이 (앉을 때 의자에 맞춘다)
    pub hip_height: f32,
    /// 온몸의 배율 (키): 앉을 때 의자와 바닥에 맞춘다
    pub size: f32,
    /// 이 캐릭터의 관절 위치 (다리 길이로 발 디딜 자리를 맞춘다)
    pub pivots: [Vec3; BONE_COUNT],
    /// 관성 반응 (기울기는 온몸에 따로 걸고, 여기서는 착지·고개·윗몸을 더한다)
    pub dynamics: BodyDynamics,
}

/// 지금 자세
pub fn animate(d: &Drive) -> BodyPose {
    if let Some(bent) = &d.dynamics.probe {
        let mut pose = BodyPose::default();
        for (bone, r) in bent {
            pose.add(*bone, r.x, r.y, r.z);
        }
        shoulders(&mut pose, &d.pivots);
        return pose;
    }
    let b = &d.blend;
    let mut pose = locomotion(d);
    crate::moves::settle_body(&mut pose, d, smooth(0.05, 0.9, b.speed));
    if b.air > 0.001 {
        pose = pose.lerp(&airborne(d), b.air);
    }
    let actions = [
        (b.sit, sit as fn(&Drive) -> BodyPose),
        (b.wave, wave),
        (b.clap, clap),
        (b.dance, dance),
        (b.fish, fish),
        (b.ground, sit_ground),
        (b.lie, lie_down),
    ];
    for (w, clip) in actions {
        if w > 0.001 {
            pose = pose.lerp(&clip(d), w.min(1.0));
        }
    }
    if b.emote > 0.001
        && let Some((e, t)) = b.emote_now
    {
        let mut act = crate::moves::emote(d, e, t);
        if let Some((o, t, w)) = b.emote_before {
            act = act.lerp(&crate::moves::emote(d, o, t), smooth(0.0, 1.0, w));
        }
        pose = pose.lerp(&act, b.emote);
    }
    if b.prone > 0.001 {
        pose = pose.lerp(&crate::moves::crawl(d), b.prone);
    }
    if b.climb > 0.001 {
        pose = pose.lerp(&climb(d), b.climb.min(1.0));
    }
    if b.vault > 0.001 {
        pose = pose.lerp(&crate::moves::vault(d), b.vault);
    }
    crate::moves::look_at(&mut pose, d);
    react(&mut pose, d);
    shoulders(&mut pose, &d.pivots);
    // 윗몸은 목표 자세를 늦게 따라온 각도로 (systems의 walk_animation이 매 프레임 따라가게 한다)
    if let Some(f) = &d.dynamics.follow {
        for (bone, _) in FOLLOW {
            pose.rot[bone.index()] = f.rot[bone.index()];
        }
    }
    pose
}

/// 벽 타기: 손을 번갈아 위로 뻗고 다리를 번갈아 올린다. 멈추면 두 손으로 매달려 다리가 살랑인다
fn climb(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    let moving = (d.vertical.abs() / 2.0).min(1.0);
    let s = d.phase.sin() * moving;
    let hang = 1.0 - moving;
    let dangle = (d.time * 2.1).sin() * 0.12 * hang;
    pose.set(Bone::ArmL, -2.75 + s * 0.45, 0.0, 0.25);
    pose.set(Bone::ArmR, -2.75 - s * 0.45, 0.0, -0.25);
    pose.set(Bone::ForearmL, -0.35 - s.max(0.0) * 0.7, 0.0, 0.0);
    pose.set(Bone::ForearmR, -0.35 - (-s).max(0.0) * 0.7, 0.0, 0.0);
    pose.set(Bone::ThighL, -0.5 - s.max(0.0) * 0.8 + dangle, 0.0, 0.08);
    pose.set(
        Bone::ThighR,
        -0.5 - (-s).max(0.0) * 0.8 - dangle,
        0.0,
        -0.08,
    );
    pose.set(Bone::ShinL, 0.8 + s.max(0.0) * 0.7 - 0.4 * hang, 0.0, 0.0);
    pose.set(
        Bone::ShinR,
        0.8 + (-s).max(0.0) * 0.7 - 0.4 * hang,
        0.0,
        0.0,
    );
    pose.set(Bone::Chest, 0.12, s * 0.1, 0.0);
    // 벽을 올려다본다
    pose.set(Bone::Head, -0.35, 0.0, 0.0);
    pose.offset.y = -0.05 * hang;
    pose
}

/// 관성 반응을 자세에 더한다: 착지하면 무릎을 굽혀 받고, 도는 쪽을 먼저 보고, 서면 팔이 앞으로 쏠린다
fn react(pose: &mut BodyPose, d: &Drive) {
    let dy = &d.dynamics;
    let free = 1.0 - d.blend.resting();
    // 착지: 허벅지와 정강이를 같이 굽혀 발은 제자리, 엉덩이만 내려간다
    let a = 0.6 * dy.land * free;
    if a > 0.001 {
        pose.add(Bone::ThighL, -a, 0.0, 0.0);
        pose.add(Bone::ThighR, -a, 0.0, 0.0);
        pose.add(Bone::ShinL, 2.0 * a, 0.0, 0.0);
        pose.add(Bone::ShinR, 2.0 * a, 0.0, 0.0);
        pose.add(Bone::FootL, -a, 0.0, 0.0);
        pose.add(Bone::FootR, -a, 0.0, 0.0);
        pose.offset.y -= d.hip_height * (1.0 - a.cos());
        pose.add(Bone::Chest, 0.5 * a, 0.0, 0.0);
        pose.add(Bone::Head, -0.25 * a, 0.0, 0.0);
        pose.add(Bone::ArmL, -0.3 * a, 0.0, 0.5 * a);
        pose.add(Bone::ArmR, -0.3 * a, 0.0, -0.5 * a);
    }
    // 앞구르기: 쪼그려 앉으며 몸을 공처럼 웅크린다 (회전은 온몸 변환에서, 땅에 묻히지 않게 거기서 들어 올린다)
    if dy.roll > 0.0 {
        let w = (std::f32::consts::PI * dy.roll).sin();
        pose.add(Bone::ThighL, -1.7 * w, 0.0, 0.0);
        pose.add(Bone::ThighR, -1.7 * w, 0.0, 0.0);
        pose.add(Bone::ShinL, 2.2 * w, 0.0, 0.0);
        pose.add(Bone::ShinR, 2.2 * w, 0.0, 0.0);
        pose.offset.y -= d.hip_height * 0.45 * w;
        pose.add(Bone::Chest, 1.0 * w, 0.0, 0.0);
        pose.add(Bone::Head, 0.6 * w, 0.0, 0.0);
        pose.add(Bone::ArmL, -1.2 * w, 0.0, 0.0);
        pose.add(Bone::ArmR, -1.2 * w, 0.0, 0.0);
        pose.add(Bone::ForearmL, -1.2 * w, 0.0, 0.0);
        pose.add(Bone::ForearmR, -1.2 * w, 0.0, 0.0);
    }
    // 머리카락·치마 용수철
    pose.set(Bone::Hair, dy.hair.angle[0], 0.0, dy.hair.angle[1]);
    pose.add(
        Bone::Skirt,
        dy.skirt.angle[0] * free,
        0.0,
        dy.skirt.angle[1] * free,
    );
    // 도는 쪽을 먼저 본다
    pose.add(Bone::Head, 0.0, dy.look * free, 0.0);
    pose.add(Bone::Chest, 0.0, dy.look * 0.35 * free, 0.0);
    // 급히 서면 팔이 앞으로 쏠리고 윗몸이 버틴다, 출발하면 팔이 뒤로 남는다
    let surge = (-dy.lean_forward * 2.5).clamp(-0.4, 0.4) * free;
    pose.add(Bone::ArmL, -surge, 0.0, 0.0);
    pose.add(Bone::ArmR, -surge, 0.0, 0.0);
    pose.add(Bone::Chest, -dy.lean_forward * 0.6 * free, 0.0, 0.0);
}

/// 어깨: 팔을 옆·앞·위로 들수록 어깨가 따라 올라가고 (들어 올린 만큼 팔은 덜 돌려 손은 제자리),
/// 팔을 앞으로 내밀면 어깨도 앞으로, 뒤로 젖히면 뒤로 간다. 어깨는 몸통에 붙어 있지 않고 팔을 거든다
pub fn shoulders(pose: &mut BodyPose, pivots: &[Vec3; BONE_COUNT]) {
    use Bone::*;
    let p = |b: Bone| pivots[b.index()];
    for (shoulder, arm, fore, hand, sign) in [
        (ShoulderL, ArmL, ForearmL, HandL, 1.0),
        (ShoulderR, ArmR, ForearmR, HandR, -1.0),
    ] {
        // 팔이 향하는 쪽: 늘어뜨린 데서 든 각도를 옆·앞뒤로 나눈다
        let turn = crate::moves::rot(pose.rot[arm.index()]);
        let to = turn.transform_point(-Vec3::Y);
        let lift = (-to.y).clamp(-1.0, 1.0).acos();
        let flat = (to.x * to.x + to.z * to.z).sqrt().max(1e-3);
        let forward = lift * (to.z / flat).max(0.0);
        let back = lift * (-to.z / flat).max(0.0);
        let raise = smooth(0.5, 2.6, lift) * 0.6;
        // 앞으로 내밀면 어깨가 앞으로 (왼쪽은 y가 -일 때 앞으로)
        let reach = (forward.min(1.6) * 0.09 - back.min(1.0) * 0.08) * sign;
        pose.add(shoulder, 0.0, -reach, raise * sign);
        // 어깨가 돈 만큼 팔을 되돌려 손은 가려던 자리에
        // (어깨 관절이 옮겨 간 만큼은 팔을 다시 겨눈다)
        let own = crate::moves::rot(Vec3::new(0.0, -reach, raise * sign));
        let bent = crate::moves::rot(pose.rot[fore.index()]);
        let reach =
            turn.transform_point(p(fore) - p(arm) + bent.transform_point(p(hand) - p(fore)));
        let out = p(arm) - p(shoulder);
        let moved = own.transform_point(out) - out;
        let turn = crate::bend::toward(reach, reach - moved) * turn;
        pose.rot[arm.index()] = crate::moves::angles(&(crate::moves::turned_back(&own) * turn));
    }
}

/// 숨쉬기: 가슴이 살짝 오르내리고 고개가 아주 조금 움직인다
pub fn breathe(pose: &mut BodyPose, t: f32) {
    let b = (t * 1.6).sin();
    pose.add(Bone::Chest, b * 0.028, 0.0, 0.0);
    pose.add(
        Bone::Head,
        -b * 0.02,
        (t * 0.47).sin() * 0.06,
        (t * 0.31).sin() * 0.03,
    );
    pose.add(Bone::ArmL, 0.0, 0.0, 0.03 + b * 0.012);
    pose.add(Bone::ArmR, 0.0, 0.0, -0.03 - b * 0.012);
    // 숨을 들이쉬면 어깨가 아주 살짝 올라간다
    pose.add(Bone::ShoulderL, 0.0, 0.0, b * 0.012);
    pose.add(Bone::ShoulderR, 0.0, 0.0, -b * 0.012);
    pose.offset.y += b * 0.004;
}

/// 서 있는 자세: 한쪽 다리에 무게를 싣는다 (그쪽 엉덩이가 올라가고 반대 무릎은 살짝 굽는다,
/// 어깨는 엉덩이와 반대로 기운다). 몇 초에 한 번 무게를 천천히 옮기고, 가끔 고개를 돌려 둘러본다.
/// weight: 서 있는 정도 (걸으면 0)
fn idle_stance(pose: &mut BodyPose, t: f32, weight: f32) {
    if weight <= 0.0 {
        return;
    }
    let w = weight;
    // -1(왼발에 무게) ~ 1(오른발에 무게): 한쪽에 몇 초 머물렀다가 천천히 옮긴다
    let side = smooth(-0.5, 0.5, (t * 0.42).sin()) * 2.0 - 1.0;
    let roll = -side * 0.085 * w;
    let shift = -side * 0.028 * w;
    pose.offset.x += shift;
    pose.add(Bone::Hips, 0.0, side * 0.08 * w, roll);
    pose.add(Bone::Chest, -0.02 * w, -side * 0.10 * w, -roll * 1.6);
    pose.add(Bone::Head, 0.0, 0.0, roll * 0.6);
    // 다리는 엉덩이가 옮겨 가도 발이 제자리에 있게 기울이고, 무게를 싣지 않은 다리는 무릎을 굽혀 앞으로
    let (free_l, free_r) = ((side).max(0.0), (-side).max(0.0));
    let lean = -shift / 0.62 - roll;
    for (thigh, shin, foot, free, out) in [
        (Bone::ThighL, Bone::ShinL, Bone::FootL, free_l, 1.0),
        (Bone::ThighR, Bone::ShinR, Bone::FootR, free_r, -1.0),
    ] {
        let z = lean + out * (0.02 * free - 0.004) * w;
        pose.add(thigh, -0.16 * free * w, out * (0.06 + 0.16 * free) * w, z);
        pose.add(shin, 0.30 * free * w, 0.0, 0.0);
        // 발바닥은 땅에 붙인 채로 (굽힌 다리는 발끝을 살짝 밖으로)
        pose.add(
            foot,
            (-0.14 * free - 0.01) * w,
            out * 0.1 * free * w,
            -z - roll,
        );
    }
    // 가끔 고개를 돌려 둘러본다
    let glance = smooth(0.82, 1.0, (t * 0.61).sin()) * (t * 0.17).sin().signum() * 0.4;
    pose.add(Bone::Head, -0.03 * w, glance * w, 0.0);
    // 팔은 몸 옆에 힘을 빼고 늘어뜨린다. 모델의 팔은 10도쯤 벌어져 있어서 그만큼 안으로 내린다.
    // 팔꿈치는 살짝 굽히고, 손목은 살짝 안으로
    pose.add(Bone::ArmL, 0.04 * w, 0.0, -0.05 * w);
    pose.add(Bone::ArmR, 0.04 * w, 0.0, 0.05 * w);
    pose.add(Bone::ForearmL, -0.2 * w, 0.0, -0.015 * w);
    pose.add(Bone::ForearmR, -0.2 * w, 0.0, 0.015 * w);
    pose.add(Bone::HandL, -0.12 * w, 0.0, 0.12 * w);
    pose.add(Bone::HandR, -0.12 * w, 0.0, -0.12 * w);
}

pub fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 둘 중 작은 값을 부드럽게 (꺾이지 않게)
fn soft_min(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    mix(b, a, h) - k * h * (1.0 - h)
}

/// 걸음새: 속력에 따라 걷기 → 가볍게 뛰기 → 전력 질주로 이어진다
#[derive(Debug, Clone, Copy)]
pub struct Gait {
    /// 한 주기(두 걸음) 동안 나아가는 거리 (m)
    pub cycle: f32,
    /// 발이 땅을 딛고 있는 동안 몸 아래로 밀려 지나가는 거리 (m)
    pub stance: f32,
    /// 발을 드는 높이 (m)
    pub lift: f32,
    /// 디딜 때 엉덩이보다 앞에 놓는 몫 (나머지는 뒤로 밀어 찬다)
    pub ahead: f32,
    /// 뛰는 정도 (0 걷기 ~ 1 뛰기), 질주 정도
    pub run: f32,
    pub sprint: f32,
}

impl Gait {
    pub fn at(speed: f32) -> Gait {
        let v = speed.max(0.0);
        let run = smooth(2.4, 4.2, v);
        let sprint = smooth(5.5, 9.0, v);
        // 걸음은 길고 발놀림은 느긋하게: 달리면 두 발이 모두 떠 있는 때가 길다
        let cycle = mix(0.32 + 0.38 * v, 1.65 + 0.23 * v, run).max(0.25);
        Gait {
            cycle,
            stance: mix(0.56 * cycle, 0.52 + 0.013 * v, run),
            lift: mix(0.03 + 0.03 * v.min(2.0), mix(0.20, 0.31, sprint), run),
            ahead: mix(0.5, 0.36, run),
            run,
            sprint,
        }
    }

    /// 옆으로 걸으면 걸음을 짧게 (두 다리가 엇갈려 꼬이지 않게). side: 옆으로 가는 정도 (0~1)
    pub fn sideways(mut self, side: f32) -> Gait {
        let k = 1.0 - 0.35 * side;
        self.cycle *= k;
        self.stance *= k;
        self
    }

    /// 한 주기 중 발이 땅에 닿아 있는 몫
    fn duty(&self) -> f32 {
        (self.stance / self.cycle).clamp(0.12, 0.7)
    }
}

/// 걸음 진행 빠르기 (라디안/초): 디딘 발이 땅에 붙어 있게 걸음새의 한 주기 거리에 맞춘다
pub fn stride_rate(speed: f32, smoothed: f32, side: f32) -> f32 {
    std::f32::consts::TAU * speed / Gait::at(smoothed).sideways(side).cycle
}

/// 한 다리의 발 계획 (엉덩이 관절 기준)
#[derive(Debug, Clone, Copy)]
struct FootPlan {
    /// 엉덩이 관절보다 앞으로 (m)
    z: f32,
    /// 발목이 서 있을 때보다 높이 (m)
    lift: f32,
    /// 발 기울기 (+가 발끝이 아래로)
    pitch: f32,
    /// 땅을 딛고 있으면 디딘 진행 (0~1)
    contact: Option<f32>,
}

fn hermite(p0: f32, m0: f32, p1: f32, m1: f32, t: f32) -> f32 {
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * p0
        + (t3 - 2.0 * t2 + t) * m0
        + (-2.0 * t3 + 3.0 * t2) * p1
        + (t3 - t2) * m1
}

/// 주기 위치 u(0~1, 0 = 뒤꿈치가 닿는 순간)의 발
fn plan_foot(g: &Gait, u: f32, foot_len: f32) -> FootPlan {
    use std::f32::consts::PI;
    let d = g.duty();
    let s = g.stance;
    let front = g.ahead * s;
    let back = front - s;
    // 걸을 때는 뒤꿈치로 디디고(발끝을 든다), 뛸 때는 발 앞쪽으로 디딘다
    let strike = mix(0.3, 0.08, g.run);
    // 찰 때 발끝을 아래로 (뒤꿈치가 들린다)
    let push = mix(0.6, 1.05, g.run);
    if u < d {
        let k = u / d;
        let pitch = -strike * (1.0 - smooth(0.0, 0.3, k)) + push * smooth(0.5, 1.0, k).powi(2);
        // 뒤꿈치를 들면 발볼을 중심으로 돌아 발목이 올라간다
        FootPlan {
            z: front - s * k,
            lift: foot_len * pitch.max(0.0).sin(),
            pitch,
            contact: Some(k),
        }
    } else {
        let w = (u - d) / (1.0 - d);
        // 떼고 닿을 때 발이 몸에 대해 움직이던 빠르기를 어느 정도 이어받는다 (뒤로 차올렸다 앞으로 뻗는다)
        let m = -s * (1.0 - d) / d * 0.45;
        let z = hermite(back, m, front, m, w);
        // 발을 드는 높이: 뛸 때는 일찍(뒤꿈치를 엉덩이 쪽으로 차올린다), 걸을 때는 가운데
        let peak = mix(0.5, 0.36, g.run);
        let arc = (PI * w.powf(0.5f32.ln() / peak.ln())).sin();
        let toe_off = foot_len * push.sin() * (1.0 - smooth(0.0, 0.35, w));
        let pitch = push * (1.0 - smooth(0.0, 0.45, w)) - strike * smooth(0.55, 1.0, w);
        FootPlan {
            z,
            lift: g.lift * arc + toe_off,
            pitch,
            contact: None,
        }
    }
}

/// 두 마디 다리를 발목 목표에 맞춘다 (앞으로 fwd, 아래로 down): (허벅지, 정강이) 앞뒤 각도
fn leg_ik(fwd: f32, down: f32, a: f32, b: f32) -> (f32, f32) {
    use std::f32::consts::PI;
    let dist = (fwd * fwd + down * down)
        .sqrt()
        .clamp((a - b).abs() + 1e-3, (a + b) * 0.9995);
    let phi = fwd.atan2(down);
    let alpha = ((a * a + dist * dist - b * b) / (2.0 * a * dist))
        .clamp(-1.0, 1.0)
        .acos();
    let inner = ((a * a + b * b - dist * dist) / (2.0 * a * b))
        .clamp(-1.0, 1.0)
        .acos();
    (-(phi + alpha), PI - inner)
}

/// 서 있기 → 걷기 → 뛰기 (속력에 따라 이어진다).
/// 발을 디딜 자리를 먼저 정하고 다리 각도는 거기에 맞춘다: 디딘 발은 땅에 붙어 미끄러지지 않고,
/// 엉덩이는 다리가 닿는 만큼 오르내린다. 윗몸은 다리보다 한 박자씩 늦게 따라온다.
fn locomotion(d: &Drive) -> BodyPose {
    use std::f32::consts::TAU;
    let mut idle = BodyPose::default();
    breathe(&mut idle, d.time);
    idle_stance(&mut idle, d.time, 1.0);
    crate::moves::fidget(&mut idle, d);
    let speed = d.blend.speed;
    let moving = smooth(0.05, 0.9, speed);
    if moving <= 0.001 {
        return idle;
    }
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    // 몸이 향한 쪽을 기준으로 가는 방향
    let (hx, hz) = {
        let [x, z] = d.blend.heading;
        let n = (x * x + z * z).sqrt();
        if n > 1e-3 { (x / n, z / n) } else { (0.0, 1.0) }
    };
    let g = Gait::at(speed).sideways(hx.abs());
    let duty = g.duty();
    let pv = &d.pivots;
    let leg_len = |thigh: Bone, shin: Bone, foot: Bone| {
        (
            (pv[thigh.index()] - pv[shin.index()]).length(),
            (pv[shin.index()] - pv[foot.index()]).length(),
        )
    };
    let u_l = (d.phase / TAU).rem_euclid(1.0);
    let legs = [
        (Bone::ThighL, Bone::ShinL, Bone::FootL, u_l),
        (
            Bone::ThighR,
            Bone::ShinR,
            Bone::FootR,
            (u_l + 0.5).rem_euclid(1.0),
        ),
    ];
    let ankle = pv[Bone::FootL.index()].y;
    let foot_len = (ankle * 1.4).clamp(0.05, 0.14);
    let plans = legs.map(|(_, _, _, u)| plan_foot(&g, u, foot_len));

    // 엉덩이: 걸을 때는 디딘 다리 위로 넘어가며 오르내리고, 뛸 때는 디딜 때 눌렸다가 떠 있을 때 뜬다
    let run_bob = -0.022 - 0.036 * (2.0 * TAU * (u_l - duty * 0.5)).cos();
    let mut hip_y = mix(-0.012, run_bob, g.run);
    for (i, (thigh, shin, foot, _)) in legs.iter().enumerate() {
        if plans[i].contact.is_some() {
            let (a, b) = leg_len(*thigh, *shin, *foot);
            let reach = (a + b) * 0.995;
            let z = plans[i].z;
            let top = ankle + plans[i].lift + (reach * reach - z * z).max(0.0).sqrt()
                - pv[thigh.index()].y;
            hip_y = soft_min(hip_y, top, 0.015);
        }
    }
    pose.offset.y += hip_y;
    // 디딘 발 쪽으로 몸무게가 옮겨 간다 (걸을 때)
    let side = (TAU * (u_l - duty * 0.5)).cos();
    pose.offset.x += side * 0.017 * (1.0 - g.run);

    // 엉덩이 비틀림과 기울기: 앞으로 나간 다리 쪽 엉덩이가 앞으로, 디딘 다리 쪽이 올라간다
    // 어느 다리가 얼마나 앞에 있나 (-1~1, +가 왼다리 앞): 실제 허벅지 각도에서 구한다.
    // 뛸 때는 디딤이 짧아 허벅지가 사인 곡선과 박자가 어긋나므로, 팔·엉덩이를 거기에 맞춘다
    let (a_l, b_l) = leg_len(Bone::ThighL, Bone::ShinL, Bone::FootL);
    let hip_l = pv[Bone::ThighL.index()].y + hip_y;
    let thigh_at = |u: f32| {
        let p = plan_foot(&g, u.rem_euclid(1.0), foot_len);
        leg_ik(p.z, hip_l - (ankle + p.lift), a_l, b_l).0
    };
    let raw_lead = |u: f32| (thigh_at(u + 0.5) - thigh_at(u)) * 0.5;
    let amp = (0..12)
        .map(|i| raw_lead(i as f32 / 12.0).abs())
        .fold(1e-3, f32::max);
    let lead = |u: f32| (raw_lead(u) / amp).clamp(-1.0, 1.0);
    let fwd_l = lead(u_l);
    let twist = -fwd_l * mix(0.17, 0.23, g.run) * hz;
    let roll = side * mix(0.06, 0.035, g.run);
    // 뛸 때는 엉덩이째 앞으로 기운다 (허리만 굽히지 않게). 다리는 아래에서 되돌려 발 자리는 그대로
    let pitch = mix(0.02, mix(0.16, 0.29, g.sprint), g.run);
    // 비스듬히 가면 엉덩이를 가는 쪽으로 튼다 (뒤로 갈 때는 반대쪽)
    let turn = 0.75 * hx * hz;
    pose.add(
        Bone::Hips,
        pitch * hz,
        twist + turn,
        roll - hx * 0.06 * g.run,
    );

    for (i, (thigh, shin, foot, _)) in legs.iter().enumerate() {
        let plan = plans[i];
        let sign = if i == 0 { 1.0 } else { -1.0 };
        let _ = (thigh, shin);
        // 발은 엉덩이 관절 바로 아래에서 가는 쪽으로 오간다 (몸이 옮겨 가도 디딘 발은 제자리)
        let at = Vec3::new(
            // 두 발은 거의 한 줄 위를 딛는다 (엉덩이 너비 그대로면 뒤뚱거린다)
            pv[foot.index()].x * mix(0.88, 0.74, g.run) + hx * plan.z + sign * 0.025 * hx.abs(),
            ankle + plan.lift,
            hz * plan.z,
        );
        crate::moves::plant(
            &mut pose,
            pv,
            i == 0,
            &crate::moves::Foot {
                at,
                yaw: turn,
                pitch: plan.pitch * hz.max(-0.4),
            },
        );
    }

    // 윗몸: 팔은 반대쪽 다리를 따라 흔들리고, 팔뚝·손은 한 박자씩 늦게 따라온다
    let lag = 0.05;
    let swing = mix(0.40, mix(0.80, 1.02, g.sprint), g.run) * moving;
    let elbow = mix(0.22, mix(1.05, 1.30, g.sprint), g.run);
    let out = mix(0.05, 0.19, g.run);
    // 달리면 팔 전체가 몸 뒤로 조금 끌려간다
    let trail = mix(0.04, mix(0.20, 0.30, g.sprint), g.run) * moving;
    for (arm, fore, hand, u, sign) in [
        (Bone::ArmL, Bone::ForearmL, Bone::HandL, u_l, 1.0),
        (Bone::ArmR, Bone::ForearmR, Bone::HandR, u_l + 0.5, -1.0),
    ] {
        // 이 팔은 반대쪽 다리가 앞으로 나갈 때 앞으로
        let f = -lead(u - lag);
        let f_late = -lead(u - lag * 2.5);
        // 뛸 때는 앞으로 갈 때 몸 가운데 쪽으로 감긴다
        let cross = f.max(0.0) * 0.18 * g.run;
        pose.add(arm, trail - f * swing, 0.0, sign * (out - cross));
        pose.add(
            fore,
            -elbow - f_late.max(0.0) * mix(0.25, 0.45, g.run) * moving,
            0.0,
            0.0,
        );
        // 손목: 걸을 때는 힘을 빼 늦게 흔들리고, 뛸 때는 주먹을 쥐고 곧게
        let flop = -lead(u - lag * 4.0);
        pose.add(hand, flop * 0.14 * (1.0 - g.run), 0.0, sign * 0.08);
    }

    // 가슴: 엉덩이와 반대로 비틀려 어깨가 팔을 따라가고, 뛰면 앞으로 숙인다
    let chest_world = -twist * 0.9;
    let chest_x = mix(0.0, mix(0.07, 0.10, g.sprint), g.run);
    pose.add(
        Bone::Chest,
        chest_x * hz.max(0.2),
        chest_world - twist - turn,
        -roll * 0.9,
    );
    // 머리: 몸이 흔들려도 시선은 앞으로 (비틀림과 숙임을 되돌린다)
    let bob = (2.0 * TAU * (u_l - duty * 0.5)).cos();
    pose.add(
        Bone::Head,
        -(chest_x + pitch) * 0.78 + bob * 0.02,
        -chest_world * 0.85,
        roll * 0.3,
    );
    idle.lerp(&pose, moving)
}

/// 점프: 올라갈 때는 다리를 모으고 팔을 들고, 내려올 때는 착지 준비
fn airborne(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    let rising = (d.vertical / 6.0).clamp(-1.0, 1.0);
    let up = rising.max(0.0);
    let down = (-rising).max(0.0);
    // 뜰 때: 한 무릎을 가슴 쪽으로 당기고 다른 다리는 뒤로 길게 뻗는다.
    // 내려올 때: 두 다리가 풀려 아래로 늘어지며 땅을 찾는다
    pose.set(Bone::ThighL, mix(-0.65, -1.15, up) + down * 0.30, 0.0, 0.04);
    pose.set(Bone::ShinL, mix(0.95, 1.45, up) - down * 0.40, 0.0, 0.0);
    pose.set(Bone::ThighR, 0.30 + 0.12 * up - down * 0.28, 0.0, -0.04);
    pose.set(Bone::ShinR, 0.50 + 0.15 * up - down * 0.10, 0.0, 0.0);
    // 발끝은 뜰 때 아래로, 내려올 때는 땅을 받을 준비로 편다
    pose.set(Bone::FootL, 0.50 - down * 0.40, 0.0, 0.0);
    pose.set(Bone::FootR, 0.65 - down * 0.45, 0.0, 0.0);
    // 팔은 뜰 때 엇갈려 젓고, 내려올 때는 두 팔이 바람을 받아 옆으로 떠오른다
    pose.set(
        Bone::ArmL,
        -0.50 - up * 0.50 + down * 0.20,
        0.0,
        0.35 + down * 0.42,
    );
    pose.set(Bone::ArmR, 0.30 + up * 0.30, 0.0, -0.35 - down * 0.48);
    pose.set(Bone::ForearmL, -0.70 - down * 0.10, 0.0, 0.0);
    pose.set(Bone::ForearmR, -0.45 - 0.25 * down, 0.0, 0.0);
    pose.set(Bone::HandL, 0.0, 0.0, 0.20 * down);
    pose.set(Bone::HandR, 0.0, 0.0, -0.20 * down);
    // 몸통은 뜰 때 젖히고, 내려올 때 발밑을 본다
    pose.set(Bone::Hips, 0.08 * up + 0.06 * down, 0.0, 0.0);
    pose.set(Bone::Chest, 0.06 - up * 0.16 + down * 0.08, 0.10 * up, 0.0);
    pose.set(Bone::Head, -0.10 * up + 0.14 * down, 0.0, 0.0);
    pose
}

/// 앉기: 엉덩이를 의자 높이에, 허벅지는 앞으로, 정강이는 아래로, 손은 무릎 위
fn sit(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    pose.offset = Vec3::new(0.0, (SEAT_HEIGHT + 0.06) / d.size - d.hip_height, -0.1);
    let at = |b: Bone| d.pivots[b.index()];
    let thigh = (at(Bone::ThighL) - at(Bone::ShinL)).length().max(0.01);
    let shin = (at(Bone::ShinL) - at(Bone::FootL)).length().max(0.01);
    let hip = at(Bone::ThighL).y + pose.offset.y;
    // 다리가 의자보다 길면 무릎을 조금 세운다: 정강이가 바닥으로 곧게 내려와야 편히 앉아 보인다
    let want = at(Bone::FootL).y + shin * 0.96;
    let lift = ((want - hip) / thigh).clamp(-0.07, 0.36).asin();
    let up = -(std::f32::consts::FRAC_PI_2 + lift);
    pose.set(Bone::ThighL, up, 0.0, 0.04);
    pose.set(Bone::ThighR, up, 0.0, -0.04);
    // 그래도 남는 길이는 발이 바닥에 묻히지 않게 앞으로 뻗는다
    let knee = hip + thigh * lift.sin();
    let reach = ((knee - at(Bone::FootL).y) / shin).clamp(0.3, 1.0).acos();
    let out = (reach - 0.05).max(0.0);
    let bend = -up - 0.05 - out;
    pose.set(Bone::ShinL, bend, 0.0, 0.0);
    pose.set(Bone::ShinR, bend, 0.0, 0.0);
    pose.set(Bone::FootL, 0.05 + out, 0.0, -0.04);
    pose.set(Bone::FootR, 0.05 + out, 0.0, 0.04);
    // 윗몸은 살짝 앞으로, 손은 허벅지 위에
    pose.add(Bone::Chest, 0.08, 0.0, 0.0);
    crate::moves::hands_on_lap(&mut pose, &d.pivots);
    pose.set(Bone::HandL, 0.25, 0.0, 0.1);
    pose.set(Bone::HandR, 0.25, 0.0, -0.1);
    pose
}

/// 바닥에 앉기: 오른다리는 앞으로 뻗고 왼무릎은 세워 왼손을 얹는다, 오른손은 옆 바닥을 짚는다.
/// 숨쉬며 몸이 천천히 흔들리고, 세운 무릎이 살짝 까딱인다
fn sit_ground(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    let t = d.time;
    let pv = &d.pivots;
    // 엉덩이 관절이 허벅지 두께만큼 바닥 위에 오게
    let thigh_y = pv[Bone::ThighL.index()].y;
    pose.offset.y += 0.07 - thigh_y;
    pose.offset.z -= 0.12;
    let sway = (t * 0.8).sin();
    let toes = (t * 1.1).sin() * 0.08;
    // 두 다리를 모아 앞으로 뻗고 무릎을 살짝 굽힌다 (치마를 입어도 단정하다), 발끝은 까딱인다
    for (thigh, shin, foot, side, bend) in [
        (Bone::ThighL, Bone::ShinL, Bone::FootL, 1.0, 0.06),
        (Bone::ThighR, Bone::ShinR, Bone::FootR, -1.0, 0.0),
    ] {
        pose.set(thigh, -1.66 - bend, 0.0, -0.05 * side);
        pose.set(shin, 0.36 + bend * 1.9, 0.0, 0.0);
        pose.set(foot, 0.12 + toes * side, 0.0, 0.0);
    }
    // 윗몸은 살짝 뒤로 기대고, 숨쉬며 천천히 흔들린다
    pose.add(Bone::Hips, -0.08, 0.0, 0.0);
    pose.add(Bone::Chest, -0.06, 0.12 + sway * 0.04, -0.06 + sway * 0.03);
    pose.add(Bone::Head, 0.08, -0.15 + sway * 0.08, 0.1);
    // 손은 무릎 위에
    crate::moves::hands_on_lap(&mut pose, pv);
    pose.set(Bone::HandL, 0.25, 0.0, 0.1);
    pose.set(Bone::HandR, 0.25, 0.0, -0.1);
    pose
}

/// 엎드리기: 배를 바닥에 대고 팔꿈치로 턱을 괸다, 무릎을 굽힌 두 발을 번갈아 까딱인다
fn lie_down(d: &Drive) -> BodyPose {
    use std::f32::consts::FRAC_PI_2;
    let mut pose = BodyPose::default();
    let t = d.time;
    let pv = &d.pivots;
    let breath = (t * 1.6).sin();
    // 엉덩이째 앞으로 눕힌다 (몸통 두께만큼 바닥 위), 몸 가운데가 서 있던 자리에 오게 뒤로
    let hip_y = pv[Bone::Hips.index()].y;
    pose.offset.y += 0.11 - hip_y + breath * 0.003;
    pose.offset.z -= 0.3;
    pose.set(Bone::Hips, FRAC_PI_2, 0.0, 0.0);
    // 가슴을 들어 팔꿈치로 받치고, 고개는 앞을 본다 (가끔 갸웃)
    let tilt = (t * 0.5).sin();
    pose.set(Bone::Chest, -0.42 - breath * 0.015, 0.0, 0.0);
    pose.set(Bone::Head, -0.75, tilt * 0.12, tilt * 0.15);
    // 팔: 위팔은 바닥으로, 아래팔은 접어 손으로 턱을 괸다
    pose.set(Bone::ArmL, -1.05, 0.0, -0.05);
    pose.set(Bone::ArmR, -1.05, 0.0, 0.05);
    pose.set(Bone::ForearmL, -2.0, 0.0, -0.45);
    pose.set(Bone::ForearmR, -2.0, 0.0, 0.45);
    pose.set(Bone::HandL, -0.35, 0.0, -0.2);
    pose.set(Bone::HandR, -0.35, 0.0, 0.2);
    // 다리: 바닥에 뻗은 채 무릎을 굽혀 발을 들고 번갈아 까딱인다
    let kick = (t * 2.6).sin();
    pose.set(Bone::ThighL, -0.04, 0.0, 0.09);
    pose.set(Bone::ThighR, -0.04, 0.0, -0.09);
    pose.set(Bone::ShinL, 1.25 + kick * 0.35, 0.0, 0.0);
    pose.set(Bone::ShinR, 1.25 - kick * 0.35, 0.0, 0.0);
    pose.set(Bone::FootL, 0.55, 0.0, 0.0);
    pose.set(Bone::FootR, 0.55, 0.0, 0.0);
    pose
}

/// 손 흔들기: 팔꿈치를 옆으로 들어 그 자리에 두고, 아래팔과 손목만 좌우로 흔든다
fn wave(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    let v = Vec3::new;
    let w = (d.time * 9.0).sin();
    // 손목이 팔뚝보다 한 박자 늦게 흔들린다
    let late = (d.time * 9.0 - 0.8).sin();
    let (pv, fore) = (&d.pivots, v(-0.16 - w * 0.30, 1.0, 0.26));
    crate::moves::aim_arm(&mut pose, pv, false, v(-0.70, -0.60 + w * 0.02, 0.40), fore);
    let tips = v(-0.05 - w * 0.30 - late * 0.20, 1.0, 0.06);
    crate::moves::turn_hand(&mut pose, pv, false, tips, v(0.1, 0.0, 1.0));
    // 몸도 흔드는 쪽으로 살짝 기울고, 박자에 맞춰 무릎이 통통
    let bob = (d.time * 18.0).sin().abs();
    pose.add(Bone::Chest, 0.0, 0.08, 0.06 + w * 0.03);
    pose.add(Bone::Head, 0.05, 0.1, -0.12 - w * 0.05);
    pose.add(Bone::ArmL, 0.0, 0.0, 0.1);
    pose.add(Bone::ForearmL, -0.25, 0.0, 0.0);
    pose.add(Bone::ThighL, -0.04 * bob, 0.0, 0.0);
    pose.add(Bone::ThighR, -0.04 * bob, 0.0, 0.0);
    pose.add(Bone::ShinL, 0.08 * bob, 0.0, 0.0);
    pose.add(Bone::ShinR, 0.08 * bob, 0.0, 0.0);
    pose.add(Bone::FootL, -0.04 * bob, 0.0, 0.0);
    pose.add(Bone::FootR, -0.04 * bob, 0.0, 0.0);
    pose.offset.y -= 0.006 * bob;
    pose
}

/// 박수: 두 팔을 앞으로 모아 손뼉을 친다
fn clap(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    let open = (d.time * 7.0).sin().abs();
    let v = Vec3::new;
    for left in [true, false] {
        let sign = if left { 1.0 } else { -1.0 };
        // 손바닥이 마주 보게. 칠 때는 손바닥이 닿고, 벌릴 때는 손끝이 먼저 벌어진다
        let apart = 0.062 + 0.26 * open;
        // 오른손이 왼손보다 조금 위에서 비스듬히 친다
        let up = if left { -0.03 } else { 0.03 };
        crate::moves::reach(
            &mut pose,
            &d.pivots,
            left,
            v(sign * apart, -0.34 + up, 0.60),
            v(sign, -0.9, -0.1),
        );
        crate::moves::turn_hand(
            &mut pose,
            &d.pivots,
            left,
            v(sign * 0.30 * open, 0.72, 0.66),
            v(-sign, 0.0, 0.25 * open),
        );
    }
    pose.add(Bone::Head, 0.08 - open * 0.05, 0.0, 0.0);
    // 칠 때마다 무릎이 살짝 굽는다
    let dip = 1.0 - open;
    pose.add(Bone::ThighL, -0.05 * dip, 0.0, 0.0);
    pose.add(Bone::ThighR, -0.05 * dip, 0.0, 0.0);
    pose.add(Bone::ShinL, 0.1 * dip, 0.0, 0.0);
    pose.add(Bone::ShinR, 0.1 * dip, 0.0, 0.0);
    pose.add(Bone::FootL, -0.05 * dip, 0.0, 0.0);
    pose.add(Bone::FootR, -0.05 * dip, 0.0, 0.0);
    pose.offset.y += open * 0.01 - dip * 0.006;
    pose
}

/// 춤: 통통 튀며 엉덩이를 흔들고 두 팔을 번갈아 위로
fn dance(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    let t = d.time;
    let beat = (t * 6.0).sin();
    let hop = beat.abs();
    pose.offset.y = hop * 0.09 - 0.03;
    pose.add(
        Bone::Hips,
        0.0,
        (t * 3.0).sin() * 0.35,
        (t * 3.0).cos() * 0.08,
    );
    pose.add(
        Bone::Chest,
        0.05,
        -(t * 3.0).sin() * 0.2,
        -(t * 3.0).cos() * 0.1,
    );
    pose.add(
        Bone::Head,
        0.0,
        (t * 3.0).sin() * 0.15,
        (t * 6.0).sin() * 0.12,
    );
    let l = (t * 3.0).sin();
    let v = Vec3::new;
    for left in [true, false] {
        // 한 팔을 위로 굽혀 들 때 다른 팔은 허리 앞에서 젓는다
        let sign = if left { 1.0 } else { -1.0 };
        let up = 0.5 + 0.5 * l * sign;
        let upper = v(sign * 0.75, -0.75, 0.05).lerp(v(sign * 0.80, 0.22, 0.30), up);
        let fore = v(sign * 0.30, 0.30, 0.90).lerp(v(sign * 0.05, 1.0, 0.25), up);
        crate::moves::aim_arm(&mut pose, &d.pivots, left, upper, fore);
        crate::moves::turn_hand(
            &mut pose,
            &d.pivots,
            left,
            fore + v(-sign * 0.25, 0.0, 0.0),
            v(-sign * 0.6, -0.5 * (1.0 - up), 0.8 * up),
        );
    }
    let knee = 0.25 + hop * 0.35;
    pose.set(Bone::ThighL, -knee * 0.6, 0.0, 0.1);
    pose.set(Bone::ThighR, -knee * 0.6, 0.0, -0.1);
    pose.set(Bone::ShinL, knee, 0.0, 0.0);
    pose.set(Bone::ShinR, knee, 0.0, 0.0);
    pose.set(Bone::FootL, -knee * 0.4, 0.0, -0.1);
    pose.set(Bone::FootR, -knee * 0.4, 0.0, 0.1);
    pose
}

/// 낚시: 두 손으로 낚싯대를 앞에 쥐고 찌를 바라본다
fn fish(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    let sway = (d.time * 1.3).sin();
    pose.set(Bone::ArmL, -1.0 + sway * 0.04, 0.0, -0.18);
    pose.set(Bone::ArmR, -1.0 + sway * 0.04, 0.0, 0.18);
    pose.set(Bone::ForearmL, -0.35, 0.0, -0.3);
    pose.set(Bone::ForearmR, -0.35, 0.0, 0.3);
    pose.add(Bone::Chest, 0.08, 0.0, 0.0);
    pose.add(Bone::Head, 0.12, 0.0, 0.0);
    pose.set(Bone::ThighL, -0.1, 0.0, 0.12);
    pose.set(Bone::ThighR, 0.05, 0.0, -0.12);
    pose.set(Bone::ShinL, 0.15, 0.0, 0.0);
    pose.set(Bone::ShinR, 0.05, 0.0, 0.0);
    pose
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 조각 이름의 "bend_<뼈>"에서 뼈를 읽는다 (아래팔이 위팔로 잘못 읽히지 않게)
    #[test]
    fn bone_prefix_reads_longest_names() {
        assert_eq!(Bone::from_prefix("forearm_l_3"), Some(Bone::ForearmL));
        assert_eq!(Bone::from_prefix("arm_r_12"), Some(Bone::ArmR));
        assert_eq!(Bone::from_prefix("thigh_l"), Some(Bone::ThighL));
        assert_eq!(Bone::from_prefix("tail"), None);
    }

    /// 빨라지면 앞으로, 돌면 안쪽으로 기울고, 착지하면 무릎을 굽혔다가 금방 펴진다
    #[test]
    fn body_reacts_to_speed_turns_and_landing() {
        let dt = 1.0 / 60.0;
        let mut b = BodyDynamics::default();
        b.step(0.0, 0.0, 0.0, true, 0.0, 0.0, dt);
        for i in 0..10 {
            b.step(i as f32 * 0.5, 0.0, 0.0, true, 0.0, 0.0, dt);
        }
        assert!(b.lean_forward > 0.03, "출발: {}", b.lean_forward);
        let mut b = BodyDynamics::default();
        for i in 0..30 {
            b.step(8.0, i as f32 * 0.05, 0.0, true, 0.0, 0.0, dt);
        }
        assert!(
            b.lean_side < -0.1,
            "왼쪽으로 돌면 그쪽으로: {}",
            b.lean_side
        );
        let mut b = BodyDynamics::default();
        b.step(0.0, 0.0, -9.0, false, 0.0, 0.0, dt);
        b.step(0.0, 0.0, 0.0, true, 0.0, 0.0, dt);
        assert!(b.land > 0.5, "착지 충격: {}", b.land);
        for _ in 0..60 {
            b.step(0.0, 0.0, 0.0, true, 0.0, 0.0, dt);
        }
        assert!(b.land < 0.01, "금방 일어선다: {}", b.land);
        // 착지한 자세는 엉덩이가 내려가 있다
        let mut d = drive(Pose::Stand, 0.0);
        d.dynamics.land = 1.0;
        assert!(animate(&d).offset.y < -0.05);
    }

    fn drive(pose: Pose, speed: f32) -> Drive {
        Drive {
            blend: Blend::settled(pose, speed, true),
            phase: 0.7,
            time: 1.3,
            vertical: 0.0,
            hip_height: Bone::Hips.pivot().y,
            size: 1.0,
            pivots: default_pivots(),
            dynamics: BodyDynamics::default(),
        }
    }

    #[test]
    fn parents_come_first() {
        for (i, b) in BONES.iter().enumerate() {
            assert_eq!(b.index(), i);
            if let Some(p) = b.parent() {
                assert!(p.index() < i);
            }
        }
    }

    #[test]
    fn rest_pose_keeps_parts_in_place() {
        let m = BodyPose::default().part_matrices(Mat4::IDENTITY);
        for bone in BONES {
            let p = m[bone.index()].transform_point(Vec3::new(0.3, 1.2, 0.1));
            assert!((p - Vec3::new(0.3, 1.2, 0.1)).length() < 1e-5, "{bone:?}");
        }
    }

    /// 디딘 발은 몸이 나아가는 동안 땅에 붙어 있다 (미끄러지지 않고 땅에 묻히지 않는다)
    #[test]
    fn planted_foot_stays_put() {
        for speed in [1.5, 5.0, 9.0] {
            let mut d = drive(Pose::Stand, speed);
            d.phase = 0.0;
            let dt = 1.0 / 240.0;
            let ankle = Bone::FootL.pivot();
            let g = Gait::at(speed);
            let mut planted: Option<Vec3> = None;
            let mut worst_slide: f32 = 0.0;
            let mut lowest = f32::MAX;
            for i in 0..2000 {
                let t = i as f32 * dt;
                let u = (d.phase / std::f32::consts::TAU).rem_euclid(1.0);
                let m = animate(&d).part_matrices(Mat4::from_translation(Vec3::Z * speed * t));
                let p = m[Bone::FootL.index()].transform_point(ankle);
                lowest = lowest.min(p.y);
                // 디딘 동안 (뒤꿈치 딛기·발끝 차기를 뺀 가운데)
                let k = u / g.duty();
                if (0.3..0.5).contains(&k) {
                    let at = *planted.get_or_insert(p);
                    worst_slide = worst_slide.max((p.z - at.z).abs());
                } else {
                    planted = None;
                }
                d.phase += stride_rate(speed, speed, 0.0) * dt;
            }
            assert!(
                worst_slide < 0.02,
                "속력 {speed}: 발이 {worst_slide}m 미끄러진다"
            );
            assert!(
                lowest > ankle.y - 0.02,
                "속력 {speed}: 발목이 땅에 묻힌다 ({lowest})"
            );
        }
    }

    #[test]
    fn walking_moves_legs_and_standing_is_calm() {
        let stand = animate(&drive(Pose::Stand, 0.0));
        let mut d = drive(Pose::Stand, 5.0);
        // 왼발을 앞에 디딘 순간
        d.phase = 0.0;
        let walk = animate(&d);
        // 서 있으면 무게를 실은 다리를 바꿔 짚는 정도만 (걸음보다 훨씬 작게)
        assert!(stand.rot[Bone::ThighL.index()].x.abs() < 0.18);
        assert!(walk.rot[Bone::ThighL.index()].x.abs() > 0.3);
        // 다리와 팔은 서로 반대로
        let leg = walk.rot[Bone::ThighL.index()].x;
        let arm = walk.rot[Bone::ArmL.index()].x;
        assert!(leg * arm < 0.0);
    }

    #[test]
    fn sitting_puts_hips_on_the_seat() {
        let pose = animate(&drive(Pose::Sit, 0.0));
        let m = pose.part_matrices(Mat4::IDENTITY);
        let hips = m[Bone::Hips.index()].transform_point(Bone::Hips.pivot());
        assert!((hips.y - (SEAT_HEIGHT + 0.06)).abs() < 0.02);
        // 발은 땅 근처에 (정강이 끝)
        let foot = m[Bone::ShinL.index()].transform_point(Vec3::new(0.12, 0.05, 0.04));
        assert!(foot.y > -0.05 && foot.y < 0.25, "발 높이 {}", foot.y);
    }

    /// 동작은 천천히 출발해 (첫 프레임에 거의 안 움직인다) 금방 다 바뀌고, 넘치지 않는다
    #[test]
    fn blend_moves_smoothly_toward_target() {
        let mut b = Blend::default();
        b.step(Pose::Wave, 0.0, true, 1.0 / 60.0);
        assert!(b.wave > 0.0 && b.wave < 0.05, "{}", b.wave);
        for _ in 0..8 {
            b.step(Pose::Wave, 0.0, true, 1.0 / 60.0);
        }
        assert!(b.wave > 0.2, "{}", b.wave);
        for _ in 0..60 {
            b.step(Pose::Wave, 0.0, true, 1.0 / 60.0);
            assert!(b.wave <= 1.0);
        }
        assert!(b.wave > 0.99);
    }

    /// 달리다 서면 팔이 앞으로 넘쳤다가 제자리로 돌아온다 (늦게 따라오기)
    #[test]
    fn arms_follow_through_when_stopping() {
        let mut d = drive(Pose::Stand, 0.0);
        let rest = animate(&d).rot[Bone::ForearmL.index()];
        // 크게 굽힌 팔뚝에서 갑자기 서 있는 자세로
        let mut bent = animate(&d);
        bent.rot[Bone::ForearmL.index()].x = -1.4;
        d.dynamics.follow_step(&bent, 1.0 / 60.0);
        let mut seen_past = false;
        for _ in 0..120 {
            let target = animate(&Drive {
                dynamics: BodyDynamics {
                    follow: None,
                    ..d.dynamics
                },
                ..d
            });
            d.dynamics.follow_step(&target, 1.0 / 60.0);
            let now = animate(&d).rot[Bone::ForearmL.index()];
            seen_past |= now.x > rest.x + 0.02;
        }
        assert!(seen_past, "넘쳤다가 돌아와야 한다");
        let now = animate(&d).rot[Bone::ForearmL.index()];
        assert!(
            (now - rest).length() < 0.01,
            "결국 제자리: {now:?} {rest:?}"
        );
    }

    #[test]
    fn bone_names() {
        assert_eq!(
            Bone::from_name("forearm_l__hand_tint_skin"),
            Some(Bone::ForearmL)
        );
        assert_eq!(Bone::from_name("head__eye_noline"), Some(Bone::Head));
        assert_eq!(Bone::from_name("lamp_light"), None);
    }
}
