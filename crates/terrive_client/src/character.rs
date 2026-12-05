//! 사람 캐릭터 그리기.
//!
//! Blender 캐릭터 모델이 있으면 뼈대(skeleton.rs)의 모션으로 부위를 움직여 그린다.
//! 모델이 없으면 기본 도형으로 조립한 2등신 캐릭터를 그린다.

use terrive_math::{Mat4, Vec3};
use terrive_render::{Draw, DrawList, Rgb, Skin};
use terrive_shared::components::{Motion, Pose, Transform};
use terrive_shared::map::SEAT_HEIGHT;

use crate::Meshes;
use crate::components::{Accessory, CharacterLook, WalkAnim};
use crate::models::{CharacterRig, Feature, HandShape, Paint, Tint};
use crate::skeleton::{self, Blend, Bone, Drive};

const EYE: Rgb = [0.08, 0.06, 0.10];
const ROD: Rgb = [0.55, 0.36, 0.20];
const LINE: Rgb = [0.92, 0.92, 0.95];
const BOBBER: Rgb = [0.95, 0.25, 0.25];
/// 낚싯대 길이와 들어 올린 각도
const ROD_LENGTH: f32 = 2.4;
const ROD_ANGLE: f32 = 0.6;
const SHADOW_BLOB: Rgb = [0.20, 0.38, 0.16];
/// 어깨 위치 (몸 기준)
const SHOULDER_X: f32 = 0.36;
const SHOULDER_Y: f32 = 0.88;

/// 그릴 자세와 그에 딸린 표시
#[derive(Debug, Clone, Copy, Default)]
pub struct Stance {
    pub pose: Pose,
    /// 낚시 중 물고기가 물었다 (찌가 들어간다)
    pub bite: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    t: &Transform,
    look: &CharacterLook,
    anim: &WalkAnim,
    motion: &Motion,
    stance: Stance,
    meshes: &Meshes,
    rig: Option<&CharacterRig>,
    out: &mut DrawList,
) {
    match rig {
        Some(rig) => draw_rigged(t, look, anim, motion, stance, meshes, rig, out),
        None => draw_primitive(t, look, anim, motion, stance, meshes, out),
    }
}

/// 주인공 모델로 그리는 마을 사람의 색: 모델에 칠해진 색(주인공의 색)을 그 사람의 색 쪽으로 바꾼다.
/// 주인공의 피부·머리색을 기준 색으로 보고 그 비율만큼 곱한다 (그늘·안쪽 면 같은 명암은 그대로)
fn recolor(own: Rgb, tint: Tint, look: &CharacterLook) -> Rgb {
    use crate::components::{HAIRS, SKINS};
    let scale =
        |to: Rgb, from: Rgb| [0, 1, 2].map(|i| (own[i] * to[i] / from[i].max(1e-3)).min(1.2));
    match tint {
        Tint::Skin => scale(look.skin, SKINS[0]),
        Tint::Hair => scale(look.hair, HAIRS[0]),
        // 흰 교복 상의는 옷 색을 옅게 (파스텔)
        Tint::Outfit => [0, 1, 2].map(|i| own[i] * (0.55 + 0.45 * look.outfit[i])),
        // 치마는 바지 색처럼 옷 색을 어두운 남색 쪽으로
        Tint::Pants => scale(pants_color(look.outfit), NAVY),
        _ => own,
    }
}

const NAVY: Rgb = [0.20, 0.23, 0.38];

/// 바지 색: 옷 색을 어둡게, 남색 쪽으로
fn pants_color(outfit: Rgb) -> Rgb {
    [0, 1, 2].map(|i| outfit[i] * 0.35 + NAVY[i] * 0.65)
}

/// 모자 방울이 매달린 곳 (모델 좌표)
const POMPOM_ROOT: Vec3 = Vec3::new(0.0, 1.9, -0.04);

/// 생김새로 정하는 번호 (마을 사람 모델 고르기). 같은 생김새면 늘 같은 번호.
pub fn look_index(look: &CharacterLook) -> u32 {
    let mut h: u32 = 2166136261;
    for v in look
        .outfit
        .iter()
        .chain(&look.skin)
        .chain(&look.hat)
        .chain(&look.hair)
    {
        h = (h ^ v.to_bits()).wrapping_mul(16777619);
    }
    h ^ (h >> 15)
}

