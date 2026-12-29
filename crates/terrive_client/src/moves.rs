//! 자세와 몸짓: 웅크리기, 엎드려 기기, 장애물 넘기, 몸 기울이기, 시선, 감정 표현.
//!
//! 손과 발은 놓을 자리를 먼저 정하고 관절 각도를 거기에 맞춘다 (`plant`, `reach`). 엉덩이가 어떻게
//! 기울고 비틀려도 디딘 발은 그 자리에 있어, 자세를 섞어도 발이 미끄러지거나 땅에 묻히지 않는다.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use terrive_math::{Mat4, Vec3};
use terrive_shared::components::Emote;

use crate::skeleton::{BONE_COUNT, BodyPose, Bone, Drive, breathe, smooth};

type Pivots = [Vec3; BONE_COUNT];

/// 뼈 각도 → 회전 (Y·X·Z 순서)
pub fn rot(r: Vec3) -> Mat4 {
    Mat4::from_rotation_y(r.y) * Mat4::from_rotation_x(r.x) * Mat4::from_rotation_z(r.z)
}

/// 회전 → 뼈 각도. 같은 회전을 나타내는 두 답 가운데 덜 비튼 쪽 (섞을 때 팔이 휘돌지 않게)
pub fn angles(m: &Mat4) -> Vec3 {
    let at = |r: usize, c: usize| m.cols[c][r];
    let x = (-at(1, 2)).clamp(-1.0, 1.0).asin();
    let y = at(0, 2).atan2(at(2, 2));
    let z = at(1, 0).atan2(at(1, 1));
    let wrap = |a: f32| (a + PI).rem_euclid(TAU) - PI;
    // 앞으로 크게 든 팔은 x가 -π/2를 넘는다: 뒤집힌 답이 자연스럽다
    let other = Vec3::new(wrap(PI - x), wrap(y + PI), wrap(z + PI));
    if other.y.abs() + other.z.abs() < y.abs() + z.abs() {
        other
    } else {
        Vec3::new(x, y, z)
    }
}

/// 같은 회전을 나타내는 각도 가운데 `near`에 가장 가까운 것 (용수철이 멀리 돌아가지 않게)
pub fn nearest(r: Vec3, near: Vec3) -> Vec3 {
    let close = |r: Vec3| {
        let one = |a: f32, b: f32| b + (a - b + PI).rem_euclid(TAU) - PI;
        Vec3::new(one(r.x, near.x), one(r.y, near.y), one(r.z, near.z))
    };
    let (a, b) = (close(r), close(Vec3::new(PI - r.x, r.y + PI, r.z + PI)));
    if (b - near).length() < (a - near).length() - 1e-3 {
        b
    } else {
        a
    }
}

/// 회전 a에서 b로 t만큼 (가장 짧은 길로)
pub fn blend(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    let d = b - a;
    if t <= 0.0 || d.length() < 1e-5 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    // 앞뒤로만 다른 회전은 각도를 섞어도 같다
    if a.y == 0.0 && a.z == 0.0 && b.y == 0.0 && b.z == 0.0 {
        return a + d * t;
    }
    let quat = |r: Vec3| {
        let (sx, cx) = (r.x * 0.5).sin_cos();
        let (sy, cy) = (r.y * 0.5).sin_cos();
        let (sz, cz) = (r.z * 0.5).sin_cos();
        [
            cy * cx * cz + sy * sx * sz,
            cy * sx * cz + sy * cx * sz,
            sy * cx * cz - cy * sx * sz,
            cy * cx * sz - sy * sx * cz,
        ]
    };
    let (p, mut q) = (quat(a), quat(b));
    let mut dot: f32 = (0..4).map(|i| p[i] * q[i]).sum();
    if dot < 0.0 {
        q = q.map(|v| -v);
        dot = -dot;
    }
    let (u, v) = if dot > 0.9995 {
        (1.0 - t, t)
    } else {
        let w = dot.min(1.0).acos();
        (((1.0 - t) * w).sin() / w.sin(), (t * w).sin() / w.sin())
    };
    let m: [f32; 4] = std::array::from_fn(|i| p[i] * u + q[i] * v);
    let n = m.iter().map(|v| v * v).sum::<f32>().sqrt();
    let [w, x, y, z] = m.map(|v| v / n);
    let mut out = Mat4::IDENTITY;
    out.cols[0] = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + w * z),
        2.0 * (x * z - w * y),
        0.0,
    ];
    out.cols[1] = [
        2.0 * (x * y - w * z),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + w * x),
        0.0,
    ];
    out.cols[2] = [
        2.0 * (x * z + w * y),
        2.0 * (y * z - w * x),
        1.0 - 2.0 * (x * x + y * y),
        0.0,
    ];
    nearest(angles(&out), a + d * t)
}

/// 회전 행렬의 역 (뒤집기)
pub fn turned_back(m: &Mat4) -> Mat4 {
    let mut out = Mat4::IDENTITY;
    for c in 0..3 {
        for r in 0..3 {
            out.cols[c][r] = m.cols[r][c];
        }
    }
    out
}

/// 발 하나를 놓을 자리
#[derive(Debug, Clone, Copy)]
pub struct Foot {
    /// 발목 자리 (모델 좌표)
    pub at: Vec3,
    /// 발끝과 무릎이 향하는 쪽 (0이면 앞)
    pub yaw: f32,
    /// 발끝을 아래로 (+)
    pub pitch: f32,
}

impl Foot {
    fn lerp(&self, o: &Foot, t: f32) -> Foot {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Foot {
            at: self.at.lerp(o.at, t),
            yaw: m(self.yaw, o.yaw),
            pitch: m(self.pitch, o.pitch),
        }
    }
}

fn leg_bones(left: bool) -> (Bone, Bone, Bone) {
    if left {
        (Bone::ThighL, Bone::ShinL, Bone::FootL)
    } else {
        (Bone::ThighR, Bone::ShinR, Bone::FootR)
    }
}

/// 다리 길이 (허벅지 + 정강이)
pub fn leg_length(pv: &Pivots) -> f32 {
    let p = |b: Bone| pv[b.index()];
    (p(Bone::ThighL) - p(Bone::ShinL)).length() + (p(Bone::ShinL) - p(Bone::FootL)).length()
}

