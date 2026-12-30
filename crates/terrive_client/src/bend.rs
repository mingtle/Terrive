//! 관절 도우미 뼈: 꺾이고 비틀리는 자리의 굵기를 지킨다.
//!
//! 정점이 두 뼈의 변환을 곧바로 섞으면, 많이 꺾인 팔꿈치와 무릎은 납작하게 꺼지고 비튼 손목은 사탕
//! 껍질처럼 졸린다. 그래서 관절마다 반만 돈 뼈를 하나 더 두어 (위 뼈 → 반 뼈 → 아래 뼈) 차례로 섞고,
//! 팔다리에는 덜 비튼 뼈를 두어 비틀림을 길이 전체에 나눈다. 가만히 선 자세에서는 두 이웃 뼈를
//! 그대로 섞은 것과 같아서 모양이 달라지지 않는다.

use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, SkinWeights};

use crate::face::smooth;
use crate::moves::{blend, rot, turned_back};
use crate::skeleton::{BONE_COUNT, BodyPose, Bone};

type Pivots = [Vec3; BONE_COUNT];

/// 반만 도는 뼈를 두는 관절 (아래쪽 뼈로 부른다). toon.wgsl의 `sculpted`가 이 차례를 안다
const HALVES: [Bone; 14] = [
    Bone::Chest,
    Bone::Head,
    Bone::ArmL,
    Bone::ArmR,
    Bone::ForearmL,
    Bone::ForearmR,
    Bone::HandL,
    Bone::HandR,
    Bone::ThighL,
    Bone::ThighR,
    Bone::ShinL,
    Bone::ShinR,
    Bone::FootL,
    Bone::FootR,
];
/// 비틀림을 나누는 뼈: 위팔·허벅지는 제 비틀림을 덜고, 아래팔은 손의 비틀림을 미리 조금 받는다
const TWISTS: [Bone; 6] = [
    Bone::ArmL,
    Bone::ArmR,
    Bone::ForearmL,
    Bone::ForearmR,
    Bone::ThighL,
    Bone::ThighR,
];
pub const HELPER_COUNT: usize = HALVES.len() + TWISTS.len();
/// 팔레트 안의 첫 자리 (몸 빚기 숫자 다음)
pub const FIRST: usize = BONE_COUNT + crate::face::EXTRA_COUNT + crate::flesh::FLESH_COUNT;

fn half_of(b: Bone) -> u8 {
    let i = HALVES.iter().position(|h| *h == b).expect("관절");
    (FIRST + i) as u8
}

fn twist_of(b: Bone) -> u8 {
    let i = TWISTS.iter().position(|h| *h == b).expect("비트는 뼈");
    (FIRST + HALVES.len() + i) as u8
}

/// 팔다리의 다음 관절 (길이 방향을 정한다)
fn next(b: Bone) -> Option<Bone> {
    Some(match b {
        Bone::ArmL => Bone::ForearmL,
        Bone::ArmR => Bone::ForearmR,
        Bone::ForearmL => Bone::HandL,
        Bone::ForearmR => Bone::HandR,
        Bone::ThighL => Bone::ShinL,
        Bone::ThighR => Bone::ShinR,
        _ => return None,
    })
}

/// 축 둘레로 도는 회전
fn about(axis: Vec3, angle: f32) -> Mat4 {
    let (s, c) = angle.sin_cos();
    let mut m = Mat4::IDENTITY;
    for (i, e) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
        let v = e * c + axis.cross(e) * s + axis * (axis.dot(e) * (1.0 - c));
        m.cols[i] = [v.x, v.y, v.z, 0.0];
    }
    m
}

/// 방향 a를 방향 b로 옮기는 가장 짧은 회전
pub fn toward(a: Vec3, b: Vec3) -> Mat4 {
    let cross = a.cross(b);
    let s = cross.length();
    if s < 1e-6 {
        return Mat4::IDENTITY;
    }
    about(cross * (1.0 / s), s.atan2(a.dot(b)))
}

