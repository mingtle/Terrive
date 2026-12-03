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
use terrive_shared::components::Pose;
use terrive_shared::map::SEAT_HEIGHT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bone {
    Hips,
    Chest,
    Head,
    ArmL,
    ForearmL,
    ArmR,
    ForearmR,
    ThighL,
    ShinL,
    ThighR,
    ShinR,
}

pub const BONE_COUNT: usize = 11;

pub const BONES: [Bone; BONE_COUNT] = [
    Bone::Hips,
    Bone::Chest,
    Bone::Head,
    Bone::ArmL,
    Bone::ForearmL,
    Bone::ArmR,
    Bone::ForearmR,
    Bone::ThighL,
    Bone::ShinL,
    Bone::ThighR,
    Bone::ShinR,
];

impl Bone {
    pub fn index(self) -> usize {
        self as usize
    }

    /// 부모 뼈 (부모가 먼저 오도록 BONES가 정렬되어 있다)
    pub fn parent(self) -> Option<Bone> {
        Some(match self {
            Bone::Hips => return None,
            Bone::Chest | Bone::ThighL | Bone::ThighR => Bone::Hips,
            Bone::Head | Bone::ArmL | Bone::ArmR => Bone::Chest,
            Bone::ForearmL => Bone::ArmL,
            Bone::ForearmR => Bone::ArmR,
            Bone::ShinL => Bone::ThighL,
            Bone::ShinR => Bone::ThighR,
        })
    }

    /// 관절 위치 (모델 좌표, 서 있는 기본 자세). props.py의 character와 맞춘다.
    pub fn pivot(self) -> Vec3 {
        match self {
            Bone::Hips => Vec3::new(0.0, 0.5, 0.0),
            Bone::Chest => Vec3::new(0.0, 0.6, 0.0),
            Bone::Head => Vec3::new(0.0, 1.0, 0.0),
            Bone::ArmL => Vec3::new(0.27, 0.95, 0.0),
            Bone::ForearmL => Vec3::new(0.285, 0.77, 0.0),
            Bone::ArmR => Vec3::new(-0.27, 0.95, 0.0),
            Bone::ForearmR => Vec3::new(-0.285, 0.77, 0.0),
            Bone::ThighL => Vec3::new(0.12, 0.45, 0.0),
            Bone::ShinL => Vec3::new(0.12, 0.27, 0.0),
            Bone::ThighR => Vec3::new(-0.12, 0.45, 0.0),
            Bone::ShinR => Vec3::new(-0.12, 0.27, 0.0),
        }
    }

    /// 모델 물체 이름의 앞부분 ("arm_l__sleeve" → ArmL)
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
            *a = a.lerp(*b, t);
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
}

/// 비중이 바뀌는 빠르기 (1/초)
const BLEND_RATE: f32 = 10.0;

impl Blend {
    /// 목표 쪽으로 dt만큼 옮긴다
    pub fn step(&mut self, pose: Pose, ground_speed: f32, on_ground: bool, dt: f32) {
        let k = 1.0 - (-BLEND_RATE * dt).exp();
        let go = |v: &mut f32, target: f32| *v += (target - *v) * k;
        let is = |p: Pose| if pose == p { 1.0 } else { 0.0 };
        go(&mut self.speed, ground_speed);
        go(&mut self.air, if on_ground { 0.0 } else { 1.0 });
        go(&mut self.sit, is(Pose::Sit));
        go(&mut self.wave, is(Pose::Wave));
        go(&mut self.clap, is(Pose::Clap));
        go(&mut self.dance, is(Pose::Dance));
        go(&mut self.fish, is(Pose::Fish));
    }

