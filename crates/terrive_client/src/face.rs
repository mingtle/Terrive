//! 얼굴 조절: 눈·눈썹·입·코·턱·볼에 가상의 뼈를 하나씩 두고 막대로 고른 만큼 움직인다.
//!
//! 메시는 그대로 두고 뼈대 팔레트 뒤에 뼈를 덧붙인다 (모델 정점의 무게는 재단사가 정한다).
//! 막대가 모두 가운데면 모든 뼈가 머리뼈와 같아서 원래 얼굴 그대로다.
//! 머리카락 길이, 날개짓, 꼬리 흔들기도 같은 방법으로 움직인다.

use terrive_math::{Mat4, Vec3};
use terrive_render::SkinWeights;
use terrive_shared::avatar::{Avatar, Field};

use crate::skeleton::{BONE_COUNT, Bone};

/// 뼈대 뒤에 덧붙이는 뼈
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extra {
    /// 눈은 귀퉁이마다 하나씩 넷: 앞머리 위, 눈꼬리 위, 앞머리 아래, 눈꼬리 아래
    EyeL = 0,
    EyeR = 4,
    BrowL = 8,
    BrowR,
    Mouth,
    Nose,
    Jaw,
    Chin,
    CheekL,
    CheekR,
    /// 귀밑 아래로 늘어진 머리 (길이 조절): 머리뼈·머리카락 뼈를 따르는 것
    HeadLong,
    HairLong,
    WingL,
    WingR,
    Tail,
    TailTip,
}

pub const EXTRA_COUNT: usize = 22;

impl Extra {
    /// 팔레트 안의 자리
    pub const fn joint(self) -> u8 {
        BONE_COUNT as u8 + self as u8
    }
}

/// 얼굴과 몸에서 뼈를 둘 자리 (모델 좌표, 왼쪽 = +x)
#[derive(Debug, Clone, Copy, Default)]
pub struct Marks {
    pub eye: Vec3,
    /// 눈이 바라보는 쪽
    pub eye_normal: Vec3,
    pub brow: Vec3,
    pub mouth: Vec3,
    pub nose: Vec3,
    pub cheek: Vec3,
    /// 이 높이 아래의 머리카락이 길어지고 짧아진다
    pub hair_y: f32,
    pub wing: Vec3,
    pub tail: Vec3,
    pub tail_tip: Vec3,
}

impl Marks {
    pub fn scaled(self, k: f32) -> Self {
        Self {
            eye: self.eye * k,
            eye_normal: self.eye_normal,
            brow: self.brow * k,
            mouth: self.mouth * k,
            nose: self.nose * k,
            cheek: self.cheek * k,
            hair_y: self.hair_y * k,
            wing: self.wing * k,
            tail: self.tail * k,
            tail_tip: self.tail_tip * k,
        }
    }
}