/// 지금 엉덩이 자세에서 발목이 `f.at`에 오도록 다리 각도를 정한다
pub fn plant(pose: &mut BodyPose, pv: &Pivots, left: bool, f: &Foot) {
    let (thigh, shin, foot) = leg_bones(left);
    let p = |b: Bone| pv[b.index()];
    let hips = rot(pose.rot[Bone::Hips.index()]);
    let joint = p(Bone::Hips) + pose.offset + hips.transform_point(p(thigh) - p(Bone::Hips));
    let mut v = Mat4::from_rotation_y(-f.yaw).transform_point(f.at - joint);
    let (a, b) = ((p(thigh) - p(shin)).length(), (p(shin) - p(foot)).length());
    let long = v.length().max(1e-4);
    let dist = long.clamp((a - b).abs() + 0.02, (a + b) * 0.9995);
    v = v * (dist / long);
    let bend = PI
        - ((a * a + b * b - dist * dist) / (2.0 * a * b))
            .clamp(-1.0, 1.0)
            .acos();
    // 굽힌 다리 전체가 향하는 쪽 (0, -down, -back)
    let (down, back) = ((a + b * bend.cos()).max(0.02), b * bend.sin());
    let side = (v.x / down).clamp(-0.95, 0.95).asin();
    let swing = v.z.atan2(v.y) - (-back).atan2(-down * side.cos());
    let world =
        Mat4::from_rotation_y(f.yaw) * Mat4::from_rotation_x(swing) * Mat4::from_rotation_z(side);
    pose.rot[thigh.index()] = angles(&(turned_back(&hips) * world));
    pose.rot[shin.index()] = Vec3::new(bend, 0.0, 0.0);
    let ankle = world * Mat4::from_rotation_x(bend);
    let sole = Mat4::from_rotation_y(f.yaw) * Mat4::from_rotation_x(f.pitch);
    pose.rot[foot.index()] = angles(&(turned_back(&ankle) * sole));
}

/// 지금 자세의 발 자리
pub fn foot_now(pose: &BodyPose, pv: &Pivots, left: bool) -> Foot {
    let (thigh, shin, foot) = leg_bones(left);
    let p = |b: Bone| pv[b.index()];
    let r = |b: Bone| rot(pose.rot[b.index()]);
    let m = Mat4::from_translation(p(Bone::Hips) + pose.offset)
        * r(Bone::Hips)
        * Mat4::from_translation(p(thigh) - p(Bone::Hips))
        * r(thigh)
        * Mat4::from_translation(p(shin) - p(thigh))
        * r(shin)
        * Mat4::from_translation(p(foot) - p(shin))
        * r(foot);
    let sole = angles(&m);
    Foot {
        at: m.transform_point(Vec3::ZERO),
        yaw: sole.y,
        pitch: sole.x,
    }
}

/// 서 있는 발 자리 (엉덩이 너비)
fn rest_foot(pv: &Pivots, left: bool, spread: f32, ahead: f32) -> Foot {
    let sign = if left { 1.0 } else { -1.0 };
    let at = pv[leg_bones(left).2.index()];
    Foot {
        at: at + Vec3::new(sign * spread, 0.0, ahead),
        yaw: sign * 0.12,
        pitch: 0.0,
    }
}

fn stand_on(pose: &mut BodyPose, pv: &Pivots, spread: f32) {
    for left in [true, false] {
        plant(pose, pv, left, &rest_foot(pv, left, spread, 0.0));
    }
}

/// 손목을 `to`에 놓는다. 자리는 두 어깨 한가운데에서 팔 길이를 1로 잰 것 (+x 왼쪽, +y 위, +z 앞)이고
/// 가슴과 함께 움직인다. `elbow`는 팔꿈치가 나오는 쪽
pub fn reach(pose: &mut BodyPose, pv: &Pivots, left: bool, to: Vec3, elbow: Vec3) {
    let p = |b: Bone| pv[b.index()];
    let arm = (p(Bone::ArmL) - p(Bone::ForearmL)).length()
        + (p(Bone::ForearmL) - p(Bone::HandL)).length();
    let mid = Vec3::new(0.0, p(Bone::ArmL).y, p(Bone::ArmL).z);
    put_hand(pose, pv, left, mid + to * arm, elbow);
}

/// 두 손을 앉은 허벅지 위에 얹는다 (허벅지는 앞으로 눕고, 가슴은 거의 서 있을 때)
pub fn hands_on_lap(pose: &mut BodyPose, pv: &Pivots) {
    let p = |b: Bone| pv[b.index()];
    let long = (p(Bone::ThighL) - p(Bone::ShinL)).length();
    for left in [true, false] {
        let sign = if left { 1.0 } else { -1.0 };
        let at = p(Bone::ThighL);
        // 손목은 허벅지 두께만큼 위에
        let to = Vec3::new(sign * at.x * 1.15, at.y + long * 0.42, long * 0.5);
        put_hand(pose, pv, left, to, Vec3::new(sign * 0.5, -0.5, -0.8));
    }
}

/// 손목을 기본 자세의 모델 좌표 `to`에 놓는다 (가슴과 함께 움직인다)
fn put_hand(pose: &mut BodyPose, pv: &Pivots, left: bool, to: Vec3, elbow: Vec3) {
    let (arm, fore, hand) = arm_bones(left);
    let p = |b: Bone| pv[b.index()];
    let (a, b) = ((p(arm) - p(fore)).length(), (p(fore) - p(hand)).length());
    let v = to - p(arm);
    let long = v.length().max(1e-4);
    let dist = long.clamp((a - b).abs() + 0.02, (a + b) * 0.998);
    let bend = PI
        - ((a * a + b * b - dist * dist) / (2.0 * a * b))
            .clamp(-1.0, 1.0)
            .acos();
    // 굽힌 팔의 손목 자리와 팔꿈치 (어깨가 원점, 기본 자세에서)
    let wrist = Vec3::new(0.0, -a - b * bend.cos(), b * bend.sin());
    let frame = |along: Vec3, out: Vec3| {
        let e1 = along.normalize();
        let e2 = (out - e1 * out.dot(e1)).normalize();
        let e3 = e1.cross(e2);
        let mut m = Mat4::IDENTITY;
        for (c, e) in [e1, e2, e3].into_iter().enumerate() {
            m.cols[c] = [e.x, e.y, e.z, 0.0];
        }
        m
    };
    // 팔꿈치는 어깨-손목 선보다 뒤로 (-z) 나온다
    let from = frame(wrist, Vec3::new(0.0, 0.0, -1.0));
    let goal = frame(v * (1.0 / long), elbow);
    pose.rot[arm.index()] = angles(&(goal * turned_back(&from)));
    pose.rot[fore.index()] = Vec3::new(-bend, 0.0, 0.0);
}

