//! 체형: 모델은 그대로 두고 뼈마다 늘이고 줄여 비율을 바꾼다.
//!
//! 뼈의 배율은 그 관절을 중심으로 걸고, 다음 관절은 늘어난 만큼 옮긴다. 이웃한 뼈가 관절에서
//! 만나므로 옷과 살이 끊기지 않고, 머리카락·모자·가방도 따라간다. 발은 늘 땅에 닿는다.

use terrive_math::{Mat4, Vec3};
use terrive_shared::avatar::{Avatar, Field};

use crate::face::stretch;
use crate::flesh::Sculpt;
use crate::skeleton::{BONE_COUNT, BONES, Bone};

type Pivots = [Vec3; BONE_COUNT];

/// 체형 하나의 비율 (1이면 모델 그대로)
#[derive(Debug, Clone, Copy)]
struct Shape {
    legs: f32,
    torso: f32,
    head: f32,
    shoulders: f32,
    arms: f32,
    girth: f32,
    /// 목을 늘이는 길이 (m)
    neck: f32,
    /// 근육과 살 (0 모델 그대로, 1 아주 많이)
    muscle: f32,
    fat: f32,
    belly: f32,
    height: f32,
}

const fn shape(v: [f32; 7]) -> Shape {
    Shape {
        legs: v[0],
        torso: v[1],
        head: v[2],
        shoulders: v[3],
        arms: v[4],
        girth: v[5],
        neck: v[6],
        muscle: 0.0,
        fat: 0.0,
        belly: 0.0,
        height: 1.0,
    }
}

/// 비율에 근육·살·배·키를 더한다
const fn built(v: [f32; 7], muscle: f32, fat: f32, belly: f32, height: f32) -> Shape {
    Shape {
        muscle,
        fat,
        belly,
        height,
        ..shape(v)
    }
}

/// 모델 그대로의 다섯 등신 몸 (avatar의 "처음 몸")
const FIRST_BODY: usize = 13;

/// avatar의 "체형"과 같은 순서
const SHAPES: [Shape; 14] = [
    // 기본: 다리가 길고 머리가 작은 여섯 등신 남짓의 몸
    shape([1.17, 1.10, 0.86, 1.00, 1.12, 0.94, 0.010]),
    shape([0.90, 0.95, 1.03, 0.97, 0.94, 0.98, 0.0]),
    shape([1.11, 1.03, 0.93, 0.98, 1.06, 0.96, 0.005]),
    shape([1.27, 1.08, 0.85, 1.00, 1.15, 0.96, 0.014]),
    shape([1.17, 1.10, 0.88, 1.09, 1.13, 1.06, 0.008]),
    // 탄탄한: 운동한 어른
    built(
        [1.22, 1.10, 0.84, 1.06, 1.14, 1.0, 0.010],
        0.5,
        0.0,
        0.0,
        1.0,
    ),
    // 근육질: 전사
    built(
        [1.20, 1.14, 0.80, 1.16, 1.17, 1.06, 0.008],
        1.05,
        0.0,
        0.0,
        1.03,
    ),
    // 거구: 떡 벌어진 윗몸
    built(
        [1.08, 1.22, 0.71, 1.30, 1.24, 1.18, 0.0],
        1.3,
        0.3,
        0.1,
        1.10,
    ),
    // 통통한
    built([0.98, 1.0, 0.98, 1.02, 1.0, 1.06, 0.0], 0.0, 0.65, 0.3, 1.0),
    // 푸근한: 배가 나온 큰 몸
    built(
        [1.02, 1.12, 0.86, 1.08, 1.08, 1.12, 0.0],
        0.1,
        1.1,
        1.0,
        1.02,
    ),
    // 다부진: 작고 넓다
    built(
        [0.80, 1.04, 0.97, 1.24, 1.0, 1.17, 0.0],
        0.95,
        0.35,
        0.15,
        0.93,
    ),
    // 훤칠한: 일곱 등신이 넘는 큰 키
    built(
        [1.38, 1.12, 0.78, 1.05, 1.27, 0.98, 0.016],
        0.15,
        0.0,
        0.0,
        1.04,
    ),
    // 깡마른: 길고 가늘다
    built(
        [1.32, 1.12, 0.81, 0.97, 1.27, 0.84, 0.020],
        -0.3,
        -0.1,
        0.0,
        1.02,
    ),
    shape([1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0]),
];