/// 사람마다 다른 0..1 값 (깜빡임·방울 흔들림이 다 같이 움직이지 않게)
fn personal_seed(look: &CharacterLook) -> f32 {
    let v =
        look.outfit[0] * 17.31 + look.hat[1] * 31.73 + look.skin[2] * 11.17 + look.hair[0] * 5.3;
    v.fract()
}

/// 눈 감은 정도 (0: 뜸, 1: 감음). 몇 초마다 0.14초 동안 깜빡이고, 가끔 두 번 깜빡인다.
pub fn blink_amount(clock: f32, seed: f32) -> f32 {
    let period = 3.2 + seed * 1.8;
    let local = (clock + seed * 10.0) % period;
    let tri = |t: f32| (1.0 - (t / 0.07 - 1.0).abs()).max(0.0);
    let double = seed > 0.6;
    if local < 0.14 {
        tri(local)
    } else if double && (0.22..0.36).contains(&local) {
        tri(local - 0.22)
    } else {
        0.0
    }
}

/// 모자 방울의 흔들림: 달리면 뒤로 젖혀지고, 걸음·점프·춤에 맞춰 출렁이며, 서 있으면 살랑인다
fn pompom_swing(anim: &WalkAnim, motion: &Motion, blend: &Blend, seed: f32) -> Mat4 {
    let run = (motion.ground_speed / 9.0).clamp(0.0, 1.0);
    let walk = (motion.ground_speed / 5.0).clamp(0.0, 1.0);
    let back = -0.5 * run - (anim.phase * 2.0).sin() * 0.18 * walk;
    let side = (anim.clock * 1.7 + seed * 6.0).sin() * 0.06 * (1.0 - walk)
        + (anim.clock * 8.0).sin() * 0.45 * blend.dance;
    // 오를 때는 눌리고 내려올 때는 늘어난다
    let squash = 1.0 + (-motion.vertical_speed * 0.035).clamp(-0.25, 0.25) * blend.air;
    Mat4::from_translation(POMPOM_ROOT)
        * Mat4::from_rotation_x(back)
        * Mat4::from_rotation_z(side)
        * Mat4::from_scale(Vec3::new(1.0 / squash.sqrt(), squash, 1.0 / squash.sqrt()))
        * Mat4::from_translation(-POMPOM_ROOT)
}

/// 손이 있는 곳 (모델 좌표, 기본 자세): props.py의 손 위치
const HAND_L: Vec3 = Vec3::new(0.295, 0.58, 0.01);
const HAND_R: Vec3 = Vec3::new(-0.295, 0.58, 0.01);

