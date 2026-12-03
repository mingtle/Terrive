//! 사람 캐릭터 그리기.
//!
//! Blender 캐릭터 모델이 있으면 뼈대(skeleton.rs)의 모션으로 부위를 움직여 그린다.
//! 모델이 없으면 기본 도형으로 조립한 2등신 캐릭터를 그린다.

use terrive_math::{Mat4, Vec3};
use terrive_render::{Draw, Rgb};
use terrive_shared::components::{Motion, Pose, Transform};
use terrive_shared::map::SEAT_HEIGHT;

use crate::Meshes;
use crate::components::{CharacterLook, WalkAnim};
use crate::models::{CharacterRig, Tint};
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
    out: &mut Vec<Draw>,
) {
    match rig {
        Some(rig) => draw_rigged(t, look, anim, motion, stance, meshes, rig, out),
        None => draw_primitive(t, look, anim, motion, stance, meshes, out),
    }
}

/// 바지 색: 옷 색을 어둡게, 남색 쪽으로
fn pants_color(outfit: Rgb) -> Rgb {
    let navy = [0.20, 0.23, 0.38];
    [0, 1, 2].map(|i| outfit[i] * 0.35 + navy[i] * 0.65)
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
    out: &mut Vec<Draw>,
) {
    let blend = anim
        .blend
        .unwrap_or_else(|| Blend::settled(stance.pose, motion.ground_speed, motion.on_ground));
    let body = skeleton::animate(&Drive {
        blend,
        phase: anim.phase,
        time: anim.clock,
        vertical: motion.vertical_speed,
    });
    let base = Mat4::from_translation(t.position) * Mat4::from_rotation_y(t.yaw);
    let bones = body.part_matrices(base);
    let pants = pants_color(look.outfit);
    for (bone, part, tint) in &rig.parts {
        let color = match tint {
            Some(Tint::Skin) => look.skin,
            Some(Tint::Outfit) | Some(Tint::Any) | Some(Tint::Wall) | Some(Tint::Roof) => {
                look.outfit
            }
            Some(Tint::Pants) => pants,
            Some(Tint::Hat) => look.hat,
            None => part.color,
        };
        out.push(Draw {
            mesh: part.mesh,
            transform: bones[bone.index()] * part.local,
            color,
            outline: part.outline,
            glow: 0.0,
            surface: part.surface,
        });
    }

    // 낚싯대: 두 손 사이에서 앞으로 비스듬히
    if blend.fish > 0.5 {
        let local = body.part_matrices(Mat4::IDENTITY);
        let grip = (local[Bone::ForearmL.index()].transform_point(HAND_L)
            + local[Bone::ForearmR.index()].transform_point(HAND_R))
            * 0.5;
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
        Pose::Sit => (0.1, -0.7),
        // 두 손으로 낚싯대를 앞에 쥔다
        Pose::Fish => (0.05, -1.05),
    }
}