    /// 처음 나타날 때는 섞지 않고 바로 그 자세로
    pub fn settled(pose: Pose, ground_speed: f32, on_ground: bool) -> Blend {
        let mut b = Blend::default();
        b.step(pose, ground_speed, on_ground, 10.0);
        b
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
}

/// 지금 자세
pub fn animate(d: &Drive) -> BodyPose {
    let b = &d.blend;
    let mut pose = locomotion(d);
    if b.air > 0.001 {
        pose = pose.lerp(&airborne(d), b.air);
    }
    let actions = [
        (b.sit, sit as fn(&Drive) -> BodyPose),
        (b.wave, wave),
        (b.clap, clap),
        (b.dance, dance),
        (b.fish, fish),
    ];
    for (w, clip) in actions {
        if w > 0.001 {
            pose = pose.lerp(&clip(d), w.min(1.0));
        }
    }
    pose
}

/// 숨쉬기: 가슴이 살짝 오르내리고 고개가 아주 조금 움직인다
fn breathe(pose: &mut BodyPose, t: f32) {
    let b = (t * 1.9).sin();
    pose.add(Bone::Chest, b * 0.025, 0.0, 0.0);
    pose.add(
        Bone::Head,
        -b * 0.02,
        (t * 0.47).sin() * 0.06,
        (t * 0.31).sin() * 0.03,
    );
    pose.add(Bone::ArmL, 0.0, 0.0, 0.07 + b * 0.02);
    pose.add(Bone::ArmR, 0.0, 0.0, -0.07 - b * 0.02);
    pose.offset.y += b * 0.004;
}

/// 서 있기 → 걷기 → 뛰기 (속력에 따라 이어진다)
fn locomotion(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    let speed = d.blend.speed;
    let walk = (speed / 2.0).clamp(0.0, 1.0);
    if walk <= 0.001 {
        return pose;
    }
    let run = ((speed - 5.5) / 3.0).clamp(0.0, 1.0);
    let p = d.phase;
    let (s, c) = (p.sin(), p.cos());
    // 다리: 앞뒤로 엇갈리고, 뒤로 간 다리는 무릎을 굽혀 발을 든다
    let stride = 0.55 + 0.35 * run;
    let knee = 0.7 + 0.6 * run;
    pose.add(Bone::ThighL, -s * stride * walk, 0.0, 0.0);
    pose.add(Bone::ThighR, s * stride * walk, 0.0, 0.0);
    pose.add(
        Bone::ShinL,
        (-c).max(0.0) * knee * walk + 0.1 * walk,
        0.0,
        0.0,
    );
    pose.add(Bone::ShinR, c.max(0.0) * knee * walk + 0.1 * walk, 0.0, 0.0);
    // 팔: 다리와 반대로, 뛰면 팔꿈치를 굽혀 힘차게
    let swing = 0.5 + 0.4 * run;
    pose.add(Bone::ArmL, s * swing * walk, 0.0, 0.05 * walk);
    pose.add(Bone::ArmR, -s * swing * walk, 0.0, -0.05 * walk);
    let elbow = -(0.25 + 1.0 * run) * walk;
    pose.add(Bone::ForearmL, elbow + s.min(0.0) * 0.2 * walk, 0.0, 0.0);
    pose.add(Bone::ForearmR, elbow - s.max(0.0) * 0.2 * walk, 0.0, 0.0);
    // 몸: 걸음마다 통통 튀고, 엉덩이와 가슴이 반대로 비틀린다, 뛰면 앞으로 숙인다
    let bounce = (2.0 * p).cos();
    pose.offset.y += (-bounce * 0.025 - 0.01) * walk * (1.0 + run);
    pose.add(Bone::Hips, 0.0, s * 0.12 * walk, 0.0);
    pose.add(
        Bone::Chest,
        (0.06 + 0.18 * run) * walk,
        -s * 0.18 * walk,
        0.0,
    );
    pose.add(
        Bone::Head,
        -0.05 * run * walk + bounce * 0.03 * walk,
        s * 0.06 * walk,
        0.0,
    );
    pose
}

/// 점프: 올라갈 때는 다리를 모으고 팔을 들고, 내려올 때는 착지 준비
fn airborne(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    let rising = (d.vertical / 6.0).clamp(-1.0, 1.0);
    let up = rising.max(0.0);
    let down = (-rising).max(0.0);
    pose.set(Bone::ThighL, -0.9 + down * 0.4, 0.0, 0.05);
    pose.set(Bone::ShinL, 1.2 - down * 0.5, 0.0, 0.0);
    pose.set(Bone::ThighR, 0.25 - down * 0.2, 0.0, -0.05);
    pose.set(Bone::ShinR, 0.7 - down * 0.3, 0.0, 0.0);
    pose.set(Bone::ArmL, -0.4 - up * 0.6, 0.0, 0.9 + down * 0.4);
    pose.set(Bone::ArmR, 0.3, 0.0, -0.9 - down * 0.4);
    pose.set(Bone::ForearmL, -0.4, 0.0, 0.0);
    pose.set(Bone::ForearmR, -0.3, 0.0, 0.0);
    pose.set(Bone::Chest, 0.1 - up * 0.1, 0.0, 0.0);
    pose.set(Bone::Head, -0.1 * up, 0.0, 0.0);
    pose
}

/// 앉기: 엉덩이를 의자 높이에, 허벅지는 앞으로, 정강이는 아래로, 손은 무릎 위
fn sit(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    pose.offset = Vec3::new(0.0, SEAT_HEIGHT + 0.06 - d.hip_height, -0.1);
    pose.set(Bone::ThighL, -1.5, 0.0, 0.04);
    pose.set(Bone::ThighR, -1.5, 0.0, -0.04);
    pose.set(Bone::ShinL, 1.45, 0.0, 0.0);
    pose.set(Bone::ShinR, 1.45, 0.0, 0.0);
    pose.add(Bone::ArmL, -0.75, 0.0, 0.02);
    pose.add(Bone::ArmR, -0.75, 0.0, -0.02);
    pose.set(Bone::ForearmL, -0.45, 0.0, 0.0);
    pose.set(Bone::ForearmR, -0.45, 0.0, 0.0);
    pose.add(Bone::Chest, -0.05, 0.0, 0.0);
    pose
}

/// 손 흔들기: 오른팔을 머리 위로 들고 팔뚝을 좌우로, 고개를 갸웃
fn wave(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    let w = (d.time * 9.0).sin();
    pose.set(Bone::ArmR, -0.55, 0.0, -2.75);
    pose.set(Bone::ForearmR, 0.0, 0.0, -0.2 + w * 0.5);
    pose.add(Bone::Chest, 0.0, 0.08, 0.06);
    pose.add(Bone::Head, 0.05, 0.1, -0.12);
    pose.add(Bone::ArmL, 0.0, 0.0, 0.08);
    pose
}

/// 박수: 두 팔을 앞으로 모아 손뼉을 친다
fn clap(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    let open = (d.time * 7.0).sin().abs();
    pose.set(Bone::ArmL, -1.1, 0.0, -0.05 + open * 0.35);
    pose.set(Bone::ArmR, -1.1, 0.0, 0.05 - open * 0.35);
    pose.set(Bone::ForearmL, -0.5, 0.0, -0.35);
    pose.set(Bone::ForearmR, -0.5, 0.0, 0.35);
    pose.add(Bone::Head, 0.08 - open * 0.05, 0.0, 0.0);
    pose.offset.y += open * 0.01;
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
    pose.set(Bone::ArmL, -0.2, 0.0, 1.6 + l * 0.9);
    pose.set(Bone::ArmR, -0.2, 0.0, -1.6 + l * 0.9);
    pose.set(Bone::ForearmL, -0.6 - l.max(0.0) * 0.5, 0.0, 0.0);
    pose.set(Bone::ForearmR, -0.6 - (-l).max(0.0) * 0.5, 0.0, 0.0);
    let knee = 0.25 + hop * 0.35;
    pose.set(Bone::ThighL, -knee * 0.6, 0.0, 0.1);
    pose.set(Bone::ThighR, -knee * 0.6, 0.0, -0.1);
    pose.set(Bone::ShinL, knee, 0.0, 0.0);
    pose.set(Bone::ShinR, knee, 0.0, 0.0);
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

    fn drive(pose: Pose, speed: f32) -> Drive {
        Drive {
            blend: Blend::settled(pose, speed, true),
            phase: 0.7,
            time: 1.3,
            vertical: 0.0,
            hip_height: Bone::Hips.pivot().y,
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

    #[test]
    fn walking_moves_legs_and_standing_is_calm() {
        let stand = animate(&drive(Pose::Stand, 0.0));
        let walk = animate(&drive(Pose::Stand, 5.0));
        assert!(stand.rot[Bone::ThighL.index()].x.abs() < 0.01);
        assert!(walk.rot[Bone::ThighL.index()].x.abs() > 0.2);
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

    #[test]
    fn blend_moves_smoothly_toward_target() {
        let mut b = Blend::default();
        b.step(Pose::Wave, 0.0, true, 1.0 / 60.0);
        assert!(b.wave > 0.05 && b.wave < 0.5);
        for _ in 0..120 {
            b.step(Pose::Wave, 0.0, true, 1.0 / 60.0);
        }
        assert!(b.wave > 0.99);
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