/// 팔을 뼈의 방향으로 놓는다: 위팔은 `upper`, 아래팔은 `fore` 쪽 (가슴 기준). 팔꿈치가 옆으로 꺾이지 않는다
pub fn aim_arm(pose: &mut BodyPose, pv: &Pivots, left: bool, upper: Vec3, fore: Vec3) {
    let (arm, elbow, hand) = arm_bones(left);
    let p = |b: Bone| pv[b.index()];
    let (a, b) = ((p(arm) - p(elbow)).length(), (p(elbow) - p(hand)).length());
    let to = p(arm) + upper.normalize() * a + fore.normalize() * b;
    put_hand(pose, pv, left, to, upper);
}

fn arm_bones(left: bool) -> (Bone, Bone, Bone) {
    if left {
        (Bone::ArmL, Bone::ForearmL, Bone::HandL)
    } else {
        (Bone::ArmR, Bone::ForearmR, Bone::HandR)
    }
}

/// 손을 돌린다: 손끝은 `fingers`, 손바닥은 `palm` 쪽을 본다 (가슴 기준). 팔을 놓은 다음에 부른다
pub fn turn_hand(pose: &mut BodyPose, pv: &Pivots, left: bool, fingers: Vec3, palm: Vec3) {
    let (arm, elbow, hand) = arm_bones(left);
    let sign = if left { 1.0 } else { -1.0 };
    let frame = |along: Vec3, face: Vec3| {
        let e1 = along.normalize();
        let e2 = (face - e1 * face.dot(e1)).normalize();
        let e3 = e1.cross(e2);
        let mut m = Mat4::IDENTITY;
        for (c, e) in [e1, e2, e3].into_iter().enumerate() {
            m.cols[c] = [e.x, e.y, e.z, 0.0];
        }
        m
    };
    // 늘어뜨린 손: 손끝은 아래팔을 따라 아래로, 손바닥은 몸 쪽으로
    let rest = frame(
        pv[hand.index()] - pv[elbow.index()],
        Vec3::new(-sign, 0.0, 0.0),
    );
    let goal = frame(fingers, palm) * turned_back(&rest);
    let held = rot(pose.rot[arm.index()]) * rot(pose.rot[elbow.index()]);
    pose.rot[hand.index()] = angles(&(turned_back(&held) * goal));
}

/// 가만히 서 있을 때의 잔동작 한 바퀴 (초)
const FIDGET_EVERY: f32 = 54.0;

/// 손이 오가는 동안 팔을 옆으로 벌려 몸을 돌아간다 (곧장 가면 몸을 뚫는다)
fn around(pose: &mut BodyPose, w: f32, left: bool) {
    let out = 4.0 * w * (1.0 - w) * 0.42;
    let (arm, sign) = if left {
        (Bone::ArmL, 1.0)
    } else {
        (Bone::ArmR, -1.0)
    };
    pose.rot[arm.index()].z += out * sign;
}

/// 가만히 서 있으면 가끔 하는 잔동작: 뒷짐 지기, 한 손 허리에 얹기, 어깨 풀기.
/// 상체만 움직이므로 서 있는 다리와 겹쳐도 발은 제자리다
pub fn fidget(pose: &mut BodyPose, d: &Drive) {
    let pv = &d.pivots;
    let t = d.time.rem_euclid(FIDGET_EVERY);
    // (시작, 길이) 안에서 부드럽게 들어왔다 나간다
    let during = |from: f32, long: f32| {
        smooth(from, from + 0.9, t) * (1.0 - smooth(from + long - 0.9, from + long, t))
    };
    let back = during(9.0, 8.0);
    if back > 0.001 {
        let mut p = *pose;
        // 허리 뒤에서 두 손을 모은다 (한 손목이 다른 손 위에)
        for left in [true, false] {
            let sign = if left { 1.0 } else { -1.0 };
            let to = Vec3::new(sign * 0.16, if left { -0.74 } else { -0.80 }, -0.40);
            reach(&mut p, pv, left, to, Vec3::new(sign, 0.0, -0.35));
        }
        p.rot[Bone::Chest.index()].x -= 0.05;
        p.rot[Bone::Head.index()] += Vec3::new(0.03, 0.12 * (d.time * 0.8).sin(), 0.05);
        *pose = pose.lerp(&p, back);
        around(pose, back, true);
        around(pose, back, false);
    }
    let waist = during(27.0, 7.0);
    if waist > 0.001 {
        let mut p = *pose;
        // 손등이 골반 옆에 닿고 팔꿈치는 옆으로
        let hip = d.pivots[Bone::ThighL.index()].x;
        let arm = (pv[Bone::ArmL.index()] - pv[Bone::ForearmL.index()]).length()
            + (pv[Bone::ForearmL.index()] - pv[Bone::HandL.index()]).length();
        let side = (hip + 0.09) / arm;
        reach(
            &mut p,
            pv,
            true,
            Vec3::new(side, -0.60, -0.02),
            Vec3::new(1.0, 0.0, -0.75),
        );
        p.rot[Bone::HandL.index()] = Vec3::new(0.25, 0.0, -0.45);
        p.rot[Bone::Head.index()].z -= 0.06;
        *pose = pose.lerp(&p, waist);
        around(pose, waist, true);
    }
    let roll = during(43.0, 4.5);
    if roll > 0.001 {
        // 두 어깨를 뒤로 돌리며 고개를 기울인다
        let turn = (t - 43.0) * 2.8;
        for (b, sign) in [(Bone::ShoulderL, 1.0), (Bone::ShoulderR, -1.0)] {
            pose.rot[b.index()] +=
                Vec3::new(0.0, sign * 0.10 * turn.cos(), sign * 0.13 * turn.sin()) * roll;
        }
        pose.rot[Bone::Chest.index()].x -= 0.05 * roll;
        pose.rot[Bone::Head.index()] += Vec3::new(-0.04, 0.0, 0.16 * (turn * 0.5).sin()) * roll;
    }
}