/// 모델의 팔은 짧고, 위팔이 아래팔보다도 짧다. 손끝이 허벅지에 닿도록 어느 체형에서나 (위팔, 아래팔)을 늘인다
const REACH_OUT: (f32, f32) = (1.34, 1.10);

/// 뼈마다의 배율
#[derive(Debug, Clone, Copy)]
pub struct Figure {
    scale: [Vec3; BONE_COUNT],
    neck: f32,
    /// 온몸을 고르게 키우는 배율 (키)
    pub height: f32,
    plain: bool,
    /// 높이마다의 굵기
    pub sculpt: Sculpt,
    /// 허리를 펴고 (+) 구부린 정도
    pub posture: f32,
    /// 서 있을 때 이 몸에 맞게 위팔과 아래팔을 벌리는 각도 (옆으로, 안으로 모으면 -)
    pub splay: (f32, f32),
}

impl Figure {
    pub fn of(a: &Avatar) -> Self {
        // 막대를 양 끝까지 밀었을 때 줄고 느는 정도
        let k = |f, lo, hi| stretch(a.amount(f), lo, hi);
        let s = SHAPES[a.get(Field::Figure) as usize];
        // 남자 몸은 키가 커질수록 어깨가 더 벌어진다
        let broad = if a.get(Field::Body) == 1 {
            1.0 + (s.legs - 1.0).max(0.0) * 0.15
        } else {
            1.0
        };
        // 등신: 머리가 작아지는 만큼 다리와 팔이 길어져 한 막대로도 어울린다
        // 이미 길쭉한 체형은 조금만 더 는다 (만화처럼 늘어나지 않게)
        let room = (1.0 - (s.legs / s.head - 1.0) / 0.9).clamp(0.15, 1.0);
        let room = if a.amount(Field::Heads) > 0.0 {
            room
        } else {
            1.0
        };
        let tall = |lo, hi| k(Field::Heads, lo, hi * room);
        let legs = (s.legs * tall(0.13, 0.22) * k(Field::Legs, 0.13, 0.18)).clamp(0.62, 1.60);
        let head = (s.head * k(Field::HeadSize, 0.12, 0.11) / tall(0.07, 0.17)).clamp(0.66, 1.16);
        let girth = s.girth * k(Field::Build, 0.09, 0.12);
        // 살과 근육: 체형에 막대를 더한다
        let more = |base: f32, f, reach: f32| base + a.amount(f) * reach;
        let muscle = more(s.muscle, Field::Muscle, 0.6).clamp(-0.4, 1.7);
        let fat = more(s.fat, Field::Fat, 0.6).clamp(-0.4, 1.5);
        let belly = more(s.belly + fat * 0.35, Field::Belly, 0.6).clamp(-0.3, 1.6);
        // 대롱 같은 모델의 굵기를 다시 깎는다: 관절은 가늘게, 살은 그 사이에.
        // 살집이나 근육이 많은 몸일수록 덜 깎는다
        let carve = if a.get(Field::Figure) as usize == FIRST_BODY {
            0.0
        } else {
            (1.0 - 0.55 * fat.max(0.0) - 0.30 * muscle.max(0.0)).clamp(0.0, 1.0)
        };
        let cut = |girl: f32, boy: f32| {
            let v = if a.get(Field::Body) == 1 { boy } else { girl };
            1.0 + (v - 1.0) * carve
        };
        let hips = girth * k(Field::Waist, 0.09, 0.10) * (1.0 + 0.04 * muscle + 0.13 * fat);
        // 남자 몸은 여자 모델을 키운 것이라 허리와 골반의 굴곡을 따로 편다: 허리에서 다리까지 곧게 떨어진다
        let man = a.get(Field::Body) == 1;
        let man = |v: f32| if man { v } else { 1.0 };
        let pelvis = k(Field::Pelvis, 0.12, 0.13) * man(0.94);
        // 다리 관절은 골반보다 조금 안쪽에 둔다 (허벅지가 골반 밖으로 튀어나오지 않게)
        // 막대로 넓힌 만큼은 절반만 벌어진다 (가랑이에 틈이 나지 않게)
        let slid = k(Field::Pelvis, 0.12, 0.13) * k(Field::Waist, 0.09, 0.10);
        let joint = hips * pelvis / slid.sqrt() * if a.get(Field::Body) == 1 { 0.89 } else { 0.93 };
        let ribs = k(Field::Ribs, 0.09, 0.12);
        let torso = s.torso * tall(0.04, 0.05) * k(Field::Torso, 0.10, 0.13);
        let arms = s.arms * tall(0.06, 0.11) * k(Field::Arms, 0.10, 0.13);
        let neck = s.neck + a.amount(Field::Neck) * 0.016 + a.amount(Field::Heads).max(0.0) * 0.006;
        // 몸통 너비: 어깨와 몸집을 함께 (겹쳐도 지나치게 벌어지지 않게 조금 덜), 팔은 몸통이 넓어진 만큼 바깥으로 옮겨 간다
        let wide = s.shoulders * broad * k(Field::Shoulders, 0.10, 0.12) * cut(1.00, 1.20);
        let chest = Vec3::new(
            wide * girth.powf(0.75) * ribs.sqrt() * (1.0 + 0.05 * muscle + 0.05 * fat),
            torso,
            girth * ribs * (1.0 + 0.15 * muscle + 0.10 * fat),
        );
        let arm = girth * k(Field::ArmWidth, 0.20, 0.28) * (1.0 + 0.12 * muscle + 0.08 * fat);
        let leg = girth * k(Field::LegWidth, 0.12, 0.14) * (1.0 + 0.08 * muscle + 0.10 * fat);
        let (hand, foot) = (k(Field::Hands, 0.12, 0.14), k(Field::Feet, 0.10, 0.12));
        // 팔·다리에서 아래쪽 마디가 차지하는 몫 (위쪽이 그만큼 준다)
        let fore = k(Field::ForearmLength, 0.06, 0.06);
        let shin = k(Field::ShinLength, 0.05, 0.05);
        let limb = |wide, len| Vec3::new(wide, len, wide);
        let waist = |len| Vec3::new(hips * pelvis, len, hips);
        let hem = |len| {
            // 허벅지가 굵어진 만큼 자락도 품이 넉넉하다
            let full = 1.0 + 0.12 * muscle.max(0.0) + 0.05 * fat.max(0.0);
            let v = waist(len);
            Vec3::new(
                v.x * full * (1.0 + 0.05 * belly) * man(1.12 + 0.06 * muscle.max(0.0)),
                len,
                v.z * full * (1.0 + 0.10 * belly),
            )
        };
        // 손발은 팔다리 길이를 절반만 따라 커진다
        let end = |len: f32, size: f32| Vec3::splat((1.0 + (len - 1.0) * 0.5) * size);
        let scale = BONES.map(|b| match b {
            Bone::Hips => Vec3::new(joint, torso, hips),
            Bone::Chest | Bone::ShoulderL | Bone::ShoulderR => chest,
            Bone::Head | Bone::Hair => Vec3::splat(head),
            // 다리가 길어지면 치마도 같은 비율로 길어진다 (짧아 보이지 않게)
            Bone::Skirt => hem(legs.max(1.0)),
            Bone::ThighL | Bone::ThighR => limb(leg, legs * (2.0 - shin)),
            Bone::ShinL | Bone::ShinR => limb(leg, legs * shin),
            Bone::FootL | Bone::FootR => end(legs, foot),
            Bone::ArmL | Bone::ArmR => limb(arm, arms * REACH_OUT.0 * (2.0 - fore)),
            Bone::ForearmL | Bone::ForearmR => limb(arm, arms * REACH_OUT.1 * fore),
            Bone::HandL | Bone::HandR => end(arms, hand * (1.0 + 0.08 * muscle)),
        });
        let mut by_index = [Vec3::ONE; BONE_COUNT];
        for (b, v) in BONES.into_iter().zip(scale) {
            by_index[b.index()] = v;
        }
        // 긴치마 속 허벅지는 조금 가늘게: 달릴 때 천을 뚫고 나오지 않는다 (겉에서는 보이지 않는다)
        if a.get(Field::BottomLength) > 0 && crate::cloth::hem_of(a).is_some_and(|y| y < 0.45) {
            for b in [Bone::ThighL, Bone::ThighR] {
                let v = &mut by_index[b.index()];
                (v.x, v.z) = (v.x * 0.8, v.z * 0.8);
            }
        }
        // 허리는 어깨가 넓어진 만큼 따라 넓어지지 않는다: 어깨에서 허리로 좁아지는 몸이 된다
        let (hx, hz) = (hips * pelvis, hips);
        // 골반이 넓어지면 허벅지 위쪽도 함께 굵어져 가랑이가 벌어지지 않는다
        let thigh = k(Field::Thigh, 0.14, 0.18) * k(Field::Pelvis, 0.10, 0.11);
        let sculpt = {
            let (m, f, b) = (muscle, fat, belly);
            let both = |v: f32| [v, v, v];
            let near = |a: f32, b: f32, t: f32| a + (b - a) * t;
            // 몸통: 위에서 아래로 (너비, 앞, 뒤)
            let waist = girth.powf(0.75)
                * wide.max(0.01).powf(0.35)
                * k(Field::Waist, 0.11, 0.12)
                * man(1.07)
                * (0.94 + 0.24 * f + 0.12 * b)
                * cut(0.86, 0.90);
            let ribs = near(waist, chest.x, 0.6 - 0.28 * carve);
            let lift = a.amount(Field::WaistHeight);
            let (up, down) = (lift.max(0.0) * 0.6, (-lift).max(0.0) * 0.6);
            let front =
                chest.z * (0.98 + 0.08 * m) * k(Field::ChestDepth, 0.10, 0.12) * cut(0.93, 0.90);
            let back = chest.z * (1.0 + 0.10 * m) * k(Field::BackDepth, 0.10, 0.14);
            let gut = girth * (0.95 + 0.02 * m + 0.15 * f + 0.30 * b) * cut(0.88, 0.92);
            let loin = girth * (0.92 + 0.05 * m + 0.12 * f) * cut(0.88, 0.92);
            let seat = hz * k(Field::HipDepth, 0.08, 0.10);
            let neck =
                (0.97 + 0.30 * m + 0.14 * f) * k(Field::NeckWidth, 0.12, 0.25) * cut(0.88, 0.97);
            let torso = [
                both(neck),
                [
                    chest.x.powf(0.7),
                    near(neck, front, 0.6),
                    near(neck, back, 0.6),
                ],
                [chest.x, front, back],
                [chest.x * 0.98 * k(Field::Lats, 0.07, 0.11), front, back],
                [
                    near(ribs, waist, up),
                    near(front, gut, 0.4),
                    near(back, loin, 0.5),
                ],
                [waist, gut, loin],
                [
                    near(near(waist, hx, 0.6 - 0.22 * carve), waist, down)
                        * man(1.09 + 0.06 * m.max(0.0)),
                    near(gut, hz * (1.0 + 0.24 * b), 0.5),
                    near(loin, seat, 0.6),
                ],
                [
                    hx * (1.0 + 0.04 * f + 0.05 * b) * man(1.05 + 0.03 * m.max(0.0)),
                    hz * (1.0 + 0.16 * b),
                    seat,
                ],
                [hx, hz, seat],
            ]
            .map(|r| r.map(full));
            // 팔: 어깨 끝에서 손목으로
            let ball =
                (1.03 + 0.15 * m + 0.05 * f) * k(Field::Deltoid, 0.14, 0.22) * cut(0.95, 1.02);
            let upper =
                (1.0 + 0.15 * m + 0.11 * f) * k(Field::UpperArm, 0.32, 0.55) * cut(0.90, 0.97);
            let elbow =
                (0.95 + 0.02 * m + 0.05 * f) * k(Field::Elbow, 0.16, 0.20) * cut(0.86, 0.91);
            let fore =
                (1.04 + 0.12 * m + 0.05 * f) * k(Field::ForearmWidth, 0.32, 0.55) * cut(0.92, 0.98);
            let wrist =
                (0.93 + 0.03 * m + 0.04 * f) * k(Field::WristWidth, 0.18, 0.26) * cut(0.82, 0.88);
            // 줄이는 쪽은 완만하게: 살과 근육이 없어도 뼈의 굵기는 남는다
            let less = |v: f32| if v < 0.0 { v * 0.4 } else { v };
            let bulk = 0.35 * m + less(a.amount(Field::ArmMuscle));
            let sag = 0.35 * f.max(0.0) + less(a.amount(Field::ArmFat));
            let curve = 0.30 * m + less(a.amount(Field::ForearmShape));
            // 위아래가 굵어지면 팔꿈치도 조금 따라간다 (그 자리만 잘록하지 않게)
            let bend =
                (k(Field::UpperArm, 0.32, 0.55) * k(Field::ForearmWidth, 0.32, 0.55)).powf(0.34);
            let arms = [
                both(ball),
                [
                    ball * (1.0 + 0.04 * sag),
                    ball * (1.0 + 0.03 * bulk),
                    ball * (1.0 + 0.04 * bulk + 0.06 * sag),
                ],
                // 알통은 앞으로, 뒤쪽 근육은 뒤로 솟고, 살은 뒤쪽 아래로 처진다
                [
                    upper * (1.0 + 0.16 * bulk + 0.28 * sag),
                    upper * (1.0 + 0.46 * bulk + 0.14 * sag),
                    upper * (1.0 + 0.30 * bulk + 0.52 * sag),
                ],
                both(elbow * bend * (1.0 - 0.03 * curve + 0.06 * sag)),
                // 아래팔 살은 팔꿈치 바로 아래 바깥쪽에 모인다
                [
                    fore * (1.0 + 0.34 * curve),
                    fore * (1.0 + 0.24 * curve),
                    fore * (1.0 + 0.30 * curve),
                ],
                both(near(fore, wrist, 0.55) * (1.0 - 0.02 * curve)),
                both(wrist * (1.0 - 0.08 * curve)),
                both(1.0),
            ];
            let arms = eased(arms);
            // 다리: 골반에서 발목으로. 종아리 살은 뒤로 붙는다
            let thigh = ((0.97 + 0.02 * m + 0.07 * f)
                * thigh
                * man(0.96 - 0.09 * m.max(0.0) - 0.05 * f.max(0.0)))
            .min(1.30);
            let knee = (0.89 + 0.03 * m + 0.06 * f) * k(Field::Knee, 0.10, 0.12) * cut(0.88, 0.92);
            let calf = (1.03 + 0.15 * m + 0.09 * f) * k(Field::Calf, 0.14, 0.20) * cut(0.96, 0.98);
            let ankle =
                (0.82 + 0.02 * m + 0.05 * f) * k(Field::Ankle, 0.10, 0.14) * cut(0.84, 0.90);
            let muscle_of = |v: f32| [v, near(v, 1.0, 0.4), v * 1.04];
            let legs = [
                both(near(thigh, k(Field::Pelvis, 0.12, 0.13), 0.25)),
                both(thigh),
                both(near(thigh, knee, 0.55)),
                both(knee),
                muscle_of(calf),
                muscle_of(near(calf, ankle, 0.5)),
                both(near(calf, ankle, 0.9)),
                both(ankle),
            ];
            Sculpt {
                // 어깨 근육이 크면 어깨 끝이 올라가 각이 선다
                slope: -0.001 + 0.006 * m.max(0.0) + a.amount(Field::ShoulderSlope) * 0.016,
                traps: 0.010 * m.max(0.0) + a.amount(Field::Traps) * 0.012,
                chest: (chest.x, chest.z),
                hips: (joint, hz),
                head,
                torso,
                arms,
                legs,
            }
        };
        let mut figure = Self {
            plain: neck == 0.0 && by_index.iter().all(|v| *v == Vec3::ONE),
            sculpt,
            posture: a.amount(Field::Posture),
            splay: (0.0, 0.0),
            scale: by_index,
            neck,
            height: s.height * k(Field::Height, 0.10, 0.12),
        };
        figure.splay = figure.hang(a.get(Field::Body));
        figure
    }