#[allow(clippy::too_many_arguments)]
fn draw_rigged(
    t: &Transform,
    look: &CharacterLook,
    anim: &WalkAnim,
    motion: &Motion,
    stance: Stance,
    meshes: &Meshes,
    rig: &CharacterRig,
    out: &mut DrawList,
) {
    let blend = anim
        .blend
        .unwrap_or_else(|| Blend::settled(stance.pose, motion.ground_speed, motion.on_ground));
    let body = skeleton::animate(&Drive {
        blend,
        phase: anim.phase,
        time: anim.clock,
        vertical: motion.vertical_speed,
        hip_height: rig.pivots[Bone::Hips.index()].y,
        pivots: rig.pivots,
        dynamics: anim.body,
    });
    // 온몸 기울기는 발을 중심으로 (빨라지면 앞으로, 돌면 안쪽으로 눕는다)
    let lean = if blend.resting() > 0.5 || blend.climb > 0.5 {
        Mat4::IDENTITY
    } else {
        Mat4::from_rotation_x(anim.body.lean_forward) * Mat4::from_rotation_z(anim.body.lean_side)
    };
    // 앞구르기: 웅크린 몸의 가운데(엉덩이 높이 절반)를 중심으로 한 바퀴
    let roll = if anim.body.roll > 0.0 {
        let p = anim.body.roll;
        let turn = std::f32::consts::TAU * (p * p * (3.0 - 2.0 * p));
        let c = Vec3::Y * (rig.pivots[Bone::Hips.index()].y * 0.5);
        Mat4::from_translation(c) * Mat4::from_rotation_x(turn) * Mat4::from_translation(-c)
    } else {
        Mat4::IDENTITY
    };
    let lean = lean * roll;
    let base = Mat4::from_translation(t.position) * Mat4::from_rotation_y(t.yaw) * lean;
    let mut bones = body.part_matrices_with(base, &rig.pivots);
    if anim.body.roll > 0.0 {
        // 구르는 동안 머리나 몸이 땅 밑으로 들어가면 그만큼 온몸을 들어 올린다
        let sink = t.position.y - lowest_point(&bones, &rig.pivots);
        if sink > 0.0 {
            bones =
                body.part_matrices_with(Mat4::from_translation(Vec3::Y * sink) * base, &rig.pivots);
        }
    }
    // 이 캐릭터의 뼈 변환들 (부위 정점이 뼈 번호로 골라 무게대로 섞는다)
    let palette = out.add_palette(&bones);
    let pants = pants_color(look.outfit);
    let seed = personal_seed(look);
    // 손 흔들기·박수·춤 중에는 입을 벌리고 웃는다
    let happy = blend.wave + blend.clap + blend.dance > 0.4;
    let blink = Mat4::from_translation(rig.eye_center)
        * Mat4::from_scale(Vec3::new(
            1.0,
            1.0 - 0.9 * blink_amount(anim.clock, seed),
            1.0,
        ))
        * Mat4::from_translation(-rig.eye_center);
    let pompom = pompom_swing(anim, motion, &blend, seed);
    let hands = HandShape::for_motion(&blend);
    // 머리 모양: 내 캐릭터는 기본(첫째), 마을 사람은 생김새로 하나
    let style = match (rig.paint, rig.hair_styles.len()) {
        (_, 0) => 0,
        (Paint::Own, _) => rig.hair_styles[0],
        (_, n) => rig.hair_styles[(look_index(look) as usize / 12) % n],
    };
    let outfit = match (rig.paint, rig.outfits.len()) {
        (_, 0) => 0,
        (Paint::Own, _) => rig.outfits[0],
        (_, n) => rig.outfits[(look_index(look) as usize / 36) % n],
    };
    let accessory = worn_accessory(look.accessory, style);
    for rp in &rig.parts {
        let feature = match rp.feature {
            Feature::None => Mat4::IDENTITY,
            Feature::Blink => blink,
            Feature::Pompom => pompom,
            Feature::HairStyle(i) if i != style => continue,
            Feature::HairStyle(_) => Mat4::IDENTITY,
            Feature::Outfit(i) if i != outfit => continue,
            Feature::Outfit(_) => Mat4::IDENTITY,
            Feature::Hand(shape) if shape != hands => continue,
            Feature::Hand(_) => Mat4::IDENTITY,
            Feature::Face { expr, .. } if expr != anim.mood.current => continue,
            Feature::Face { blink: true, .. } => blink,
            Feature::Face { .. } => Mat4::IDENTITY,
            Feature::MouthSmile if happy => continue,
            Feature::MouthOpen if !happy => continue,
            Feature::MouthSmile | Feature::MouthOpen => Mat4::IDENTITY,
            Feature::Glasses if accessory != Accessory::Glasses => continue,
            Feature::Scarf if accessory != Accessory::Scarf => continue,
            Feature::Backpack if accessory != Accessory::Backpack => continue,
            Feature::Glasses | Feature::Scarf | Feature::Backpack => Mat4::IDENTITY,
        };
        let color = match (rig.paint, rp.tint) {
            (Paint::Own, _) | (_, None) => rp.part.color,
            (Paint::Recolor, Some(tint)) => recolor(rp.part.color, tint, look),
            (Paint::Look, Some(tint)) => match tint {
                Tint::Skin => look.skin,
                Tint::Outfit | Tint::Any | Tint::Wall | Tint::Roof => look.outfit,
                Tint::Pants => pants,
                Tint::Hat => look.hat,
                Tint::Hair => look.hair,
            },
        };
        let pre = feature * rp.part.local;
        out.push(Draw {
            mesh: rp.part.mesh,
            // 화면 밖 고르기용 (주로 따르는 뼈), 그리는 위치는 스키닝이 정한다
            transform: bones[rp.bone.index()] * pre,
            color,
            // 만화풍: 몸 덩어리에는 외곽선, 눈·입 같은 얼굴 그림에는 없음
            outline: rp.part.outline
                && matches!(
                    rp.feature,
                    Feature::None | Feature::Hand(_) | Feature::HairStyle(_) | Feature::Outfit(_)
                ),
            glow: 0.0,
            surface: rp.part.surface,
            material: toon_material(rp.part.material, rp.feature),
            skin: Some(Skin { palette, pre }),
        });
    }

    // 낚싯대: 두 손 사이에서 앞으로 비스듬히
    if blend.fish > 0.5 {
        let local = body.part_matrices_with(Mat4::IDENTITY, &rig.pivots);
        // 손: 기본 모델은 정해진 자리, 마을 사람 모델은 팔 끝 (아래팔 관절에서 팔 길이 절반 아래)
        let default = rig.pivots == skeleton::default_pivots();
        let hand = |arm: Bone, fore: Bone, fixed: Vec3| {
            if default {
                fixed
            } else {
                let p = rig.pivots[fore.index()];
                p - Vec3::Y * (rig.pivots[arm.index()].y - p.y)
            }
        };
        let grip = (local[Bone::ForearmL.index()].transform_point(hand(
            Bone::ArmL,
            Bone::ForearmL,
            HAND_L,
        )) + local[Bone::ForearmR.index()].transform_point(hand(
            Bone::ArmR,
            Bone::ForearmR,
            HAND_R,
        ))) * 0.5;
        fishing_rod(t, base, grip, anim.clock, stance.bite, meshes, out);
    }
}

