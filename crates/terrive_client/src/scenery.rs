//! 풍경: 공용 월드 생성 규칙(terrive_shared::worldgen)의 결과에 모양과 색을 입힌다.
//! 서버도 같은 시드로 같은 배치를 만들어 충돌을 판정한다.

use terrive_core::ecs::World;
use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshId, Rgb};
use terrive_shared::components::{Collider, Transform};
use terrive_shared::worldgen::{self, Prop, PropKind};

use crate::Meshes;
use crate::components::{Model, Part};

const GRASS: Rgb = [0.36, 0.66, 0.24];
const LEAF_GREENS: [Rgb; 4] = [
    [0.22, 0.58, 0.20],
    [0.35, 0.70, 0.22],
    [0.18, 0.50, 0.30],
    [0.55, 0.75, 0.20],
];
const BLOSSOMS: [Rgb; 2] = [[1.00, 0.62, 0.75], [1.00, 0.80, 0.55]];
const FLOWERS: [Rgb; 4] = [
    [1.00, 0.85, 0.20],
    [1.00, 0.45, 0.55],
    [0.70, 0.55, 1.00],
    [1.00, 1.00, 0.95],
];
const TRUNK: Rgb = [0.45, 0.28, 0.16];
const ROCK: Rgb = [0.58, 0.58, 0.66];

fn part(mesh: MeshId, pos: Vec3, scale: Vec3, color: Rgb, outline: bool) -> Part {
    Part {
        mesh,
        local: Mat4::from_trs(pos, 0.0, scale),
        color,
        outline,
    }
}

pub fn spawn(world: &mut World, seed: u64, meshes: &Meshes) {
    world.spawn_with((
        Transform::default(),
        Model {
            parts: vec![part(meshes.plane, Vec3::ZERO, Vec3::ONE, GRASS, false)],
        },
    ));

    for prop in worldgen::generate(seed) {
        let model = Model {
            parts: parts(&prop, meshes),
        };
        let transform = Transform::at(prop.position).with_yaw(prop.yaw);
        match prop.collider_radius() {
            Some(radius) => world.spawn_with((transform, model, Collider { radius })),
            None => world.spawn_with((transform, model)),
        };
    }
}

fn parts(prop: &Prop, meshes: &Meshes) -> Vec<Part> {
    let s = prop.size;
    match &prop.kind {
        PropKind::RoundTree { leaf, blossom } => {
            let leaf = if *blossom {
                BLOSSOMS[*leaf as usize % BLOSSOMS.len()]
            } else {
                LEAF_GREENS[*leaf as usize % LEAF_GREENS.len()]
            };
            let trunk_h = 1.6 * s;
            let crown = 2.4 * s;
            vec![
                part(
                    meshes.cube,
                    Vec3::Y * (trunk_h * 0.5),
                    Vec3::new(0.35 * s, trunk_h, 0.35 * s),
                    TRUNK,
                    true,
                ),
                part(
                    meshes.sphere,
                    Vec3::Y * (trunk_h + crown * 0.35),
                    Vec3::splat(crown),
                    leaf,
                    true,
                ),
                part(
                    meshes.sphere,
                    Vec3::new(crown * 0.35, trunk_h + crown * 0.15, 0.0),
                    Vec3::splat(crown * 0.65),
                    leaf,
                    true,
                ),
            ]
        }
        PropKind::Pine { leaf } => {
            let green = LEAF_GREENS[*leaf as usize % LEAF_GREENS.len()];
            let mut parts = vec![part(
                meshes.cube,
                Vec3::Y * (0.5 * s),
                Vec3::new(0.3 * s, s, 0.3 * s),
                TRUNK,
                true,
            )];
            for (i, (w, h)) in [(2.2, 1.8), (1.7, 1.5), (1.1, 1.3)].into_iter().enumerate() {
                parts.push(part(
                    meshes.cone,
                    Vec3::Y * (s * (0.8 + i as f32 * 0.95)),
                    Vec3::new(w * s, h * s, w * s),
                    green,
                    true,
                ));
            }
            parts
        }
        PropKind::Rock => vec![part(
            meshes.sphere,
            Vec3::Y * (0.15 * s),
            Vec3::new(1.3 * s, 0.8 * s, s),
            ROCK,
            true,
        )],
        PropKind::Flowers { color, offsets } => {
            let color = FLOWERS[*color as usize % FLOWERS.len()];
            offsets
                .iter()
                .map(|o| part(meshes.sphere, *o, Vec3::splat(0.22), color, false))
                .collect()
        }
    }
}
