//! 사람 캐릭터 그리기.
//!
//! Blender 캐릭터 모델이 있으면 뼈대(skeleton.rs)의 모션으로 부위를 움직여 그린다.
//! 모델이 없으면 기본 도형으로 조립한 2등신 캐릭터를 그린다.

use terrive_math::{Mat4, Vec3};
use terrive_render::{Draw, DrawList, Rgb, Skin};
use terrive_shared::components::{Motion, Pose, Transform};
use terrive_shared::map::SEAT_HEIGHT;

use crate::Meshes;
use terrive_shared::avatar::{Avatar, Field};

use crate::components::{CharacterLook, WalkAnim};
use crate::expression::Expression;
use crate::figure::Figure;
use crate::gear::Gear;
use crate::models::tailor::BAKED_HAIR;
use crate::models::{CharacterRig, Feature, HandShape, Models, Paint, Tint};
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
    models: Option<&Models>,
    out: &mut DrawList,
) {
    match models.and_then(|m| Some((m.rig_for(look)?, &m.gear))) {
        Some((rig, gear)) => {
            draw_rigged(t, look, anim, motion, stance, meshes, rig, gear, out);
        }
        None => draw_primitive(t, look, anim, motion, stance, meshes, out),
    }
}

/// 만화풍 모델에서 흰색의 밝기 (모델 색은 모두 이 밝기에 맞춰 있다)
const WHITE: f32 = 0.5;

/// 이 사람의 색: 모델에 칠해진 색 `own`을 고른 색으로 바꾼다 (정점 색의 명암은 그대로 곱해진다)
fn recolor(own: Rgb, tint: Tint, feature: Feature, look: &CharacterLook) -> Rgb {
    use crate::components::{EYES, SKINS, cloth, color_of};
    let a = &look.avatar;
    let get = |f| a.get(f) as usize;
    let dye = |c: Option<Rgb>, k: f32| c.map_or(own, |c| c.map(|v| v * WHITE * k));
    let hair = |f: Field| match (f, a.get(f)) {
        // 모델에 칠해진 색 그대로
        (Field::HairColor, 0) => own,
        (f, n) => color_of(f, n).map_or(own, |c| [0, 1, 2].map(|i| own[i] * c[i] / BAKED_HAIR[i])),
    };
    let skin = |own: Rgb| [0, 1, 2].map(|i| own[i] * look.skin[i] / SKINS[0][i]);
    match tint {
        // 장갑
        Tint::Skin if matches!(feature, Feature::Hand(_)) && get(Field::GloveColor) > 0 => {
            dye(cloth(a.get(Field::GloveColor)), 0.9)
        }
        Tint::Skin => skin(own),
        Tint::Brow => color_of(Field::BrowColor, a.get(Field::BrowColor))
            .map_or(skin(own), |c| c.map(|v| v * 0.42)),
        Tint::Dye(f, k) => dye(color_of(f, a.get(f)), k as f32 / 100.0),
        Tint::Makeup(f, k) => {
            let k = k as f32 / 100.0;
            let base = skin([0.5, 0.424, 0.374]);
            let c = color_of(f, a.get(f)).unwrap_or(SKINS[0]);
            let shade = WHITE * (0.4 + 0.6 * look.skin[1] / SKINS[0][1]);
            [0, 1, 2].map(|i| base[i] * (1.0 - k) + c[i] * shade * k)
        }
        Tint::Leg if get(Field::Socks) == TIGHTS => {
            cloth(a.get(Field::SockColor)).map_or(TIGHTS_BASE, |c| c.map(|v| v * WHITE))
        }
        Tint::Leg => skin(own),
        Tint::Hair => hair(Field::HairColor),
        Tint::Streak if get(Field::Streak) == 0 => hair(Field::HairColor),
        Tint::Streak => hair(Field::Streak),
        Tint::Eye { left } => {
            let other = left && get(Field::EyeLeft) > 0;
            let f = if other { Field::EyeLeft } else { Field::Eyes };
            // 모델에 칠해진 기본 색
            if a.get(f) == other as u8 {
                return own;
            }
            // 어두운 테두리와 밝은 안쪽의 밝기 차이는 남긴다
            let k = own[0] / EYES[0][0];
            color_of(f, a.get(f)).map_or(own, |c| c.map(|v| v * k))
        }
        Tint::Outfit => {
            let sleeve_of_other =
                matches!(feature, Feature::Outfit(i) if i != look.outfit_cut.body);
            if sleeve_of_other {
                if look.outfit_cut.dyed_arms {
                    let navy = [0.06, 0.09, 0.22];
                    return dye(cloth(a.get(Field::TrimColor)).or(Some(navy)), 1.0);
                }
                return own;
            }
            dye(
                cloth(a.get(Field::OutfitColor)).or(look.outfit_cut.base),
                1.0,
            )
        }
        Tint::Pants => dye(cloth(a.get(Field::BottomColor)), 0.85),
        Tint::Sock if get(Field::Socks) == TIGHTS => {
            cloth(a.get(Field::SockColor)).map_or(TIGHTS_BASE, |c| c.map(|v| v * WHITE))
        }
        Tint::Sock => dye(cloth(a.get(Field::SockColor)), 1.0),
        Tint::Shoe => dye(cloth(a.get(Field::ShoeColor)), 0.8),
        Tint::Glasses => dye(cloth(a.get(Field::GlassesColor)), 0.9),
        Tint::Scarf => dye(cloth(a.get(Field::BackColor)), 1.0),
        // 가방 몸통은 고른 색, 덮개와 끈은 한 톤 어둡게
        Tint::Backpack => dye(
            cloth(a.get(Field::BackColor)),
            if own[2] > 0.05 { 0.5 } else { 0.95 },
        ),
        Tint::Blush(k) => {
            let k = k as f32 / 100.0;
            let base = skin([0.5, 0.424, 0.374]);
            // 짙은 살색에서는 화장도 함께 어두워진다
            let shade = look.skin[1] / SKINS[0][1];
            [0, 1, 2].map(|i| base[i] * (1.0 - k) + own[i] * shade * k)
        }
        _ => own,
    }
}