    /// 힘을 빼고 늘어뜨린 팔의 각도: 팔꿈치는 옆구리에, 손은 골반 옆에 살짝 닿을 만큼만 벌린다.
    /// 어깨가 넓고 허리가 좁으면 곧게 떨어지고, 허리와 골반이 넓으면 그만큼 비켜난다
    fn hang(&self, body: u8) -> (f32, f32) {
        let rest = standing(body);
        let k = if body == 1 { 1.07 } else { 1.0 };
        let now = self.pivots(&rest);
        let [arm, elbow, hand] = [Bone::ArmL, Bone::ForearmL, Bone::HandL].map(|b| now[b.index()]);
        let thick = self.scale[Bone::ArmL.index()].x;
        // 팔꿈치 높이의 옆구리, 손목 높이의 골반 (기본 몸의 반 너비에 배율을 곱한다)
        let flank = 0.100 * k * self.sculpt.torso[4][0];
        let hip = 0.120 * k * self.scale[Bone::Skirt.index()].x;
        let elbow_at = flank + 0.036 * k * thick * self.sculpt.arms[3][0];
        let hand_at = hip + 0.036 * k * thick.sqrt();
        let tilt = |v: Vec3| (v.x / -v.y).atan();
        let (upper, fore) = (elbow - arm, hand - elbow);
        let out = |gap: f32, v: Vec3| (gap / v.length()).clamp(-0.9, 0.9).asin();
        let up = out(elbow_at - arm.x, upper).clamp(0.06, 0.34);
        let reach = arm.x + upper.length() * up.sin();
        // 아래팔은 위팔보다 더 벌어지지 않고, 안으로도 조금만 굽는다
        let low = out(hand_at - reach, fore).clamp(up - 0.22, up + 0.04);
        // 선 자세가 이미 모은 만큼(skeleton.rs의 idle_stance)은 뺀다
        let turn = up - tilt(upper) + 0.02;
        (turn, low - tilt(fore) + 0.035 - turn)
    }