/// 낚싯대와 줄, 찌. `grip`은 손 위치 (캐릭터 좌표).
fn fishing_rod(
    t: &Transform,
    base: Mat4,
    grip: Vec3,
    time: f32,
    bite: bool,
    meshes: &Meshes,
    out: &mut Vec<Draw>,
) {
    let mut add = |mesh, transform, color, outline| {
        out.push(Draw {
            mesh,
            transform,
            color,
            outline,
            glow: 0.0,
            surface: terrive_render::Surface::Solid,
            material: terrive_render::Material::Plain,
            skin: None,
        })
    };
    let dir = Vec3::new(0.0, ROD_ANGLE.sin(), ROD_ANGLE.cos());
    let rod = base
        * Mat4::from_translation(grip)
        * Mat4::from_rotation_x(-ROD_ANGLE)
        * Mat4::from_trs(
            Vec3::new(0.0, 0.0, ROD_LENGTH / 2.0),
            0.0,
            Vec3::new(0.05, 0.05, ROD_LENGTH),
        );
    add(meshes.cube, rod, ROD, true);
    let tip = grip + dir * ROD_LENGTH;
    // 찌: 평소엔 살랑, 물면 쏙 들어갔다 나온다
    let float = if bite {
        -0.12 + (time * 18.0).sin() * 0.06
    } else {
        (time * 2.0).sin() * 0.03
    };
    let water = -t.position.y + 0.04;
    let bobber = Vec3::new(0.0, water + float, tip.z + 0.4);
    let mid = (tip + bobber) * 0.5;
    let span = tip - bobber;
    let len = span.length();
    let tilt = (span.z / len).asin();
    add(
        meshes.cube,
        base * Mat4::from_translation(mid)
            * Mat4::from_rotation_x(tilt)
            * Mat4::from_scale(Vec3::new(0.012, len, 0.012)),
        LINE,
        false,
    );
    add(
        meshes.sphere,
        base * Mat4::from_trs(bobber, 0.0, Vec3::splat(0.16)),
        BOBBER,
        true,
    );
}