/// 회전을 휘두르기(길이 방향이 옮겨 가는 것)와 비틀기(길이 방향 둘레로 도는 것)로 나눈 뒤,
/// 저마다 `swing`, `twist`만큼만 한 회전
fn partly(r: &Mat4, along: Vec3, swing: f32, twist: f32) -> Mat4 {
    let to = r.transform_point(along);
    let cross = along.cross(to);
    let (s, c) = (cross.length(), along.dot(to));
    // 똑바로 뒤집히면 축이 정해지지 않는다: 팔은 앞으로 드는 쪽으로
    let axis = if s > 1e-4 { cross * (1.0 / s) } else { Vec3::X };
    let angle = s.atan2(c);
    let turn = turned_back(&about(axis, angle)) * *r;
    let side = if along.x.abs() < 0.9 {
        Vec3::X
    } else {
        Vec3::Z
    };
    let side = (side - along * side.dot(along)).normalize();
    let now = turn.transform_point(side);
    let roll = along.dot(side.cross(now)).atan2(side.dot(now));
    about(axis, angle * swing) * about(along, roll * twist)
}

/// 도우미 뼈들의 변환. `raw`: 체형을 입히기 전, `shaped`: 입힌 뒤의 뼈 변환, `scale`: 뼈마다 체형 배율
pub fn matrices(
    pose: &BodyPose,
    raw: &[Mat4; BONE_COUNT],
    shaped: &[Mat4; BONE_COUNT],
    scale: &[Vec3; BONE_COUNT],
    rest: &Pivots,
) -> [Mat4; HELPER_COUNT] {
    let turned = |b: Bone| rot(pose.rot[b.index()]);
    let along = |b: Bone| next(b).map(|n| (rest[n.index()] - rest[b.index()]).normalize());
    // 방향은 `parent`에서 `turn`만큼 돌고, 관절 자리 `at`은 두 뼈가 말하는 곳의 가운데
    let place = |parent: Bone, joint: Bone, turn: Mat4, size: Vec3, at: Vec3| {
        let mut m = raw[parent.index()] * turn;
        m.cols[3] = [at.x, at.y, at.z, 1.0];
        m * Mat4::from_scale(size) * Mat4::from_translation(-rest[joint.index()])
    };
    std::array::from_fn(|i| {
        if let Some(&b) = HALVES.get(i) {
            let p = b.parent().expect("위 뼈");
            let r = turned(b);
            let turn = match b {
                Bone::ArmL | Bone::ArmR | Bone::ThighL | Bone::ThighR => {
                    partly(&r, along(b).expect("팔다리"), 0.5, 0.15)
                }
                Bone::HandL | Bone::HandR => partly(&r, along(p).expect("팔다리"), 0.5, 0.75),
                _ => rot(blend(Vec3::ZERO, pose.rot[b.index()], 0.5)),
            };
            let c = rest[b.index()];
            let at =
                (shaped[p.index()].transform_point(c) + shaped[b.index()].transform_point(c)) * 0.5;
            let at = match b {
                Bone::ForearmL | Bone::ForearmR => at + tuck(raw, shaped, scale, rest, p, b),
                _ => at,
            };
            place(p, b, turn, (scale[p.index()] + scale[b.index()]) * 0.5, at)
        } else {
            let b = TWISTS[i - HALVES.len()];
            let d = along(b).expect("팔다리");
            let at = shaped[b.index()].transform_point(rest[b.index()]);
            let (p, turn) = match b {
                Bone::ForearmL | Bone::ForearmR => {
                    (b, partly(&turned(next(b).expect("손")), d, 0.0, 0.5))
                }
                _ => (b.parent().expect("위 뼈"), partly(&turned(b), d, 1.0, 0.4)),
            };
            place(p, b, turn, scale[b.index()], at)
        }
    })
}

/// 굽힌 팔꿈치의 바깥 모서리를 안으로 당기는 정도 (끝까지 접었을 때, 팔 반지름의 배).
/// 안 당기면 모서리가 튀어나와 보이고, 0.6이면 호스처럼 흐물거린다
const TUCK: f32 = 0.3;
/// 팔꿈치의 팔 반지름 (여자 모델 기준, m)
const ARM_RADIUS: f32 = 0.029;

/// 굽힌 팔꿈치가 튀어나오지 않게 반 뼈를 두 팔 사이 안쪽으로 당긴다. 편 팔에서는 0
fn tuck(
    raw: &[Mat4; BONE_COUNT],
    shaped: &[Mat4; BONE_COUNT],
    scale: &[Vec3; BONE_COUNT],
    rest: &Pivots,
    upper: Bone,
    fore: Bone,
) -> Vec3 {
    let hand = next(fore).expect("손");
    let joint = |b: Bone, at: Bone| shaped[b.index()].transform_point(rest[at.index()]);
    let elbow = joint(fore, fore);
    let up = (joint(upper, upper) - elbow).normalize();
    let down = (joint(fore, hand) - elbow).normalize();
    // 뼈 변환에 든 키 배율
    let [x, y, z, _] = raw[fore.index()].cols[1];
    let tall = Vec3::new(x, y, z).length();
    let thick = ARM_RADIUS * tall * (scale[fore.index()].x + scale[fore.index()].z) * 0.5;
    (up + down) * (0.5 * TUCK * thick)
}