/// 양말 항목의 타이츠 번호와 기본 색
const TIGHTS: usize = 3;
const TIGHTS_BASE: Rgb = [0.022, 0.02, 0.026];

/// 긴소매가 달린 겉옷
const SLEEVED: [&str; 3] = ["cardigan", "jacket", "coat"];

/// 이 조각을 이 사람이 걸치는지 (머리·표정·손은 따로 고른다)
fn worn(feature: Feature, bone: Bone, look: &CharacterLook, hide_bag: bool) -> bool {
    let a = &look.avatar;
    let cut = &look.outfit_cut;
    // 치마나 자락이 긴 겉옷을 입으면 윗옷을 그 속에 넣는다
    let skirt = a.part(Field::BottomLength).starts_with("skirt");
    let tucked = skirt || matches!(a.part(Field::Outer), "coat" | "apron");
    match feature {
        Feature::TuckedOutfit(i) => tucked && i == cut.body,
        Feature::TuckedOuter(n) => skirt && n == a.get(Field::Outer),
        Feature::Collar => {
            matches!(
                a.part(Field::Outfit),
                "shirt" | "shirt_summer" | "shirt_open"
            )
        }
        Feature::Pick(Field::Outer, _)
            if bone == Bone::Chest
                && skirt
                && crate::models::LONG_OUTERS.contains(&a.part(Field::Outer)) =>
        {
            false
        }
        // 겉옷 소매 속의 윗옷 소매는 보이지 않는다. 그리면 팔을 젖힐 때 겨드랑이로 삐져나온다
        Feature::Outfit(_) | Feature::ShortSleeve(_)
            if SLEEVED.contains(&a.part(Field::Outer))
                && !matches!(bone, Bone::Chest | Bone::Hips) =>
        {
            false
        }
        Feature::Outfit(i) => match bone {
            Bone::ForearmL | Bone::ForearmR => i == cut.arms && !cut.short,
            Bone::Chest => i == cut.body && !tucked,
            _ => i == cut.arms && !cut.short,
        },
        Feature::ShortSleeve(i) => i == cut.arms && cut.short,
        Feature::BareArm | Feature::SleevedArm => {
            let bare = cut.short && !SLEEVED.contains(&a.part(Field::Outer));
            bare == (feature == Feature::BareArm)
        }
        // 앞치마 가슴판은 리본·넥타이를 덮는다
        Feature::Trim(i) => i == cut.body && cut.trim && a.part(Field::Outer) != "apron",
        Feature::Bottom(name) => name == a.part(Field::BottomLength),
        Feature::Bare => match a.part(Field::BottomLength) {
            "pants" | "wide" => false,
            // 반바지·속바지가 덮는 허벅지 위쪽
            _ => bone != Bone::Hips,
        },
        Feature::Under => a.part(Field::BottomLength).starts_with("skirt"),
        // 긴 바지 안에는 긴 부츠의 목이 들어가지 않는다: 발목 부츠로 보인다
        Feature::Pick(Field::Shoes, n)
            if a.get(Field::Shoes) == 3
                && matches!(a.part(Field::BottomLength), "pants" | "wide") =>
        {
            n == 2
        }
        Feature::Pick(f, n) => n == a.get(f),
        Feature::Paint(f) => a.get(f) > 0,
        Feature::Pupil { kind, .. } => kind == a.get(Field::Pupil),
        Feature::Sock(part) => match (a.get(Field::Socks), part) {
            (0, _) | (_, 0) => true,
            (1, part) => part == 1,
            _ => false,
        },
        Feature::Blush(i) => i == a.get(Field::Blush),
        Feature::Mark(i) => i == a.get(Field::Mark),
        Feature::Glasses => a.part(Field::Glasses) == "glasses",
        Feature::Scarf => a.part(Field::Back) == "scarf",
        Feature::Backpack => a.part(Field::Back) == "backpack" && !hide_bag,
        _ => true,
    }
}