    /// 뼈마다 늘이고 줄이는 배율
    pub fn scales(&self) -> &[Vec3; BONE_COUNT] {
        &self.scale
    }

    /// 다리 굵기 배율
    pub fn girth(&self) -> f32 {
        self.scale[Bone::ShinL.index()].x * self.sculpt.legs[1][0].powf(0.6)
    }

    /// 이 체형의 관절 자리
    pub fn pivots(&self, rest: &Pivots) -> Pivots {
        if self.plain {
            return *rest;
        }
        let mut out = *rest;
        for b in BONES {
            let Some(p) = b.parent() else { continue };
            let (i, p) = (b.index(), p.index());
            out[i] = out[p] + times(self.scale[p], rest[i] - rest[p]);
            if b == Bone::Head {
                out[i].y += self.neck;
            }
        }
        // 발바닥이 땅에 닿도록 온몸을 올리고 내린다
        let foot = Bone::FootL.index();
        let up = Vec3::Y * (rest[foot].y * self.scale[foot].y - out[foot].y);
        out.map(|v| v + up)
    }

    /// 새 관절 자리로 움직인 뼈 변환을, 원래 모델의 정점에 쓸 수 있게 바꾼다
    pub fn reshape(&self, bones: &mut [Mat4; BONE_COUNT], rest: &Pivots, now: &Pivots) {
        if self.plain {
            return;
        }
        for i in 0..BONE_COUNT {
            bones[i] = bones[i]
                * Mat4::from_translation(now[i])
                * Mat4::from_scale(self.scale[i])
                * Mat4::from_translation(-rest[i]);
        }
    }