/// 기본 도형 캐릭터 (모델 파일을 못 읽었을 때)
fn draw_primitive(
    t: &Transform,
    look: &CharacterLook,
    anim: &WalkAnim,
    motion: &Motion,
    stance: Stance,
    meshes: &Meshes,
    out: &mut Vec<Draw>,
) {
    let Stance { pose, bite } = stance;
    let time = anim.clock;
    let sitting = pose == Pose::Sit;
    // 춤: 몸을 좌우로 비틀며 통통 튄다
    let (sway, dance_bob) = if pose == Pose::Dance {
        ((time * 3.0).sin() * 0.45, (time * 6.0).sin().abs() * 0.15)
    } else {
        (0.0, 0.0)
    };
    let base = Mat4::from_translation(t.position) * Mat4::from_rotation_y(t.yaw + sway);
    let walk_bob = if motion.on_ground && !sitting {
        anim.phase.sin().abs() * 0.08
    } else {
        0.0
    };
    // 앉으면 엉덩이가 의자 높이에 오도록 몸을 올리고 조금 뒤로
    let (lift, back) = if sitting {
        (SEAT_HEIGHT - 0.33, -0.08)
    } else {
        (0.0, 0.0)
    };
    let bob = walk_bob + dance_bob + lift;

    let local = |pos: Vec3, scale: Vec3| base * Mat4::from_trs(pos, 0.0, scale);
    let mut add = |mesh, transform, color, outline| {
        out.push(Draw {
            mesh,
            transform,
            color,
            outline,
            glow: 0.0,
            surface: terrive_render::Surface::Solid,
            material: terrive_render::Material::Plain,
            skin: None,
        })
    };

    // 땅 위 동그란 그림자 (높이 뛸수록 작아짐)
    let s = (1.0 - t.position.y * 0.15).clamp(0.4, 1.0);
    add(
        meshes.sphere,
        Mat4::from_trs(
            Vec3::new(t.position.x, 0.01, t.position.z),
            0.0,
            Vec3::new(s, 0.02, s),
        ),
        SHADOW_BLOB,
        false,
    );

    // 다리
    if sitting {
        for x in [-0.17, 0.17] {
            // 허벅지는 앞으로, 정강이는 의자 앞에서 아래로
            add(
                meshes.cube,
                local(
                    Vec3::new(x, SEAT_HEIGHT + 0.1, 0.12),
                    Vec3::new(0.2, 0.2, 0.42),
                ),
                look.outfit,
                true,
            );
            add(
                meshes.cube,
                local(
                    Vec3::new(x, (SEAT_HEIGHT + 0.1) / 2.0, 0.3),
                    Vec3::new(0.2, SEAT_HEIGHT + 0.1, 0.2),
                ),
                look.outfit,
                true,
            );
        }
    } else {
        let swing = anim.phase.sin() * 0.12;
        let leg = Vec3::new(0.2, 0.4, 0.22);
        let hop = dance_bob * 0.5;
        add(
            meshes.cube,
            local(Vec3::new(-0.17, 0.2 + hop, swing), leg),
            look.outfit,
            true,
        );
        add(
            meshes.cube,
            local(Vec3::new(0.17, 0.2 + hop, -swing), leg),
            look.outfit,
            true,
        );
    }

    add(
        meshes.sphere,
        local(Vec3::new(0.0, 0.7 + bob, back), Vec3::new(0.75, 0.75, 0.6)),
        look.outfit,
        true,
    );

    // 팔: 어깨에서 (옆으로 들기 roll, 앞으로 들기 pitch)
    let walk_swing = anim.phase.sin() * 0.5;
    for side in [-1.0f32, 1.0] {
        let (roll, pitch) = arm_angles(pose, side, time, walk_swing);
        let shoulder = Vec3::new(side * SHOULDER_X, SHOULDER_Y + bob, back);
        let arm = base
            * Mat4::from_translation(shoulder)
            * Mat4::from_rotation_z(side * roll)
            * Mat4::from_rotation_x(pitch)
            * Mat4::from_trs(Vec3::new(0.0, -0.2, 0.0), 0.0, Vec3::new(0.16, 0.44, 0.16));
        add(meshes.sphere, arm, look.outfit, true);
        // 손
        let hand = base
            * Mat4::from_translation(shoulder)
            * Mat4::from_rotation_z(side * roll)
            * Mat4::from_rotation_x(pitch)
            * Mat4::from_trs(Vec3::new(0.0, -0.42, 0.0), 0.0, Vec3::splat(0.15));
        add(meshes.sphere, hand, look.skin, true);
    }

    add(
        meshes.sphere,
        local(Vec3::new(0.0, 1.45 + bob, back), Vec3::splat(0.95)),
        look.skin,
        true,
    );
    add(
        meshes.cone,
        local(
            Vec3::new(0.0, 1.8 + bob, back - 0.04),
            Vec3::new(0.9, 0.55, 0.9),
        ),
        look.hat,
        true,
    );
    for x in [-0.17, 0.17] {
        add(
            meshes.sphere,
            local(
                Vec3::new(x, 1.47 + bob, back + 0.43),
                Vec3::new(0.12, 0.17, 0.06),
            ),
            EYE,
            false,
        );
    }
    if pose == Pose::Fish {
        fishing_rod(
            t,
            base,
            Vec3::new(0.0, 0.62 + bob, 0.42),
            time,
            bite,
            meshes,
            out,
        );
    }
}