/// 웅크리기·기울이기·제자리에서 돌기를 서 있는 자세에 더한다. 발은 있던 자리에서 옮겨 딛는다.
/// `moving`: 걷는 정도 (걸으면 발은 걸음새가 정한다)
pub fn settle_body(pose: &mut BodyPose, d: &Drive, moving: f32) {
    let b = &d.blend;
    // 엎드리고 일어날 때는 무릎을 굽혀 거쳐 간다
    let c = b.crouch.max(3.6 * b.prone * (1.0 - b.prone));
    let (lean, turn) = (b.lean, b.turn * (1.0 - moving));
    if c < 1e-3 && lean.abs() < 1e-3 && turn < 1e-3 {
        return;
    }
    let pv = &d.pivots;
    let mut feet = [foot_now(pose, pv, true), foot_now(pose, pv, false)];
    let long = leg_length(pv);
    let breath = (d.time * 1.9).sin();
    pose.offset.y -= long * crouch_drop(moving) * c + breath * 0.004 * c;
    pose.offset.z -= long * 0.06 * c;
    pose.offset.x -= lean * 0.05;
    let add = |p: &mut BodyPose, bone: Bone, x: f32, y: f32, z: f32| {
        p.rot[bone.index()] += Vec3::new(x, y, z);
    };
    add(pose, Bone::Hips, 0.24 * c, 0.0, 0.1 * lean);
    add(pose, Bone::Chest, 0.24 * c, 0.0, 0.3 * lean);
    add(pose, Bone::Head, -0.42 * c, 0.0, -0.16 * lean);
    // 팔꿈치를 굽혀 두 손을 몸 앞에 준비한다
    for (arm, fore, sign) in [
        (Bone::ArmL, Bone::ForearmL, 1.0),
        (Bone::ArmR, Bone::ForearmR, -1.0),
    ] {
        add(pose, arm, -0.3 * c, 0.0, 0.1 * c * sign);
        add(pose, fore, -0.75 * c * (1.0 - moving * 0.5), 0.0, 0.0);
    }
    // 멈춰 있으면 한 발은 앞에 딛고, 다른 발은 뒤에서 발볼로 받친다
    let still = c * (1.0 - moving);
    let ankle = pv[Bone::FootL.index()].y;
    for (i, f) in feet.iter_mut().enumerate() {
        let left = i == 0;
        let sign = if left { 1.0 } else { -1.0 };
        let mut low = rest_foot(pv, left, 0.03, if left { 0.2 } else { -0.2 } * long);
        low.yaw = sign * 0.28;
        if !left {
            low.pitch = 0.85;
            low.at.y += ankle * 0.9;
        }
        *f = f.lerp(&low, still);
        // 제자리에서 돌 때는 발을 번갈아 들었다 놓는다
        let lift = (d.phase + if left { 0.0 } else { PI }).sin().max(0.0);
        f.at.y += lift * 0.07 * turn;
        f.pitch += lift * 0.25 * turn;
        plant(pose, pv, left, f);
    }
}

/// 웅크릴 때 엉덩이가 내려가는 만큼 (다리 길이의 몫)
fn crouch_drop(moving: f32) -> f32 {
    0.42 - 0.1 * moving
}

/// 시선: 고개가 먼저, 많이 돌면 가슴도 따라 돈다. 등 뒤를 볼 때는 앞을 본다
pub fn look_at(pose: &mut BodyPose, d: &Drive) {
    let b = &d.blend;
    let busy = b.lie + b.climb + b.vault + b.wave + b.clap + b.dance + b.emote * 0.8 + b.fish;
    let w = (1.0 - busy).clamp(0.0, 1.0);
    if w <= 0.0 {
        return;
    }
    let (yaw, pitch) = (b.look[0] * w, b.look[1] * w);
    // 앉아 있거나 엎드리면 고개만 돌린다
    let body = 0.4 * (1.0 - b.resting()) * (1.0 - b.prone);
    pose.rot[Bone::Chest.index()] += Vec3::new(-pitch * 0.35 * (1.0 - b.prone), yaw * body, 0.0);
    pose.rot[Bone::Head.index()] +=
        Vec3::new(-pitch * 0.5, (yaw * (1.0 - body)).clamp(-1.0, 1.0), 0.0);
}

/// 엎드려 기는 걸음 한 번에 나아가는 거리 (m, 두 걸음)
pub const CRAWL_CYCLE: f32 = 0.8;

/// 엎드려 기기: 팔뚝으로 바닥을 짚고, 반대쪽 팔과 다리를 번갈아 당긴다
pub fn crawl(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    let pv = &d.pivots;
    let go = smooth(0.05, 0.6, d.blend.speed);
    let s = d.phase.sin() * go;
    let breath = (d.time * 1.6).sin() * (1.0 - go);
    let hip = pv[Bone::Hips.index()].y;
    pose.offset.y = 0.12 - hip + breath * 0.003;
    pose.offset.z = -0.32;
    // 엉덩이를 당기는 다리 쪽으로 살짝 튼다
    pose.rot[Bone::Hips.index()] = angles(
        &(Mat4::from_rotation_x(FRAC_PI_2 - 0.03)
            * Mat4::from_rotation_y(s * 0.12)
            * Mat4::from_rotation_z(s * 0.1)),
    );
    let set = |p: &mut BodyPose, b: Bone, x: f32, y: f32, z: f32| {
        p.rot[b.index()] = Vec3::new(x, y, z);
    };
    set(
        &mut pose,
        Bone::Chest,
        -0.36 - breath * 0.012,
        -s * 0.16,
        -s * 0.12,
    );
    set(&mut pose, Bone::Head, -0.82, s * 0.08, s * 0.05);
    // 팔: 팔꿈치는 어깨 앞 바닥에, 아래팔은 앞으로 눕힌다. 당길 때 팔꿈치가 몸 쪽으로 온다
    for (left, k) in [(true, s), (false, -s)] {
        let sign = if left { 1.0 } else { -1.0 };
        reach(
            &mut pose,
            pv,
            left,
            Vec3::new(sign * (0.34 - 0.08 * k), 0.42 + 0.26 * k, 0.52),
            Vec3::new(sign * 0.7, -0.6, 0.7),
        );
    }
    // 다리: 뻗은 채 바닥에 붙이고, 번갈아 무릎을 옆으로 당긴다
    for (thigh, shin, foot, k, sign) in [
        (Bone::ThighL, Bone::ShinL, Bone::FootL, -s, 1.0),
        (Bone::ThighR, Bone::ShinR, Bone::FootR, s, -1.0),
    ] {
        let pull = k.max(0.0);
        // 다리를 제 축으로 돌려 무릎이 옆을 보게 한 뒤 벌린다 (무릎이 바닥으로 파고들지 않게)
        let m = Mat4::from_rotation_x(0.05)
            * Mat4::from_rotation_z(sign * (0.16 + 0.75 * pull))
            * Mat4::from_rotation_y(sign * (0.5 + 0.9 * pull));
        pose.rot[thigh.index()] = angles(&m);
        set(&mut pose, shin, 0.1 + 1.25 * pull, 0.0, 0.0);
        set(&mut pose, foot, 1.05 - 0.3 * pull, 0.0, 0.0);
    }
    pose
}