/// 옷감 무늬 번호 → 재질
fn cloth_material(pattern: u8) -> terrive_render::Material {
    use terrive_render::Material;
    match pattern {
        1 => Material::ToonStripe,
        2 => Material::ToonPinstripe,
        3 => Material::ToonCheck,
        4 => Material::ToonDot,
        5 => Material::ToonDip,
        6 => Material::ToonStar,
        7 => Material::ToonHeart,
        8 => Material::ToonArgyle,
        9 => Material::ToonCamo,
        10 => Material::ToonPlaid,
        11 => Material::ToonFloral,
        _ => Material::ToonCloth,
    }
}

/// 등까지 내려오는 머리: 책가방과 겹쳐서 가방을 그리지 않는다
pub fn hair_covers_bag(a: &Avatar) -> bool {
    matches!(a.part(Field::Hair), "long" | "pony")
}

const NAVY: Rgb = [0.20, 0.23, 0.38];

/// 바지 색: 옷 색을 어둡게, 남색 쪽으로 (기본 도형·옛 모델)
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

#[allow(clippy::too_many_arguments)]
fn wearer<'a>(
    bones: &'a [Mat4; skeleton::BONE_COUNT],
    rig: &'a CharacterRig,
    figure: &Figure,
    hem: f32,
    blend: &Blend,
    anim: &WalkAnim,
    motion: &Motion,
    yaw: f32,
) -> crate::cloth::Wearer<'a> {
    let v = motion.velocity;
    let v = if v == Vec3::ZERO && motion.vault.is_none() {
        Vec3::Z * motion.ground_speed
    } else {
        Mat4::from_rotation_y(-yaw).transform_point(v)
    };
    let fall = if motion.on_ground {
        0.0
    } else {
        motion.vertical_speed
    };
    crate::cloth::Wearer {
        bones,
        rest: &rig.pivots,
        size: rig.pivots[Bone::Hips.index()].y / HIPS_Y,
        girth: figure.girth(),
        hem,
        sit: blend.sit,
        calm: blend.sit.max(blend.ground).max(blend.prone).max(blend.lie),
        velocity: Vec3::new(v.x, fall, v.z),
        turn: anim.body.spin,
        time: anim.clock,
    }
}