    /// 기본 몸에서 높이 y였던 곳의 높이 (키까지 친 값)
    pub fn level(&self, rest: &Pivots, y: f32) -> f32 {
        let now = self.pivots(rest);
        let on = [Bone::Head, Bone::Chest, Bone::ThighL, Bone::ShinL]
            .into_iter()
            .find(|b| y >= rest[b.index()].y)
            .unwrap_or(Bone::FootL)
            .index();
        (now[on].y + (y - rest[on].y) * self.scale[on].y) * self.height
    }
}

/// 팔 막대를 모두 끝까지 밀어도 어느 자리도 실처럼 가늘거나 공처럼 부풀지 않고, 이웃한 높이와 이어진다
fn eased(mut rings: [[f32; 3]; 8]) -> [[f32; 3]; 8] {
    const FROM: f32 = 1.6;
    const MORE: f32 = 0.5;
    const STEP: f32 = 1.6;
    let last = rings.len() - 1;
    for v in rings[..last].iter_mut().flatten() {
        if *v > FROM {
            *v = FROM + MORE * (1.0 - (-(*v - FROM) / MORE).exp());
        }
        *v = v.max(0.52);
    }
    // 위로 한 번, 아래로 한 번: 이웃보다 너무 굵은 곳을 누른다
    for i in (0..last).rev().chain(1..last) {
        for c in 0..3 {
            let near = [i.saturating_sub(1), (i + 1).min(last)].map(|n| rings[n][c]);
            rings[i][c] = rings[i][c].min(near[0].min(near[1]) * STEP);
        }
    }
    rings
}

