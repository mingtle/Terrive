//! 2등신 캐릭터 조립: 몸통, 머리, 모자, 눈, 다리, 발밑 그림자.

use terrive_math::{Mat4, Vec3};
use terrive_render::{Draw, Rgb};
use terrive_shared::components::{Motion, Transform};

use crate::Meshes;
use crate::components::{CharacterLook, WalkAnim};

const EYE: Rgb = [0.08, 0.06, 0.10];
const SHADOW_BLOB: Rgb = [0.20, 0.38, 0.16];

pub fn draw(
    t: &Transform,
    look: &CharacterLook,
    anim: &WalkAnim,
    motion: &Motion,
    meshes: &Meshes,
    out: &mut Vec<Draw>,
) {
    let base = Mat4::from_translation(t.position) * Mat4::from_rotation_y(t.yaw);
    let bob = if motion.on_ground {
        anim.phase.sin().abs() * 0.08
    } else {
        0.0
    };
    let local = |pos: Vec3, scale: Vec3| base * Mat4::from_trs(pos, 0.0, scale);
    let mut add = |mesh, transform, color, outline| {
        out.push(Draw {
            mesh,
            transform,
            color,
            outline,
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

    let swing = anim.phase.sin() * 0.12;
    let leg = Vec3::new(0.2, 0.4, 0.22);
    add(
        meshes.cube,
        local(Vec3::new(-0.17, 0.2, swing), leg),
        look.outfit,
        true,
    );
    add(
        meshes.cube,
        local(Vec3::new(0.17, 0.2, -swing), leg),
        look.outfit,
        true,
    );
    add(
        meshes.sphere,
        local(Vec3::new(0.0, 0.7 + bob, 0.0), Vec3::new(0.75, 0.75, 0.6)),
        look.outfit,
        true,
    );
    add(
        meshes.sphere,
        local(Vec3::new(0.0, 1.45 + bob, 0.0), Vec3::splat(0.95)),
        look.skin,
        true,
    );
    add(
        meshes.cone,
        local(Vec3::new(0.0, 1.8 + bob, -0.04), Vec3::new(0.9, 0.55, 0.9)),
        look.hat,
        true,
    );
    for x in [-0.17, 0.17] {
        add(
            meshes.sphere,
            local(Vec3::new(x, 1.47 + bob, 0.43), Vec3::new(0.12, 0.17, 0.06)),
            EYE,
            false,
        );
    }
}