/// 여자 모델의 엉덩이 높이 (몸 크기를 견줄 때)
const HIPS_Y: f32 = 0.76;

/// 이 거리 안의 사람만 옷자락을 셈한다 (m)
const CLOTH_REACH: f32 = 28.0;

/// 치마·코트 자락을 dt만큼 움직인다 (walk_animation 뒤에)
pub fn cloth_animation(world: &mut terrive_core::ecs::World, dt: f32) {
    let eye = world
        .try_resource::<crate::camera::OrbitCamera>()
        .map(|c| c.camera().position);
    let Some(models) = world.try_resource::<Models>() else {
        return;
    };
    let mut moved = Vec::new();
    for (e, t, look) in world.query2::<Transform, CharacterLook>() {
        let (Some(anim), Some(motion)) = (world.get::<WalkAnim>(e), world.get::<Motion>(e)) else {
            continue;
        };
        let (Some(hem), Some(rig)) = (crate::cloth::hem_of(&look.avatar), models.rig_for(look))
        else {
            continue;
        };
        let Some(blend) = anim.blend else { continue };
        let mut cloth = anim.cloth;
        if eye.is_some_and(|eye| (eye - t.position).length() > CLOTH_REACH) {
            if cloth.ready {
                cloth.ready = false;
                moved.push((e, cloth));
            }
            continue;
        }
        let figure = Figure::of(&look.avatar);
        let pivots = figure.pivots(&rig.pivots);
        let mut body = skeleton::animate(&Drive {
            blend,
            phase: anim.phase,
            time: anim.clock,
            vertical: motion.vertical_speed,
            hip_height: pivots[Bone::Hips.index()].y,
            size: figure.height,
            pivots,
            dynamics: anim.body,
        });
        body.rot[Bone::Skirt.index()] = Vec3::ZERO;
        let mut bones = body.part_matrices_with(Mat4::IDENTITY, &pivots);
        figure.reshape(&mut bones, &rig.pivots, &pivots);
        cloth.step(
            &wearer(&bones, rig, &figure, hem, &blend, anim, motion, t.yaw),
            dt,
        );
        moved.push((e, cloth));
    }
    for (e, cloth) in moved {
        if let Some(anim) = world.get_mut::<WalkAnim>(e) {
            anim.cloth = cloth;
        }
    }
}