/// 막대를 모두 끝까지 밀어도 몸통이 끝없이 부풀지 않게, 두 배부터는 점점 덜 는다
fn full(v: f32) -> f32 {
    const FROM: f32 = 2.0;
    const MORE: f32 = 0.55;
    if v <= FROM {
        return v;
    }
    FROM + MORE * (1.0 - (-(v - FROM) / MORE).exp())
}

fn times(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z)
}

/// girl_a의 관절 높이 (모델 없이 카메라 높이를 정할 때). boy_a는 온몸이 1.07배다
pub fn standing(body: u8) -> Pivots {
    let mut p = crate::skeleton::default_pivots();
    let k = if body == 1 { 1.07 } else { 1.0 };
    for (b, x, y) in [
        (Bone::Hips, 0.0, 0.76),
        (Bone::Chest, 0.0, 0.88),
        (Bone::Skirt, 0.0, 0.88),
        (Bone::Head, 0.0, 1.17),
        (Bone::Hair, 0.0, 1.431),
        (Bone::ShoulderL, 0.03, 1.115),
        (Bone::ShoulderR, -0.03, 1.115),
        (Bone::ArmL, 0.119, 1.094),
        (Bone::ArmR, -0.119, 1.094),
        (Bone::ForearmL, 0.141, 0.975),
        (Bone::ForearmR, -0.141, 0.975),
        (Bone::HandL, 0.169, 0.824),
        (Bone::HandR, -0.169, 0.824),
        (Bone::ThighL, 0.074, 0.72),
        (Bone::ThighR, -0.074, 0.72),
        (Bone::ShinL, 0.062, 0.449),
        (Bone::ShinR, -0.062, 0.449),
        (Bone::FootL, 0.052, 0.073),
        (Bone::FootR, -0.052, 0.073),
    ] {
        p[b.index()] = Vec3::new(x * k, y * k, 0.0);
    }
    p
}