/// 어깨에서 반 뼈를 쓰는 정도. 다 쓰면 팔을 들 때 위팔 바깥이 불룩하게 밀려 나오고, 안 쓰면 뿔처럼 접힌다
const SHOULDER: f32 = 0.35;

/// 선형으로 0→1
fn ramp(from: f32, to: f32, v: f32) -> f32 {
    ((v - from) / (to - from)).clamp(0.0, 1.0)
}

/// 팔다리 하나: 세 뼈와 꺾이는 두 관절이 휘는 길이의 절반 (여자 모델 기준, m)
struct Limb {
    bones: [Bone; 3],
    bands: [f32; 2],
    /// 끝 관절 앞에서 비틀림을 미리 받는다 (아래팔)
    wrist: bool,
}

const LIMBS: [Limb; 4] = [
    Limb {
        bones: [Bone::ArmL, Bone::ForearmL, Bone::HandL],
        bands: [0.022, 0.017],
        wrist: true,
    },
    Limb {
        bones: [Bone::ArmR, Bone::ForearmR, Bone::HandR],
        bands: [0.022, 0.017],
        wrist: true,
    },
    Limb {
        bones: [Bone::ThighL, Bone::ShinL, Bone::FootL],
        bands: [0.062, 0.026],
        wrist: false,
    },
    Limb {
        bones: [Bone::ThighR, Bone::ShinR, Bone::FootR],
        bands: [0.062, 0.026],
        wrist: false,
    },
];

/// 관절 하나를 셋으로: (위 뼈, 반 뼈, 아래 뼈)
fn thirds(t: f32) -> (f32, f32, f32) {
    let half = 2.0 * t.min(1.0 - t);
    (1.0 - t - half * 0.5, half, t - half * 0.5)
}