/// 이 사람의 관절 자리 (모델과 고른 체형). 모델이 없으면 기본 관절
pub fn pivots_of(
    world: &terrive_core::ecs::World,
    e: terrive_core::ecs::Entity,
) -> [Vec3; skeleton::BONE_COUNT] {
    world
        .get::<CharacterLook>(e)
        .and_then(|look| {
            let rig = world.try_resource::<Models>()?.rig_for(look)?;
            Some(Figure::of(&look.avatar).pivots(&rig.pivots))
        })
        .unwrap_or_else(skeleton::default_pivots)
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
    gear: &[Gear],
    out: &mut DrawList,
) {
    let blend = anim
        .blend
        .unwrap_or_else(|| Blend::settled_with(stance.pose, motion, t.yaw));
    // 고른 체형의 관절 자리로 움직이고, 정점은 뼈마다 늘이고 줄인다
    let figure = Figure::of(&look.avatar);
    let pivots = figure.pivots(&rig.pivots);
    let body = skeleton::animate(&Drive {
        blend,
        phase: anim.phase,
        time: anim.clock,
        vertical: motion.vertical_speed,
        hip_height: pivots[Bone::Hips.index()].y,
        size: figure.height,
        pivots,
        dynamics: anim.body,
    });
    let mut body = body;
    {
        // 몸에 맞게 팔을 늘어뜨린다. 손이 정해진 자리로 가는 동작에서는 그대로
        let busy = blend.resting() + blend.climb + blend.prone + blend.vault + blend.cheerful();
        let free = (1.0 - busy).clamp(0.0, 1.0);
        for (arm, fore, side) in [
            (Bone::ArmL, Bone::ForearmL, 1.0),
            (Bone::ArmR, Bone::ForearmR, -1.0),
        ] {
            // 늘어뜨린 팔에만: 든 팔에 남으면 팔꿈치가 거꾸로 꺾인 것처럼 보인다
            let down = -crate::moves::rot(body.rot[arm.index()])
                .transform_point(-Vec3::Y)
                .y;
            let hang =
                free * (1.0 - crate::skeleton::smooth(0.45, 1.25, down.clamp(-1.0, 1.0).acos()));
            body.rot[arm.index()].z += figure.splay.0 * hang * side;
            body.rot[fore.index()].z += figure.splay.1 * hang * side;
        }
    }
    if figure.posture != 0.0 {
        // 가슴을 펴거나 구부정하게: 얼굴은 그대로 앞을 본다
        let calm = (1.0 - blend.resting() - blend.climb - blend.prone).clamp(0.0, 1.0);
        let bend = figure.posture * 0.09 * calm;
        body.rot[Bone::Chest.index()].x -= bend;
        body.rot[Bone::Head.index()].x += bend * 0.8;
        body.rot[Bone::ArmL.index()].x += bend * 0.6;
        body.rot[Bone::ArmR.index()].x += bend * 0.6;
    }
    // 온몸 기울기는 발을 중심으로 (빨라지면 앞으로, 돌면 안쪽으로 눕는다)
    let lean = if blend.resting() + blend.climb + blend.prone + blend.vault > 0.5 {
        Mat4::IDENTITY
    } else {
        Mat4::from_rotation_x(anim.body.lean_forward) * Mat4::from_rotation_z(anim.body.lean_side)
    };
    // 앞구르기: 웅크린 몸의 가운데(엉덩이 높이 절반)를 중심으로 한 바퀴
    let roll = if anim.body.roll > 0.0 {
        let p = anim.body.roll;
        let turn = std::f32::consts::TAU * (p * p * (3.0 - 2.0 * p));
        let c = Vec3::Y * (pivots[Bone::Hips.index()].y * 0.5);
        Mat4::from_translation(c) * Mat4::from_rotation_x(turn) * Mat4::from_translation(-c)
    } else {
        Mat4::IDENTITY
    };
    let lean = lean * roll;
    let base = Mat4::from_translation(t.position) * Mat4::from_rotation_y(t.yaw) * lean;
    // 키: 발을 중심으로 온몸을 고르게
    let base = base * Mat4::from_scale(Vec3::splat(figure.height));
    let mut base = base;
    let mut bones = body.part_matrices_with(base, &pivots);
    if anim.body.roll > 0.0 {
        // 구르는 동안 머리나 몸이 땅 밑으로 들어가면 그만큼 온몸을 들어 올린다
        let sink = t.position.y - lowest_point(&bones, &pivots);
        if sink > 0.0 {
            base = Mat4::from_translation(Vec3::Y * sink) * base;
            bones = body.part_matrices_with(base, &pivots);
        }
    }
    let raw = bones;
    figure.reshape(&mut bones, &rig.pivots, &pivots);
    // 이 캐릭터의 뼈 변환들 (부위 정점이 뼈 번호로 골라 무게대로 섞는다)
    let palette = out.add_palette(&bones);
    let flap = blend.air.max((motion.ground_speed / 12.0).min(0.6));
    out.add_palette(&crate::face::matrices(
        &look.avatar,
        &rig.marks,
        &bones,
        anim.clock,
        flap,
        &anim.body.tail,
    ));
    out.add_palette(
        &figure
            .sculpt
            .matrices(rig.pivots[Bone::Hips.index()].y / HIPS_Y),
    );
    out.add_palette(&crate::bend::matrices(
        &body,
        &raw,
        &bones,
        figure.scales(),
        &rig.pivots,
    ));
    // 옷자락: 한 번도 움직여 보지 않았으면 (그림 찍기) 그 자리에서 가라앉힌다
    if let Some(hem) = crate::cloth::hem_of(&look.avatar) {
        let mut local = body;
        local.rot[Bone::Skirt.index()] = Vec3::ZERO;
        let mut local = local.part_matrices_with(Mat4::IDENTITY, &pivots);
        figure.reshape(&mut local, &rig.pivots, &pivots);
        let w = wearer(&local, rig, &figure, hem, &blend, anim, motion, t.yaw);
        let cloth = if anim.blend.is_some() {
            anim.cloth
        } else {
            crate::cloth::Cloth::settle(&w)
        };
        out.add_palette(&cloth.bones(&w, base));
    }
    // 머리 숱: 머리통 가운데에서 옆과 앞뒤로 부풀린다
    let volume = {
        let v = look.avatar.amount(Field::HairVolume);
        let k = crate::face::stretch(v, 0.018, 0.13);
        let c = Vec3::Y * rig.eye_center.y;
        Mat4::from_translation(c)
            * Mat4::from_scale(Vec3::new(k, 1.0 + (k - 1.0) * 0.4, k))
            * Mat4::from_translation(-c)
    };
    let no = terrive_render::NO_ACCENT;
    let accent = |f| {
        let c = crate::components::color_of(f, look.avatar.get(f));
        c.map_or(no, |c| c.map(|v| v * WHITE))
    };
    let (print, tips) = (accent(Field::PatternColor), accent(Field::HairTip));
    let pants = pants_color(look.outfit);
    let seed = personal_seed(look);
    // 손 흔들기·박수·춤 중에는 입을 벌리고 웃는다
    let happy = blend.cheerful() > 0.4;
    let blink = Mat4::from_translation(rig.eye_center)
        * Mat4::from_scale(Vec3::new(
            1.0,
            1.0 - 0.9 * blink_amount(anim.clock, seed),
            1.0,
        ))
        * Mat4::from_translation(-rig.eye_center);
    let pompom = pompom_swing(anim, motion, &blend, seed);
    let hands = HandShape::for_motion(&blend);
    // 외형에서 고른 머리 모양과 옷 (이 모델에 없으면 첫째)
    let pick = |have: &[u8], want: u8| {
        if have.contains(&want) {
            want
        } else {
            have.first().copied().unwrap_or(0)
        }
    };
    let style = pick(&rig.hair_styles, look.hair_style);
    let hide_bag = hair_covers_bag(&look.avatar);
    // 특별한 감정이 없을 때는 고른 인상
    let face = match anim.mood.current {
        Expression::Neutral => look.face,
        e => e,
    };
    for rp in &rig.parts {
        let feature = match rp.feature {
            Feature::None => Mat4::IDENTITY,
            Feature::Blink => blink,
            Feature::Pompom => pompom,
            Feature::HairStyle(i) if i != style => continue,
            Feature::HairStyle(_) => volume,
            Feature::Hand(shape) if shape != hands[(rp.bone == Bone::ForearmR) as usize] => {
                continue;
            }
            Feature::Hand(_) => Mat4::IDENTITY,
            Feature::Face { expr, .. } if expr != face => continue,
            Feature::Face { blink: true, .. } => blink,
            Feature::Face { .. } => Mat4::IDENTITY,
            Feature::MouthSmile if happy => continue,
            Feature::MouthOpen if !happy => continue,
            Feature::MouthSmile | Feature::MouthOpen => Mat4::IDENTITY,
            Feature::Pupil { expr, .. } if expr != face => continue,
            f if !worn(f, rp.bone, look, hide_bag) => continue,
            Feature::Pupil { .. } => blink,
            _ => Mat4::IDENTITY,
        };
        let color = match (rig.paint, rp.tint) {
            (_, None) => rp.part.color,
            (Paint::Recolor, Some(tint)) => {
                recolor(rp.part.color, tint, rp.feature.garment(), look)
            }
            (Paint::Look, Some(tint)) => match tint {
                Tint::Skin => look.skin,
                Tint::Outfit | Tint::Any | Tint::Wall | Tint::Roof => look.outfit,
                Tint::Pants => pants,
                Tint::Hat => look.hat,
                Tint::Hair | Tint::Streak => look.hair,
                _ => rp.part.color,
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
                    rp.feature.garment(),
                    Feature::None
                        | Feature::Hand(_)
                        | Feature::HairStyle(_)
                        | Feature::Outfit(_)
                        | Feature::Bottom(_)
                        | Feature::Collar
                        | Feature::Bare
                        | Feature::BareArm
                        | Feature::SleevedArm
                        | Feature::Pick(..)
                        | Feature::Sock(_)
                ),
            glow: 0.0,
            surface: rp.part.surface,
            material: match (rig.paint, rp.tint, rp.feature.garment()) {
                (Paint::Recolor, Some(Tint::Outfit), Feature::Outfit(i))
                    if i == look.outfit_cut.body =>
                {
                    cloth_material(look.avatar.get(Field::Pattern))
                }
                (Paint::Recolor, Some(Tint::Pants), _) => {
                    cloth_material(look.avatar.get(Field::BottomPattern))
                }
                (Paint::Recolor, Some(Tint::Skin), Feature::Hand(_))
                    if look.avatar.get(Field::GloveColor) > 0 =>
                {
                    terrive_render::Material::ToonCloth
                }
                _ => toon_material(rp.part.material, rp.feature),
            },
            skin: Some(Skin {
                palette,
                pre,
                accent: if matches!(rp.tint, Some(Tint::Hair | Tint::Streak)) {
                    tips
                } else {
                    print
                },
            }),
        });
    }

    if let Some(g) = gear
        .iter()
        .find(|g| g.name == look.avatar.part(Field::Head))
    {
        headwear(g, bones[Bone::Head.index()], rig, look, out);
    }

    // 낚싯대: 두 손 사이에서 앞으로 비스듬히
    if blend.fish > 0.5 {
        let local = body.part_matrices_with(Mat4::IDENTITY, &pivots);
        // 손: 기본 모델은 정해진 자리, 마을 사람 모델은 팔 끝 (아래팔 관절에서 팔 길이 절반 아래)
        let default = rig.pivots == skeleton::default_pivots();
        let hand = |arm: Bone, fore: Bone, fixed: Vec3| {
            if default {
                fixed
            } else {
                let p = pivots[fore.index()];
                p - Vec3::Y * (pivots[arm.index()].y - p.y)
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

/// 머리에 쓰는 것 (머리뼈를 따라 움직인다)
fn headwear(g: &Gear, head: Mat4, rig: &CharacterRig, look: &CharacterLook, out: &mut Vec<Draw>) {
    // 머리카락까지 친 머리통 반지름: 눈에서 꼭대기까지의 높이로 잰다 (girl_a 0.158m)
    let r = (rig.height - rig.eye_center.y).max(0.05) * 0.81;
    let puff = rig.puff.get(look.hair_style as usize).map_or(1.0, |p| *p);
    let transform = head
        * Mat4::from_translation(Vec3::Y * (rig.height - r))
        * Mat4::from_scale(Vec3::splat(r * puff));
    let color = crate::components::color_of(Field::HeadColor, look.avatar.get(Field::HeadColor))
        .map_or(g.color, |c| c.map(|v| v * WHITE));
    for (mesh, color) in [(Some(g.main), color), (g.detail, [1.0; 3])] {
        let Some(mesh) = mesh else { continue };
        out.push(Draw {
            mesh,
            transform,
            color,
            outline: true,
            glow: 0.0,
            surface: terrive_render::Surface::Solid,
            material: terrive_render::Material::ToonCloth,
            skin: None,
        });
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
        // 간단한 모델은 감정 표현을 팔 하나로 대신한다
        Pose::Emote(_) => (1.6, -0.4),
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
            Feature::Blink
                | Feature::MouthSmile
                | Feature::MouthOpen
                | Feature::Face { .. }
                | Feature::Mark(_)
                | Feature::Blush(_)
                | Feature::Paint(_)
                | Feature::Pupil { .. }
        ) =>
        {
            Material::ToonSkin
        }
        Material::Hair => Material::ToonHair,
        _ => Material::ToonCloth,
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