/// 기본 여자 몸에서 높이 y인 곳이 이 사람에게는 어느 높이인지
pub fn level(a: &Avatar, y: f32) -> f32 {
    let body = a.get(Field::Body);
    let rest = standing(body);
    Figure::of(a).level(&rest, if body == 1 { y * 1.07 } else { y })
}

/// 몇 등신인지: 키를 머리 길이(정수리에서 턱까지)로 나눈 값
pub fn heads(a: &Avatar) -> f32 {
    let top = level(a, 1.50);
    top / (top - level(a, 1.20))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Avatar> {
        let mut out = Vec::new();
        for body in 0..2 {
            for figure in 0..SHAPES.len() as u8 {
                for f in Field::ALL.into_iter().filter(|f| f.slides()) {
                    for n in [0, 7, 13, 14, 15, 90, 115] {
                        out.push(
                            Avatar::default()
                                .with(Field::Body, body)
                                .with(Field::Figure, figure)
                                .with(f, n),
                        );
                    }
                }
            }
        }
        out
    }

    /// 이웃한 뼈는 관절에서 만나고 (살이 끊기지 않는다), 발은 땅에 있다
    #[test]
    fn joints_stay_together_and_feet_stay_down() {
        for a in all() {
            let rest = standing(a.get(Field::Body));
            let fig = Figure::of(&a);
            let now = fig.pivots(&rest);
            let mut bones = now.map(|p| Mat4::from_translation(p) * Mat4::from_translation(-p));
            fig.reshape(&mut bones, &rest, &now);
            for b in BONES {
                let Some(p) = b.parent() else { continue };
                let joint = rest[b.index()];
                let gap = bones[b.index()].transform_point(joint)
                    - bones[p.index()].transform_point(joint);
                let neck = if b == Bone::Head { fig.neck } else { 0.0 };
                assert!((gap - Vec3::Y * neck).length() < 1e-4, "{a:?} {b:?}");
            }
            for f in [Bone::FootL, Bone::FootR] {
                let sole = Vec3::new(rest[f.index()].x, 0.0, 0.0);
                let y = bones[f.index()].transform_point(sole).y;
                assert!(y.abs() < 1e-4, "{a:?} 발바닥 {y}");
            }
        }
    }

    /// 처음 몸은 모델 그대로, 기본과 늘씬한 체형은 여섯 등신이 넘는다
    #[test]
    fn plain_is_untouched_and_tall_has_long_proportions() {
        let rest = standing(0);
        // 처음 몸은 팔만 길어지고 나머지 관절의 높이는 모델 그대로다
        let first = Avatar::default().with(Field::Figure, FIRST_BODY as u8);
        let now = Figure::of(&first).pivots(&rest);
        for b in BONES {
            let arm = matches!(
                b,
                Bone::ForearmL | Bone::ForearmR | Bone::HandL | Bone::HandR
            );
            let d = now[b.index()] - rest[b.index()];
            assert_eq!(Vec3::new(0.0, d.y, d.z).length() > 1e-4, arm, "{b:?} {d:?}");
            assert!(
                arm || d.x.abs() < 0.006,
                "다리는 살짝 안쪽으로만 {b:?} {d:?}"
            );
        }
        // 손목은 어느 체형에서나 다리가 갈라지는 높이 가까이 온다
        for a in (0..SHAPES.len() as u8).map(|n| Avatar::default().with(Field::Figure, n)) {
            let now = Figure::of(&a).pivots(&rest);
            let [hand, thigh, shin] =
                [Bone::HandL, Bone::ThighL, Bone::ShinL].map(|b| now[b.index()].y);
            let down = (thigh - hand) / (thigh - shin);
            assert!((-0.40..0.25).contains(&down), "{a:?} {down}");
        }
        let heads = |a: Avatar| super::heads(&a);
        let tall = Avatar::default().with(Field::Figure, 3);
        assert!(heads(first) < 5.2);
        let plain = heads(Avatar::default());
        assert!((6.0..6.8).contains(&plain), "{plain}");
        assert!(heads(tall) > 6.0, "{}", heads(tall));
        let taller = Avatar::default().with(Field::Figure, 11);
        assert!(heads(taller) > 6.8, "{}", heads(taller));
        // 등신 막대는 어느 체형에서나 한쪽으로만 는다
        for figure in 0..SHAPES.len() as u8 {
            let at = |p| {
                let n = terrive_shared::avatar::at_percent(p);
                heads(
                    Avatar::default()
                        .with(Field::Figure, figure)
                        .with(Field::Heads, n),
                )
            };
            let all = [-50, -25, 0, 25, 50].map(at);
            assert!(all.windows(2).all(|w| w[1] > w[0]), "{figure} {all:?}");
        }
        // 모두 끝까지 밀어도 사람의 비율을 크게 벗어나지 않는다
        for figure in 0..SHAPES.len() as u8 {
            let long = [Field::Heads, Field::Legs, Field::Torso, Field::Neck];
            let a = long
                .iter()
                .fold(Avatar::default().with(Field::Figure, figure), |a, f| {
                    a.with(*f, terrive_shared::avatar::at_percent(50))
                });
            assert!(heads(a) < 9.5, "{figure} {}", heads(a));
        }
        let most = Avatar::default().with(Field::Heads, terrive_shared::avatar::at_percent(50));
        assert!(heads(most) > 6.2, "{}", heads(most));
        assert_eq!(
            SHAPES.len(),
            Avatar::default().choices(Field::Figure).len(),
            "체형 이름과 비율의 수"
        );
        let plain = Figure::of(&first);
        assert!(plain.splay.0.abs() < 0.08);
    }
}