/// 정점 하나의 무게를 도우미 뼈까지 나눈 것. `spine`: 허리에서 함께 휘는 옷이나 살
fn share(p: Vec3, s: SkinWeights, at: &Pivots, spine: bool) -> SkinWeights {
    let mut w = [0.0f32; 256];
    for (j, v) in s.joints.into_iter().zip(s.weights) {
        w[j as usize] += v;
    }
    let id = |b: Bone| b.index();
    // 쇄골은 어깨 위쪽만 끌고 간다: 겨드랑이 아래 옆구리까지 따라 돌면 팔을 들 때 몸통이 역삼각형이 된다
    let fall = 1.0 - smooth(1.03, 1.13, p.y);
    for b in [Bone::ShoulderL, Bone::ShoulderR] {
        let v = w[id(b)] * fall;
        w[id(b)] -= v;
        w[id(Bone::Chest)] += v;
    }
    // 등뼈: 허리 한 줄에서 접히지 않고 배에서 가슴 아래까지 나눠 휜다
    if spine {
        let trunk = w[id(Bone::Hips)] + w[id(Bone::Chest)];
        if trunk > 0.0 {
            let t = smooth(0.80, 0.99, p.y);
            w[id(Bone::Hips)] = trunk * (1.0 - t);
            w[id(Bone::Chest)] = trunk * t;
        }
    }
    let (hips, half, chest) = {
        let (a, b) = (w[id(Bone::Hips)], w[id(Bone::Chest)]);
        let sum = (a + b).max(1e-6);
        let (x, y, z) = thirds(b / sum);
        (x * sum, y * sum, z * sum)
    };
    if w[id(Bone::Hips)] > 0.0 {
        w[id(Bone::Hips)] = hips;
        w[id(Bone::Chest)] = chest;
        w[half_of(Bone::Chest) as usize] = half;
    }
    {
        let (a, b) = (w[id(Bone::Chest)], w[id(Bone::Head)]);
        if a > 0.0 && b > 0.0 {
            let (x, y, z) = thirds(b / (a + b));
            w[id(Bone::Chest)] = x * (a + b);
            w[half_of(Bone::Head) as usize] = y * (a + b);
            w[id(Bone::Head)] = z * (a + b);
        }
    }
    for l in &LIMBS {
        let [a, b, c] = l.bones;
        if !l.wrist {
            // 가랑이는 골반에 붙어 있다: 두 다리가 저마다 끌고 가면 가운데가 벌어진다
            let t = 0.7 * (1.0 - smooth(0.004, 0.040, p.x.abs())) * smooth(0.61, 0.70, p.y);
            for x in l.bones {
                w[id(Bone::Hips)] += w[id(x)] * t;
                w[id(x)] *= 1.0 - t;
            }
        }
        let own = w[id(a)] + w[id(b)] + w[id(c)];
        if own <= 0.0 {
            continue;
        }
        let (pa, pb, pc) = (at[id(a)], at[id(b)], at[id(c)]);
        let along = |q: Vec3, d: Vec3| (p - q).dot(d.normalize());
        // 몸통에 걸친 정점은 아래 관절을 따르지 않는다
        let free = smooth(0.6, 1.0, own);
        let e = ramp(-l.bands[0], l.bands[0], along(pb, pc - pa)) * free;
        let h = ramp(-l.bands[1], l.bands[1], along(pc, pc - pb)) * free;
        // 몸통과 만나는 관절: 무게는 그대로, 섞이는 만큼을 반 뼈로
        let rest = 1.0 - own;
        let shared = 2.0 * own.min(rest) * if l.wrist { SHOULDER } else { 1.0 };
        if shared > 0.0 {
            let keep = (rest - shared * 0.5) / rest;
            let limb: Vec<usize> = LIMBS.iter().flat_map(|l| l.bones).map(id).collect();
            for (j, v) in w.iter_mut().enumerate() {
                if !limb.contains(&j) {
                    *v *= keep;
                }
            }
            w[half_of(a) as usize] += shared;
        }
        let own = own - shared * 0.5;
        for x in l.bones {
            w[id(x)] = 0.0;
        }
        let (upper, elbow, lower) = thirds(e);
        // 위팔: 몸통 쪽에서는 덜 비튼 뼈, 관절로 갈수록 제 뼈
        let u = ramp(0.1, 0.9, along(pa, pb - pa) / (pb - pa).length());
        w[id(a)] += own * upper * u;
        w[twist_of(a) as usize] += own * upper * (1.0 - u);
        w[half_of(b) as usize] += own * elbow;
        let (fore, wrist, hand) = thirds(h);
        let (fore, wrist, hand) = (fore * lower, wrist * lower, hand * lower);
        let v = if l.wrist {
            ramp(0.15, 0.85, along(pb, pc - pb) / (pc - pb).length())
        } else {
            0.0
        };
        w[id(b)] += own * fore * (1.0 - v);
        if l.wrist {
            w[twist_of(b) as usize] += own * fore * v;
        }
        w[half_of(c) as usize] += own * wrist;
        w[id(c)] += own * hand;
    }
    let pairs: Vec<(u8, f32)> = w
        .iter()
        .enumerate()
        .filter(|(_, v)| **v > 1e-4)
        .map(|(j, v)| (j as u8, *v))
        .collect();
    SkinWeights::from_pairs(&pairs)
}