/// 짚고 넘기: 한 손을 짚고 두 다리를 옆으로 모아 넘긴 뒤 발부터 내려선다
pub fn vault(d: &Drive) -> BodyPose {
    let mut pose = BodyPose::default();
    let p = d.blend.vault_at;
    // 짚는 정도 (가운데에서 가장), 다리를 모으는 정도, 내려설 준비
    let hold = smooth(0.05, 0.3, p) * (1.0 - smooth(0.6, 0.85, p));
    let tuck = smooth(0.1, 0.4, p) * (1.0 - smooth(0.62, 0.95, p));
    let land = smooth(0.62, 0.95, p);
    let mut set = |b: Bone, x: f32, y: f32, z: f32| {
        pose.rot[b.index()] = Vec3::new(x, y, z);
    };
    set(
        Bone::Hips,
        0.35 * hold - 0.1 * land,
        0.3 * tuck,
        -0.45 * tuck,
    );
    set(Bone::Chest, 0.3 * hold + 0.12, -0.25 * tuck, 0.3 * tuck);
    set(Bone::Head, -0.35 * hold, 0.0, 0.12 * tuck);
    set(Bone::ThighL, -1.55 * tuck - 0.75 * land, 0.0, 0.1);
    set(Bone::ShinL, 1.7 * tuck + 0.45 * land, 0.0, 0.0);
    set(Bone::ThighR, -1.2 * tuck - 0.1 * land, 0.0, -0.05);
    set(Bone::ShinR, 1.9 * tuck + 0.55 * land, 0.0, 0.0);
    set(Bone::FootL, 0.4 * tuck - 0.1 * land, 0.0, 0.0);
    set(Bone::FootR, 0.5 * tuck, 0.0, 0.0);
    // 왼손은 짚고 (넘어가며 뒤로 밀린다), 오른팔은 균형
    set(Bone::ArmL, -0.75 + 1.3 * p, 0.0, 0.3 * hold + 0.15);
    set(Bone::ForearmL, -0.25 - 0.4 * (1.0 - hold), 0.0, 0.0);
    set(Bone::HandL, 0.9 * hold, 0.0, 0.0);
    set(Bone::ArmR, -0.5, 0.0, -0.75 * tuck - 0.25);
    set(Bone::ForearmR, -0.9, 0.0, 0.0);
    pose
}