pub fn smooth(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 살갗 한 점이 따르는 뼈: 턱 끝, 볼, 턱선, 코, 나머지는 머리
pub fn skin_weights(p: Vec3, m: &Marks) -> SkinWeights {
    let near = |c: Vec3, r: f32| {
        let d = (p - c).length() / r;
        (1.0 - d * d).max(0.0).powi(2)
    };
    let front = smooth(-0.06, 0.02, p.z);
    let chin = smooth(m.mouth.y - 0.002, m.mouth.y - 0.02, p.y) * smooth(0.0, 0.05, p.z);
    let side = if p.x > 0.0 { m.cheek.x } else { -m.cheek.x };
    let cheek = near(Vec3::new(side, m.cheek.y, m.cheek.z), 0.05) * 0.7 * (1.0 - chin);
    let nose = near(m.nose, 0.02) * (1.0 - chin - cheek).max(0.0);
    let left = (1.0 - chin - cheek - nose).max(0.0);
    let jaw = smooth(m.eye.y - 0.015, m.mouth.y, p.y) * front * left;
    let cheek_bone = if p.x > 0.0 {
        Extra::CheekL
    } else {
        Extra::CheekR
    };
    SkinWeights::from_pairs(&[
        (Extra::Chin.joint(), chin),
        (cheek_bone.joint(), cheek),
        (Extra::Nose.joint(), nose),
        (Extra::Jaw.joint(), jaw),
        (Bone::Head.index() as u8, left - jaw),
    ])
}

/// 눈 그림 한 점이 따르는 뼈: 네 귀퉁이의 가까운 정도로 나눈다 (모양이 매끈하게 휜다)
pub fn eye_weights(p: Vec3, m: &Marks) -> SkinWeights {
    let k = m.eye.y / 1.30;
    let (side, first) = if p.x > 0.0 {
        (1.0, Extra::EyeL)
    } else {
        (-1.0, Extra::EyeR)
    };
    // 눈은 얼굴을 따라 비스듬히 놓여 있다: 살갗을 따라 잰 가로 자리
    let (dx, dz) = (p.x * side - m.eye.x, p.z - m.eye.z);
    let across = dx * m.eye_normal.z - dz * m.eye_normal.x;
    let out = (0.5 + across / (0.056 * k)).clamp(0.0, 1.0);
    let up = smooth(-0.007 * k, 0.007 * k, p.y - m.eye.y);
    let j = first.joint();
    SkinWeights::from_pairs(&[
        (j, up * (1.0 - out)),
        (j + 1, up * out),
        (j + 2, (1.0 - up) * (1.0 - out)),
        (j + 3, (1.0 - up) * out),
    ])
}

/// 눈매: 크기와 네 귀퉁이를 얼마나 바꾸는지 (막대의 끝이 1)
#[derive(Debug, Clone, Copy, Default)]
struct Lids {
    wide: f32,
    tall: f32,
    tilt: f32,
    outer: f32,
    inner: f32,
    top: f32,
    bottom: f32,
}

fn lids(part: &str) -> Lids {
    let l = |wide, tall, tilt, outer, inner, top, bottom| Lids {
        wide,
        tall,
        tilt,
        outer,
        inner,
        top,
        bottom,
    };
    match part {
        "round" => l(-0.05, 0.10, 0.0, -0.1, 0.2, 0.4, 0.5),
        "big" => l(0.11, 0.06, 0.0, 0.0, 0.0, 0.3, 0.2),
        "puppy" => l(0.03, 0.02, -0.3, -0.9, 0.5, 0.2, 0.3),
        "cat" => l(0.03, 0.0, 0.4, 0.8, -0.5, 0.2, -0.2),
        "almond" => l(0.07, -0.10, 0.25, 0.3, -0.2, 0.0, -0.3),
        "crescent" => l(0.04, -0.05, 0.0, -0.3, -0.3, 0.5, -1.2),
        "fox" => l(0.09, -0.16, 0.6, 0.9, -0.6, -0.2, -0.3),
        "lazy" => l(0.03, 0.0, -0.1, -0.4, 0.1, -1.1, 0.2),
        "slim" => l(0.05, -0.20, 0.1, 0.1, 0.0, -0.3, -0.3),
        "calm" => l(0.05, -0.12, -0.1, -0.2, -0.1, -0.6, 0.0),
        "sharp" => l(0.06, -0.18, 0.4, 0.6, -0.7, -0.6, -0.2),
        "fierce" => l(0.07, -0.22, 0.6, 1.0, -1.0, -0.9, 0.1),
        _ => Lids::default(),
    }
}

/// 막대가 -1이면 lo만큼 줄고 1이면 hi만큼 느는 배율
pub fn stretch(amount: f32, lo: f32, hi: f32) -> f32 {
    1.0 + amount * if amount > 0.0 { hi } else { lo }
}

fn scale(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_scale(Vec3::new(x, y, z))
}

/// 덧붙이는 뼈들의 변환. `flap`: 날개짓 세기 (0 가만히 ~ 1 날 때)
pub fn matrices(
    a: &Avatar,
    m: &Marks,
    bones: &[Mat4; BONE_COUNT],
    clock: f32,
    flap: f32,
    swing: &crate::cloth::TailSwing,
) -> [Mat4; EXTRA_COUNT] {
    let v = |f| a.amount(f);
    let head = bones[Bone::Head.index()];
    // 나이 인상: 어른은 눈이 작고 가늘며, 얼굴이 길고 볼이 홀쭉하고, 코와 눈썹이 또렷하다
    let age = v(Field::Age);
    let grown = age.max(0.0);
    let jaw_k = stretch(v(Field::FaceWidth), 0.13, 0.11) * stretch(age, -0.02, -0.05);
    // 눈 아래를 길고 짧게 (눈높이가 기준)
    let long_k =
        (stretch(v(Field::FaceLength), 0.10, 0.13) * stretch(age, 0.04, 0.13)).clamp(0.88, 1.18);
    let drop = |y: f32| Vec3::Y * ((long_k - 1.0) * (y - m.eye.y));
    let jaw = Mat4::from_translation(Vec3::Y * m.eye.y)
        * scale(jaw_k, long_k, 1.0)
        * Mat4::from_translation(Vec3::Y * -m.eye.y);
    let chin_k = stretch(v(Field::JawWidth), 0.16, 0.20);
    let lid = lids(a.part(Field::EyeShape));
    let wide =
        stretch(v(Field::EyeSize), 0.14, 0.16) * stretch(age, -0.04, -0.12) * (1.0 + lid.wide);
    let tall = wide
        * stretch(v(Field::EyeHeight), 0.24, 0.16)
        * stretch(age, -0.03, -0.17)
        * (1.0 + lid.tall);
    // 살갗을 따라 옆·위로 옮기고, 커진 만큼 살짝 띄운다
    let on_face = |c: Vec3, side: f32, right: f32, up: f32, turn: f32, sx: f32, sy: f32| {
        let n = m.eye_normal;
        let yaw = n.x.atan2(n.z) * side;
        let lift = 0.0012 * ((sx - 1.0).max(0.0) * 8.0 + right.abs() * 150.0).min(2.0);
        let c = Vec3::new(c.x * side, c.y, c.z);
        head * Mat4::from_translation(c)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_translation(Vec3::new(right * side, up, lift))
            * Mat4::from_rotation_z(turn * side)
            * scale(sx, sy, 1.0)
            * Mat4::from_rotation_y(-yaw)
            * Mat4::from_translation(-c)
    };
    let gap = v(Field::EyeGap) * 0.0055;
    let level = v(Field::EyeLevel) * 0.007;
    // 귀퉁이마다 꺼풀을 여닫고, 앞머리와 눈꼬리를 올리고 내린다
    let k = m.eye.y / 1.30;
    let outer = (v(Field::EyeOuter) + lid.outer).clamp(-1.6, 1.6) * 0.0066 * k;
    let inner = (v(Field::EyeInner) + lid.inner).clamp(-1.6, 1.6) * 0.0046 * k;
    let top = 1.0 + (v(Field::LidTop) * 0.24 + lid.top * 0.30).clamp(-0.50, 0.38);
    let bottom = 1.0 + (v(Field::LidBottom) * 0.26 + lid.bottom * 0.30).clamp(-0.50, 0.40);
    let turn = v(Field::EyeTilt) * 0.17 + lid.tilt * 0.12;
    let eye = |s: f32, corner: usize| {
        let lift = if corner % 2 == 1 { outer } else { inner };
        let open = if corner < 2 { top } else { bottom };
        on_face(m.eye, s, gap, level + lift, turn, wide, tall * open)
    };
    let brow_up = level + (tall - 1.0) * 0.02 + v(Field::BrowLevel) * 0.008;
    let brow_gap = gap + v(Field::BrowGap) * 0.005;
    let brow = |s| {
        on_face(
            m.brow,
            s,
            brow_gap,
            brow_up,
            v(Field::BrowTilt) * 0.24,
            stretch(v(Field::BrowLength), 0.18, 0.18),
            stretch(v(Field::BrowThick), 0.4, 0.8) * (1.0 + 0.2 * grown),
        )
    };
    let mouth_w = v(Field::MouthWidth) + 0.3 * grown;
    let mouth =
        head * Mat4::from_translation(
            m.mouth + drop(m.mouth.y) + Vec3::Y * v(Field::MouthLevel) * 0.006,
        ) * scale(
            1.0 + mouth_w * 0.4,
            (1.0 + mouth_w * 0.18) * stretch(v(Field::MouthHeight), 0.3, 0.35),
            1.0,
        ) * Mat4::from_translation(-m.mouth);
    let nose_v = v(Field::NoseLevel);
    let nose =
        head * Mat4::from_translation(
            m.nose
                + drop(m.nose.y)
                + Vec3::new(
                    0.0,
                    nose_v * 0.006,
                    v(Field::NoseBridge) * 0.005 + 0.002 * grown,
                ),
        ) * Mat4::from_scale(Vec3::splat(stretch(v(Field::NoseSize), 0.12, 0.12)))
            * Mat4::from_translation(-m.nose);
    let cheek = |s: f32| {
        let out = Vec3::new(0.7 * s, -0.15, 0.7) * ((v(Field::Cheek) - 0.3 * grown) * 0.009);
        head * Mat4::from_translation(out + drop(m.cheek.y))
            * scale(1.0 + (jaw_k - 1.0) * 0.6, 1.0, 1.0)
    };
    let long = Mat4::from_translation(Vec3::Y * m.hair_y)
        * scale(1.0, stretch(v(Field::HairLength), 0.45, 0.75), 1.0)
        * Mat4::from_translation(Vec3::Y * -m.hair_y);
    let chest = bones[Bone::Chest.index()];
    let beat = (clock * (2.2 + flap * 9.0)).sin() * (0.1 + flap * 0.35);
    let wing = |s: f32| {
        let p = Vec3::new(m.wing.x * s, m.wing.y, m.wing.z);
        chest
            * Mat4::from_translation(p)
            * Mat4::from_rotation_y(beat * s)
            * Mat4::from_translation(-p)
    };
    let hips = bones[Bone::Hips.index()];
    let [tail, tail_tip] = swing.bones(hips, m.tail, m.tail_tip);
    [
        eye(1.0, 0),
        eye(1.0, 1),
        eye(1.0, 2),
        eye(1.0, 3),
        eye(-1.0, 0),
        eye(-1.0, 1),
        eye(-1.0, 2),
        eye(-1.0, 3),
        brow(1.0),
        brow(-1.0),
        mouth,
        nose,
        head * jaw,
        head * Mat4::from_translation(Vec3::Y * (v(Field::Chin) * -0.009))
            * jaw
            * scale(chin_k, 1.0, 1.0),
        cheek(1.0),
        cheek(-1.0),
        head * long,
        bones[Bone::Hair.index()] * long,
        wing(1.0),
        wing(-1.0),
        tail,
        tail_tip,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks() -> Marks {
        Marks {
            eye: Vec3::new(0.053, 1.30, 0.09),
            eye_normal: Vec3::new(0.45, 0.0, 0.89),
            brow: Vec3::new(0.05, 1.345, 0.1),
            mouth: Vec3::new(0.0, 1.22, 0.105),
            nose: Vec3::new(0.0, 1.27, 0.12),
            cheek: Vec3::new(0.06, 1.255, 0.085),
            hair_y: 1.28,
            ..Default::default()
        }
    }

    /// 막대가 모두 가운데면 얼굴은 한 점도 움직이지 않는다 (기본 얼굴을 지킨다)
    #[test]
    fn the_default_face_is_untouched() {
        let bones = [Mat4::IDENTITY; BONE_COUNT];
        let all = matrices(
            &Avatar::default(),
            &marks(),
            &bones,
            0.0,
            0.0,
            &Default::default(),
        );
        for (i, m) in all.iter().enumerate().take(Extra::HairLong as usize + 1) {
            for p in [Vec3::new(0.05, 1.3, 0.1), Vec3::new(-0.03, 1.1, 0.02)] {
                assert!((m.transform_point(p) - p).length() < 1e-5, "{i}");
            }
        }
    }

    /// 막대를 끝까지 밀어도 몇 밀리미터 안에서 움직이고, 좌우가 거울처럼 같다
    #[test]
    fn sliders_move_a_little_and_mirror() {
        let bones = [Mat4::IDENTITY; BONE_COUNT];
        let m = marks();
        for f in Field::ALL.into_iter().filter(|f| f.slides()) {
            for n in [13, 14] {
                let a = Avatar::default().with(f, n);
                let all = matrices(&a, &m, &bones, 0.0, 0.0, &Default::default());
                let at = |e: Extra, p: Vec3| all[e as usize].transform_point(p);
                for (l, r, p) in [
                    (Extra::EyeL, Extra::EyeR, m.eye + Vec3::X * 0.02),
                    (Extra::BrowL, Extra::BrowR, m.brow),
                    (Extra::CheekL, Extra::CheekR, m.cheek),
                ] {
                    let q = at(l, p);
                    let w = at(r, Vec3::new(-p.x, p.y, p.z));
                    assert!((q - p).length() < 0.012, "{f:?} {l:?}");
                    assert!((q - Vec3::new(-w.x, w.y, w.z)).length() < 1e-5, "{f:?}");
                }
            }
        }
    }

    /// 눈매마다 다른 모양이고 좌우가 거울처럼 같으며, 귀퉁이 뼈의 무게는 늘 1이다
    #[test]
    fn eye_shapes_are_different_and_mirrored() {
        let bones = [Mat4::IDENTITY; BONE_COUNT];
        let m = marks();
        let mut seen: Vec<Vec<Vec3>> = Vec::new();
        for n in 0..Avatar::DEFAULT.count(Field::EyeShape) {
            let a = Avatar::default().with(Field::EyeShape, n);
            let all = matrices(&a, &m, &bones, 0.0, 0.0, &Default::default());
            let put = |p: Vec3| {
                let w = eye_weights(p, &m);
                assert!((w.weights.iter().sum::<f32>() - 1.0).abs() < 1e-4);
                (0..4).fold(Vec3::ZERO, |sum, i| {
                    let bone = w.joints[i] as usize;
                    if w.weights[i] == 0.0 {
                        return sum;
                    }
                    sum + all[bone - BONE_COUNT].transform_point(p) * w.weights[i]
                })
            };
            let spots: Vec<Vec3> = [(0.024, 0.004), (-0.022, -0.003), (0.0, 0.02), (0.0, -0.02)]
                .map(|(x, y)| {
                    let p = m.eye + Vec3::new(x, y, 0.0);
                    let (q, w) = (put(p), put(Vec3::new(-p.x, p.y, p.z)));
                    assert!((q - Vec3::new(-w.x, w.y, w.z)).length() < 1e-5, "{n}");
                    assert!((q - p).length() < 0.016, "{n}");
                    q
                })
                .into();
            for (k, other) in seen.iter().enumerate() {
                let off: f32 = spots
                    .iter()
                    .zip(other)
                    .map(|(a, b)| (*a - *b).length())
                    .sum();
                assert!(off > 0.0015, "눈매 {k}와 {n}이 거의 같다");
            }
            seen.push(spots);
        }
    }

    #[test]
    fn weights_always_add_up() {
        let m = marks();
        for i in 0..400 {
            let t = i as f32 / 400.0;
            let p = Vec3::new(
                (t * 37.0).sin() * 0.13,
                1.18 + t * 0.3,
                (t * 53.0).cos() * 0.12,
            );
            let w = skin_weights(p, &m);
            assert!((w.weights.iter().sum::<f32>() - 1.0).abs() < 1e-4, "{p:?}");
        }
    }
}