/// 팔 각도 (옆으로 들어 올림, 앞으로 들어 올림). 0이면 몸 옆에 늘어뜨린다.
/// pitch는 음수일수록 팔이 앞으로 올라간다.
fn arm_angles(pose: Pose, side: f32, time: f32, walk_swing: f32) -> (f32, f32) {
    let rest = (0.12, walk_swing * side);
    match pose {
        Pose::Stand => rest,
        // 한쪽 팔을 머리 위로 들고 좌우로 흔든다
        Pose::Wave if side > 0.0 => (2.5 + (time * 10.0).sin() * 0.35, 0.0),
        Pose::Wave => (0.12, 0.0),
        // 두 팔을 앞으로 모아 손뼉을 친다
        Pose::Clap => (-0.15 + (time * 14.0).sin().abs() * 0.45, -1.35),
        // 두 팔을 번갈아 위로
        Pose::Dance => (2.0 + (time * 6.0 + side * 1.6).sin() * 0.6, 0.0),
        // 앉으면 무릎 위에 손
        Pose::Sit | Pose::SitGround => (0.1, -0.7),
        // 엎드리면 팔을 앞으로 (간단한 모델)
        Pose::Lie => (0.1, -1.4),
        // 두 손으로 낚싯대를 앞에 쥔다
        Pose::Fish => (0.05, -1.05),
    }
}

/// 사람 재질을 만화풍(셀) 재질로: 피부·머리카락·나머지(옷, 모자, 신발, 얼굴 그림)
fn toon_material(m: terrive_render::Material, feature: Feature) -> terrive_render::Material {
    use terrive_render::Material;
    match m {
        // 얼굴 그림(눈·입·볼터치)도 피부처럼 따뜻한 그늘을 받는다 (차가운 그늘이면 멍처럼 보인다)
        Material::Skin => Material::ToonSkin,
        _ if matches!(
            feature,
            Feature::Blink | Feature::MouthSmile | Feature::MouthOpen | Feature::Face { .. }
        ) =>
        {
            Material::ToonSkin
        }
        Material::Hair => Material::ToonHair,
        _ => Material::ToonCloth,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 눈은 대부분 떠 있고, 한 주기 안에 한 번은 완전히 감는다
    #[test]
    fn blinks_are_short_and_complete() {
        for seed in [0.1f32, 0.5, 0.9] {
            let steps = 5000;
            let period = 3.2 + seed * 1.8;
            let samples: Vec<f32> = (0..steps)
                .map(|i| blink_amount(i as f32 / steps as f32 * period, seed))
                .collect();
            let closed = samples.iter().filter(|&&b| b > 0.0).count() as f32 / steps as f32;
            assert!(closed < 0.12, "너무 오래 감음: {closed}");
            assert!(samples.iter().any(|&b| b > 0.95));
        }
    }
}

/// 실제로 걸치는 장신구: 등까지 내려오는 머리(긴 생머리·포니테일)는 책가방과 겹치니 목도리를 한다
fn worn_accessory(wanted: Accessory, hair_style: u8) -> Accessory {
    let long_back = matches!(
        crate::models::HAIR_STYLES.get(hair_style as usize),
        Some(&"long") | Some(&"pony")
    );
    if wanted == Accessory::Backpack && long_back {
        Accessory::Scarf
    } else {
        wanted
    }
}

#[cfg(test)]
mod accessory_tests {
    use super::*;

    #[test]
    fn long_hair_does_not_wear_a_backpack() {
        let style = |name| {
            crate::models::HAIR_STYLES
                .iter()
                .position(|s| *s == name)
                .unwrap() as u8
        };
        assert_eq!(
            worn_accessory(Accessory::Backpack, style("long")),
            Accessory::Scarf
        );
        assert_eq!(
            worn_accessory(Accessory::Backpack, style("pony")),
            Accessory::Scarf
        );
        assert_eq!(
            worn_accessory(Accessory::Backpack, style("bob")),
            Accessory::Backpack
        );
        assert_eq!(
            worn_accessory(Accessory::Glasses, style("long")),
            Accessory::Glasses
        );
    }
}

/// 자세를 잡은 몸에서 가장 낮은 곳 (관절은 살 두께만큼, 머리는 머리통 크기만큼 둥글게 본다)
fn lowest_point(
    bones: &[Mat4; skeleton::BONE_COUNT],
    pivots: &[Vec3; skeleton::BONE_COUNT],
) -> f32 {
    let mut low = f32::INFINITY;
    for bone in skeleton::BONES {
        let i = bone.index();
        let (point, radius) = match bone {
            // 머리 관절은 목: 머리통 가운데는 그 위로
            Bone::Head => (pivots[i] + Vec3::Y * 0.17, 0.19),
            Bone::Hair | Bone::Skirt => continue,
            _ => (pivots[i], 0.07),
        };
        low = low.min(bones[i].transform_point(point).y - radius);
    }
    low
}