/// 감정 표현의 자세. `t`는 시작한 지 지난 시간 (초)
pub fn emote(d: &Drive, e: Emote, t: f32) -> BodyPose {
    let mut pose = BodyPose::default();
    breathe(&mut pose, d.time);
    let pv = &d.pivots;
    let v = Vec3::new;
    // 잠깐 켜졌다 꺼지는 정도
    let hold = |a: f32, b: f32, ease: f32| smooth(a, a + ease, t) * (1.0 - smooth(b - ease, b, t));
    macro_rules! add {
        ($b:ident, $x:expr, $y:expr, $z:expr) => {
            pose.rot[Bone::$b.index()] += v($x, $y, $z)
        };
    }
    macro_rules! hand {
        ($b:ident, $x:expr, $y:expr, $z:expr) => {
            pose.rot[Bone::$b.index()] = v($x, $y, $z)
        };
    }
    let mut spread = 0.0;
    match e {
        Emote::Bow => {
            // 두 손을 앞에 모으고 허리를 숙인다
            let k = hold(0.15, 1.9, 0.5);
            add!(Hips, 0.55 * k, 0.0, 0.0);
            add!(Chest, 0.3 * k, 0.0, 0.0);
            add!(Head, 0.2 * k, 0.0, 0.0);
            pose.offset.z -= 0.1 * k;
            reach(&mut pose, pv, true, v(0.07, -0.86, 0.36), v(1.0, 0.0, -0.4));
            reach(
                &mut pose,
                pv,
                false,
                v(-0.05, -0.88, 0.4),
                v(-1.0, 0.0, -0.4),
            );
        }
        Emote::Salute => {
            // 손끝을 눈썹 끝에 붙인다. 손과 아래팔은 한 줄이고 위팔은 옆으로 든다
            let k = hold(0.0, 2.5, 0.28);
            add!(Chest, -0.05 * k, 0.0, 0.0);
            add!(Head, -0.03, 0.0, 0.0);
            let along = v(0.72, 0.62, 0.06);
            let brow = v(-0.20, 0.52, 0.40);
            let up = brow - along * 0.42;
            reach(
                &mut pose,
                pv,
                false,
                v(-0.42, -0.86, 0.12).lerp(up, k),
                v(-1.0, -0.15 * k, -0.2),
            );
            if k > 0.0 {
                let own = pose.rot[Bone::HandR.index()];
                turn_hand(&mut pose, pv, false, along, v(0.45, -0.45, 0.75));
                let hand = Bone::HandR.index();
                pose.rot[hand] = blend(own, pose.rot[hand], k);
            }
        }
        Emote::Point => {
            // 팔을 뻗기 전에 살짝 당긴다
            let wind = hold(0.0, 0.35, 0.15);
            add!(Chest, 0.04, 0.22 - 0.3 * wind, 0.0);
            add!(Head, 0.0, -0.18, 0.0);
            let along = v(-0.18, 0.06 + 0.25 * wind, 1.0);
            reach(
                &mut pose,
                pv,
                false,
                v(-0.62, 0.02, 0.86 - 0.42 * wind),
                v(-0.8, -1.0, 0.0),
            );
            turn_hand(&mut pose, pv, false, along, v(0.75, -0.65, 0.0));
            add!(ForearmL, -0.3, 0.0, 0.0);
        }
        Emote::Cheer => {
            // 주먹을 가슴 앞에 모으며 몸을 낮췄다가, 두 팔을 번쩍 들고 통통 뛴다.
            // 내려설 때는 팔꿈치가 굽고 뛰어오를 때 다시 펴진다
            let throw = smooth(0.16, 0.42, t);
            let beat = ((t - 0.3).max(0.0) * 2.0).fract();
            // 제 무게로 떠올랐다 내려오는 곡선. 구르는 빠르기와 이어져야 치마와 코트가 구겨지지 않는다
            let air = (beat / 0.6).min(1.0);
            let hop = 4.0 * air * (1.0 - air) * throw;
            let land = (PI * ((beat - 0.6) / 0.4).clamp(0.0, 1.0)).sin() * throw;
            let dip = land.max(smooth(0.0, 0.16, t) * (1.0 - throw));
            let sway = (t * 2.0 * PI).sin() * throw;
            pose.offset.y += hop * 0.08 - dip * 0.06;
            add!(Hips, 0.05 * dip, 0.0, 0.03 * sway);
            add!(Chest, 0.10 * dip - 0.09 * hop, 0.0, -0.06 * sway);
            add!(Head, -0.10 * hop - 0.04, 0.0, 0.07 * sway);
            for left in [true, false] {
                let sign = if left { 1.0 } else { -1.0 };
                // 한쪽 팔이 아주 조금 늦게 따라온다
                let late = if left { 0.0 } else { 0.05 };
                let on = ((t - 0.3 - late).max(0.0) * 2.0).fract();
                let pump = (PI * ((on - 0.5) / 0.5).clamp(0.0, 1.0)).sin();
                let up = v(0.74, 0.84, 0.10).lerp(v(0.76, 0.52, 0.20), pump);
                let at = v(0.40, -0.30, 0.42).lerp(up, smooth(0.16 + late, 0.40 + late, t));
                reach(
                    &mut pose,
                    pv,
                    left,
                    v(at.x * sign, at.y, at.z),
                    v(sign, -0.55, -0.25),
                );
                let mut f = rest_foot(pv, left, 0.035, 0.0);
                f.at.y += hop * 0.08;
                f.yaw = sign * 0.32;
                f.pitch = 0.5 * hop;
                plant(&mut pose, pv, left, &f);
            }
            return pose;
        }
        Emote::Laugh => {
            // 배를 잡고 어깨를 들썩인다
            let shake = (t * 15.0).sin();
            let back = (t * 1.6).sin();
            add!(Hips, 0.08 + 0.06 * back, 0.0, 0.0);
            add!(Chest, 0.2 + 0.14 * back + shake * 0.025, 0.0, 0.0);
            add!(Head, -0.16 - 0.2 * back + shake * 0.03, 0.0, 0.05);
            add!(ShoulderL, 0.0, 0.0, 0.05 + 0.04 * shake);
            add!(ShoulderR, 0.0, 0.0, -0.05 - 0.04 * shake);
            pose.offset.y -= 0.015 + 0.008 * shake;
            reach(&mut pose, pv, true, v(0.24, -0.6, 0.42), v(1.0, -0.4, -0.2));
            reach(
                &mut pose,
                pv,
                false,
                v(-0.22, -0.52, 0.46),
                v(-1.0, -0.4, -0.2),
            );
            for left in [true, false] {
                let sign = if left { 1.0 } else { -1.0 };
                turn_hand(&mut pose, pv, left, v(-sign, -0.25, 0.0), v(0.0, 0.1, -1.0));
            }
        }
        Emote::Sad => {
            // 어깨가 처지고 고개를 떨군 채 한 발로 땅을 비빈다
            add!(Hips, 0.05, 0.0, 0.0);
            add!(Chest, 0.24, 0.0, (d.time * 0.7).sin() * 0.03);
            add!(Head, 0.38, (d.time * 0.9).sin() * 0.12, 0.05);
            add!(ShoulderL, 0.0, 0.0, -0.1);
            add!(ShoulderR, 0.0, 0.0, 0.1);
            add!(ArmL, -0.22, 0.0, -0.05);
            add!(ArmR, -0.22, 0.0, 0.05);
            plant(&mut pose, pv, true, &rest_foot(pv, true, 0.0, 0.0));
            let mut f = rest_foot(pv, false, 0.0, 0.07);
            f.yaw = -0.1 + 0.3 * (t * 2.4).sin();
            f.pitch = 0.35;
            f.at.y += 0.03;
            plant(&mut pose, pv, false, &f);
            return pose;
        }
        Emote::HandsUp => {
            let tremble = (t * 21.0).sin() * 0.008;
            add!(Head, 0.0, (t * 0.9).sin() * 0.18, 0.0);
            add!(Chest, -0.06, 0.0, 0.0);
            for left in [true, false] {
                let sign = if left { 1.0 } else { -1.0 };
                let shake = tremble * sign;
                aim_arm(
                    &mut pose,
                    pv,
                    left,
                    v(sign * 0.92, -0.22, 0.30),
                    v(sign * (0.20 + shake), 1.0, 0.10),
                );
                turn_hand(
                    &mut pose,
                    pv,
                    left,
                    v(sign * (0.06 + shake * 2.0), 1.0, -0.08),
                    v(-sign * 0.12, 0.0, 1.0),
                );
            }
        }
        Emote::ThumbsUp => {
            let push =
                smooth(0.1, 0.35, t) + 0.12 * (PI * ((t - 0.35) / 0.3).clamp(0.0, 1.0)).sin();
            add!(Chest, 0.02, 0.14, 0.0);
            add!(Head, 0.06, -0.06, -0.14);
            reach(
                &mut pose,
                pv,
                false,
                v(-0.50, -0.20, 0.36 + 0.40 * push),
                v(-0.7, -1.0, -0.1),
            );
            // 주먹은 앞으로, 엄지는 하늘로
            turn_hand(&mut pose, pv, false, v(0.10, 0.10, 1.0), v(1.0, 0.0, 0.0));
            add!(ForearmL, -0.3, 0.0, 0.0);
        }
        Emote::CrossArms => {
            let tap = (t * 6.0).sin().max(0.0) * smooth(1.5, 2.0, t % 5.0) * 0.18;
            add!(Chest, -0.05, 0.0, 0.0);
            add!(Head, 0.05, 0.0, 0.08 * (d.time * 0.6).sin());
            // 왼팔이 아래, 오른팔이 그 위. 손은 반대쪽 위팔에 얹는다
            for (left, at) in [(true, v(-0.12, -0.42, 0.40)), (false, v(0.10, -0.32, 0.50))] {
                let sign = if left { 1.0 } else { -1.0 };
                reach(&mut pose, pv, left, at, v(sign, -0.6, -0.1));
                turn_hand(
                    &mut pose,
                    pv,
                    left,
                    v(-sign, 0.16, -0.30),
                    v(-sign * 0.3, 0.0, -1.0),
                );
            }
            plant(&mut pose, pv, true, &rest_foot(pv, true, 0.02, 0.0));
            let mut f = rest_foot(pv, false, 0.03, 0.08);
            f.pitch = -tap * 1.6;
            plant(&mut pose, pv, false, &f);
            return pose;
        }
        Emote::Think => {
            // 한 손으로 턱을 받치고, 다른 손은 그 팔꿈치에
            add!(Chest, 0.05, 0.08, 0.0);
            add!(
                Head,
                0.08 - 0.12 * smooth(0.3, 0.9, (t * 0.8).sin()),
                0.12,
                0.14
            );
            reach(
                &mut pose,
                pv,
                false,
                v(-0.11, 0.02, 0.41),
                v(-0.5, -1.0, 0.2),
            );
            turn_hand(
                &mut pose,
                pv,
                false,
                v(0.22, 1.0, -0.05),
                v(0.35, 0.0, -1.0),
            );
            reach(
                &mut pose,
                pv,
                true,
                v(-0.06, -0.48, 0.42),
                v(1.0, -0.6, -0.1),
            );
            turn_hand(&mut pose, pv, true, v(-1.0, 0.10, -0.12), v(0.0, 0.6, -1.0));
        }
        Emote::Heart => {
            // 꽃받침: 턱 아래에 두 손을 모아 얼굴을 받치고 윙크한다
            let give = 0.08 * (t * 3.2).sin();
            let sway = (t * 3.2).sin();
            add!(Hips, 0.0, 0.0, 0.05 * sway);
            add!(Chest, -0.04, 0.0, 0.07 * sway);
            add!(Head, 0.0, 0.0, 0.08 * sway);
            pose.offset.x -= 0.02 * sway;
            for left in [true, false] {
                let sign = if left { 1.0 } else { -1.0 };
                reach(
                    &mut pose,
                    pv,
                    left,
                    v(sign * 0.09, -0.02, 0.44 + give),
                    v(sign * 0.7, -1.0, 0.0),
                );
                turn_hand(
                    &mut pose,
                    pv,
                    left,
                    v(sign * 0.66, 1.0, -0.12),
                    v(-sign * 0.60, 0.40, -0.70),
                );
            }
        }
        Emote::Stretch => {
            let k = hold(0.2, 3.6, 0.8);
            let side = (t * 1.7).sin() * k;
            add!(Chest, -0.2 * k, 0.0, 0.2 * side);
            add!(Hips, -0.04 * k, 0.0, 0.05 * side);
            add!(Head, -0.2 * k, 0.0, 0.08 * side);
            pose.offset.y += 0.03 * k;
            let y = -0.7 + 1.75 * k;
            reach(
                &mut pose,
                pv,
                true,
                v(0.46, y, 0.12 + 0.4 * (1.0 - k)),
                v(1.0, 0.0, 0.3),
            );
            reach(
                &mut pose,
                pv,
                false,
                v(-0.46, y, 0.12 + 0.4 * (1.0 - k)),
                v(-1.0, 0.0, 0.3),
            );
            for left in [true, false] {
                let mut f = rest_foot(pv, left, 0.0, 0.0);
                f.at.y += 0.045 * k;
                f.pitch = 0.45 * k;
                plant(&mut pose, pv, left, &f);
            }
            return pose;
        }
        Emote::StepDance => {
            // 옆으로 한 걸음씩 디디며 두 팔을 흔든다
            let beat = t * 4.4;
            let side = beat.sin();
            let up = beat.cos().abs();
            pose.offset.x += side * 0.09;
            pose.offset.y -= 0.03 + 0.035 * up;
            add!(Hips, 0.05, side * 0.2, -side * 0.12);
            add!(Chest, 0.04, -side * 0.35, side * 0.16);
            add!(Head, 0.05 * (beat * 2.0).sin(), side * 0.15, -side * 0.08);
            let swing = |s: f32| v(0.32 + 0.12 * s, -0.42 + 0.3 * s, 0.4 + 0.12 * s);
            let (l, mut r) = (swing(side), swing(-side));
            r.x = -r.x;
            reach(&mut pose, pv, true, l, v(1.0, -0.8, -0.2));
            reach(&mut pose, pv, false, r, v(-1.0, -0.8, -0.2));
            for (left, k) in [(true, -side), (false, side)] {
                let mut f = rest_foot(pv, left, 0.07, 0.0);
                let lift = k.max(0.0);
                f.at.y += 0.06 * lift;
                f.at.x -= if left { 0.09 } else { -0.09 } * lift;
                f.pitch = 0.5 * lift;
                plant(&mut pose, pv, left, &f);
            }
            return pose;
        }
        Emote::SwayDance => {
            // 두 팔을 위로 물결치듯 흔들며 온몸을 좌우로
            let beat = t * 2.6;
            let side = beat.sin();
            let late = (beat - 0.6).sin();
            pose.offset.x += side * 0.06;
            pose.offset.y -= 0.02 + 0.02 * (beat * 2.0).cos();
            add!(Hips, 0.0, 0.0, -side * 0.14);
            add!(Chest, 0.0, late * 0.15, side * 0.24);
            add!(Head, 0.0, 0.0, -late * 0.16);
            reach(
                &mut pose,
                pv,
                true,
                v(0.8 - 0.25 * late, 0.86, 0.22),
                v(1.0, -0.2, 0.2),
            );
            reach(
                &mut pose,
                pv,
                false,
                v(-0.8 - 0.25 * late, 0.86, 0.22),
                v(-1.0, -0.2, 0.2),
            );
            hand!(HandL, 0.0, 0.0, -0.4 * late);
            hand!(HandR, 0.0, 0.0, -0.4 * late);
            spread = 0.05;
        }
    }
    stand_on(&mut pose, pv, spread);
    pose
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::default_pivots;

    /// 각도로 바꿨다가 되돌려도 같은 회전이다
    #[test]
    fn angles_round_trip() {
        for i in 0..200 {
            let f = i as f32;
            let r = Vec3::new(
                (f * 0.71).sin() * 3.0,
                (f * 1.3).cos() * 3.0,
                (f * 0.37).sin() * 3.0,
            );
            let (a, b) = (rot(r), rot(angles(&rot(r))));
            for p in [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ] {
                assert!(
                    (a.transform_point(p) - b.transform_point(p)).length() < 1e-3,
                    "{r:?}"
                );
            }
        }
    }

    /// 섞은 회전의 양 끝은 그대로이고, 가운데는 두 쪽에서 같은 만큼 떨어져 있다
    #[test]
    fn blend_takes_the_short_way() {
        let dir = |r: Vec3| rot(r).transform_point(Vec3::new(0.3, -0.9, 0.2));
        for i in 0..100 {
            let f = i as f32;
            let a = Vec3::new((f * 0.7).sin() * 2.0, (f * 1.1).sin(), (f * 0.4).cos());
            let b = Vec3::new((f * 0.3).cos() * 2.0, (f * 0.9).cos(), (f * 1.4).sin());
            assert!((dir(blend(a, b, 1e-4)) - dir(a)).length() < 2e-3);
            assert!((dir(blend(a, b, 0.9999)) - dir(b)).length() < 2e-3);
            let far = |r: Vec3, o: Vec3| {
                let m = turned_back(&rot(r)) * rot(o);
                m.cols[0][0] + m.cols[1][1] + m.cols[2][2]
            };
            let m = blend(a, b, 0.5);
            assert!((far(a, m) - far(m, b)).abs() < 1e-3);
            assert!((dir(nearest(a, b)) - dir(a)).length() < 1e-4);
        }
    }

    /// 손목은 정한 자리 가까이에 오고, 어깨가 거들어도 그 자리에서 벗어나지 않는다
    #[test]
    fn hands_land_where_told() {
        // 팔 길이에 견줘: 모델의 팔이 벌어진 만큼 빗나가도 되는 정도, 어깨가 거들 때 달라져도 되는 정도
        // (머리 위로 곧게 뻗으면 올라간 어깨만큼 더 높이 닿는다)
        let (aim, drift) = (0.2, 0.2);
        let pv = crate::figure::standing(0);
        let p = |b: Bone| pv[b.index()];
        let arm = (p(Bone::ArmL) - p(Bone::ForearmL)).length()
            + (p(Bone::ForearmL) - p(Bone::HandL)).length();
        for to in [
            Vec3::new(0.9, 0.5, 0.3),
            Vec3::new(0.4, 0.1, 0.9),
            Vec3::new(0.1, -0.4, 0.5),
            Vec3::new(0.5, 0.95, 0.1),
        ] {
            let wrist = |pose: &BodyPose| {
                let m = pose.part_matrices_with(Mat4::IDENTITY, &pv);
                m[Bone::HandL.index()].transform_point(p(Bone::HandL))
            };
            let mut pose = BodyPose::default();
            reach(&mut pose, &pv, true, to, Vec3::new(1.0, -0.6, 0.0));
            let told = wrist(&pose);
            crate::skeleton::shoulders(&mut pose, &pv);
            let got = wrist(&pose);
            let mut want = to * arm + Vec3::new(0.0, p(Bone::ArmL).y, p(Bone::ArmL).z);
            // 팔이 닿지 않는 곳이면 그 방향 끝
            let v = want - p(Bone::ArmL);
            want = p(Bone::ArmL) + v * (arm * 0.998 / v.length()).min(1.0);
            let (a, d) = ((told - want).length() / arm, (got - told).length() / arm);
            assert!(a < aim && d < drift, "{to:?}: {a} {d}");
        }
    }

    /// 잔동작은 튀지 않게 이어진다 (한 바퀴가 돌아와도)
    #[test]
    fn fidgets_come_and_go_softly() {
        let mut d = Drive {
            blend: Default::default(),
            phase: 0.0,
            time: 0.0,
            vertical: 0.0,
            hip_height: 0.72,
            size: 1.0,
            pivots: default_pivots(),
            dynamics: Default::default(),
        };
        let at = |d: &Drive| {
            let mut p = BodyPose::default();
            fidget(&mut p, d);
            p
        };
        let mut last = at(&d);
        let mut most: f32 = 0.0;
        for i in 1..(FIDGET_EVERY * 60.0) as usize * 2 {
            d.time = i as f32 / 60.0;
            let now = at(&d);
            for (a, b) in now.rot.iter().zip(&last.rot) {
                assert!((*a - *b).length() < 0.12, "{} {a:?} {b:?}", d.time);
                most = most.max(a.length());
            }
            last = now;
        }
        assert!(most > 0.5, "잔동작이 있다");
    }

    /// 엉덩이가 기울고 비틀려도 발은 정한 자리에 닿는다
    #[test]
    fn feet_land_where_told() {
        let pv = default_pivots();
        for i in 0..60 {
            let f = i as f32;
            let mut pose = BodyPose::default();
            pose.rot[Bone::Hips.index()] = Vec3::new(
                (f * 0.9).sin() * 0.4,
                (f * 0.5).cos() * 0.4,
                (f * 1.7).sin() * 0.2,
            );
            pose.offset.y = -0.12;
            for left in [true, false] {
                let mut want = rest_foot(&pv, left, 0.03, (f * 0.3).sin() * 0.12);
                want.pitch = 0.3;
                plant(&mut pose, &pv, left, &want);
                let got = foot_now(&pose, &pv, left);
                assert!((got.at - want.at).length() < 2e-3, "{i}: {got:?} {want:?}");
                assert!((got.pitch - want.pitch).abs() < 0.02);
            }
        }
    }
}