/// 부위 하나의 정점들을 도우미 뼈에 나눠 매단다. `k`: 여자 모델에 견준 몸 크기
pub fn joints(m: &mut MeshData, k: f32, spine: bool) {
    if !m.has_skin() {
        return;
    }
    let at = crate::figure::standing(0);
    let skin = m
        .positions()
        .iter()
        .enumerate()
        .map(|(i, p)| share(*p * (1.0 / k), m.skin_of(i), &at, spine))
        .collect();
    let whole = std::mem::take(m);
    *m = whole.with_skin(skin).expect("정점 수");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn helpers(pose: &BodyPose) -> ([Mat4; BONE_COUNT], [Mat4; HELPER_COUNT]) {
        let at = crate::figure::standing(0);
        let raw = pose.part_matrices_with(Mat4::IDENTITY, &at);
        let ones = [Vec3::new(1.0, 1.0, 1.0); BONE_COUNT];
        (raw, matrices(pose, &raw, &raw, &ones, &at))
    }

    fn skinned(p: Vec3, s: &SkinWeights, all: &([Mat4; BONE_COUNT], [Mat4; HELPER_COUNT])) -> Vec3 {
        let mut out = Vec3::ZERO;
        for (j, w) in s.joints.into_iter().zip(s.weights) {
            if w > 0.0 {
                let j = j as usize;
                let m = if j < BONE_COUNT {
                    &all.0[j]
                } else {
                    &all.1[j - FIRST]
                };
                out += m.transform_point(p) * w;
            }
        }
        out
    }

    /// 셰이더가 도우미 뼈의 자리를 안다
    #[test]
    fn shader_knows_the_helpers() {
        let shader = include_str!("../../terrive_render/src/toon.wgsl");
        assert!(shader.contains(&format!("HELP_AT: u32 = {FIRST}u;")));
    }

    #[test]
    fn standing_still_changes_nothing() {
        let all = helpers(&BodyPose::default());
        for m in &all.1 {
            let p = Vec3::new(0.13, 0.9, 0.05);
            assert!((m.transform_point(p) - p).length() < 1e-5);
        }
    }

    /// 굽힌 팔꿈치는 안쪽(앞위)으로 조금 당겨지고, 많이 굽힐수록 더 당겨진다
    #[test]
    fn a_bent_elbow_is_tucked_in() {
        let at = crate::figure::standing(0);
        let c = at[Bone::ForearmL.index()];
        let half = half_of(Bone::ForearmL) as usize - FIRST;
        let mut last = 0.0;
        for bend in [0.6f32, 1.2, 1.8, 2.4] {
            let mut pose = BodyPose::default();
            pose.rot[Bone::ForearmL.index()] = Vec3::new(-bend, 0.0, 0.0);
            let by = helpers(&pose).1[half].transform_point(c) - c;
            assert!(by.z > 0.0 && by.y > 0.0, "앞위로 {by:?}");
            assert!(by.length() > last && by.length() < 0.010);
            last = by.length();
        }
    }

    /// 관절 자리가 모델과 다른 체형에서도 굽힌 각을 바로 잰다
    #[test]
    fn elbows_of_other_figures_are_tucked_too() {
        use terrive_shared::avatar::{Avatar, Field};
        let rest = crate::figure::standing(1);
        for shape in 0..=12 {
            let look = Avatar::default()
                .with(Field::Body, 1)
                .with(Field::Figure, shape);
            let figure = crate::figure::Figure::of(&look);
            let pivots = figure.pivots(&rest);
            let push = |bend: f32| {
                let mut pose = BodyPose::default();
                pose.rot[Bone::ForearmL.index()] = Vec3::new(-bend, 0.0, 0.0);
                let raw = pose.part_matrices_with(Mat4::IDENTITY, &pivots);
                let mut shaped = raw;
                figure.reshape(&mut shaped, &rest, &pivots);
                let (a, b) = (Bone::ArmL, Bone::ForearmL);
                tuck(&raw, &shaped, figure.scales(), &rest, a, b).length()
                    / figure.scales()[b.index()].x
            };
            assert!(push(0.0) < 0.002, "{shape}: 편 팔 {}", push(0.0));
            assert!(push(1.6) > 0.005, "{shape}: 굽힌 팔 {}", push(1.6));
        }
    }

    /// 많이 꺾은 팔꿈치와 무릎, 비튼 손목에서도 둘레의 절반 넘게 남는다
    #[test]
    fn bent_limbs_keep_their_girth() {
        let at = crate::figure::standing(0);
        let cases = [
            (Bone::ForearmL, Vec3::new(-2.3, 0.0, 0.0), Bone::ArmL),
            (Bone::ShinL, Vec3::new(2.3, 0.0, 0.0), Bone::ThighL),
            (Bone::HandL, Vec3::new(0.0, 1.5, 0.0), Bone::ForearmL),
            (Bone::ArmL, Vec3::new(0.0, 1.5, 0.0), Bone::ArmL),
        ];
        for (joint, r, own) in cases {
            let mut pose = BodyPose::default();
            pose.rot[joint.index()] = r;
            let all = helpers(&pose);
            let c = at[joint.index()];
            for n in 0..12 {
                let y = c.y - 0.05 + n as f32 * 0.008;
                let s = SkinWeights::rigid(own.index() as u8);
                let on = |x: f32| {
                    let p = Vec3::new(c.x + x, y, 0.0);
                    skinned(p, &share(p, s, &at, false), &all)
                };
                let on_z = |z: f32| {
                    let p = Vec3::new(c.x, y, z);
                    skinned(p, &share(p, s, &at, false), &all)
                };
                let wide = (on(0.02) - on(-0.02)).length() / 0.04;
                let deep = (on_z(0.02) - on_z(-0.02)).length() / 0.04;
                assert!(wide > 0.8 && deep > 0.55, "{joint:?} {n} {wide} {deep}");
            }
        }
    }
}
