//! 임시 풍경: 들판, 나무, 바위, 꽃을 엔티티로 만든다. 시드가 같으면 항상 같은 배치.
//! 나중에는 서버가 월드 데이터를 내려주게 된다.

use terrive_core::Rng;
use terrive_core::ecs::World;
use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshId, Rgb};
use terrive_shared::WORLD_HALF;
use terrive_shared::components::{Collider, Transform};

use crate::Meshes;
use crate::components::{Model, Part};

const SPAWN_CLEAR_RADIUS: f32 = 7.0;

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
    let mut rng = Rng::new(seed);

    world.spawn_with((
        Transform::default(),
        Model {
            parts: vec![part(meshes.plane, Vec3::ZERO, Vec3::ONE, GRASS, false)],
        },
    ));

    let spot = |rng: &mut Rng| loop {
        let x = rng.range(-WORLD_HALF + 2.0, WORLD_HALF - 2.0);
        let z = rng.range(-WORLD_HALF + 2.0, WORLD_HALF - 2.0);
        if x * x + z * z > SPAWN_CLEAR_RADIUS * SPAWN_CLEAR_RADIUS {
            return Vec3::new(x, 0.0, z);
        }
    };
    let random_yaw = |rng: &mut Rng| rng.range(0.0, std::f32::consts::TAU);

    // 둥근 활엽수 (가끔 꽃나무)
    for _ in 0..110 {
        let p = spot(&mut rng);
        let s = rng.range(0.8, 1.4);
        let yaw = random_yaw(&mut rng);
        let leaf = if rng.next_f32() < 0.15 {
            *rng.pick(&BLOSSOMS)
        } else {
            *rng.pick(&LEAF_GREENS)
        };
        let trunk_h = 1.6 * s;
        let crown = 2.4 * s;
        let parts = vec![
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
        ];
        world.spawn_with((
            Transform::at(p).with_yaw(yaw),
            Model { parts },
            Collider { radius: 0.35 * s },
        ));
    }

    // 뾰족한 침엽수
    for _ in 0..60 {
        let p = spot(&mut rng);
        let s = rng.range(0.9, 1.6);
        let yaw = random_yaw(&mut rng);
        let green = *rng.pick(&LEAF_GREENS);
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
        world.spawn_with((
            Transform::at(p).with_yaw(yaw),
            Model { parts },
            Collider { radius: 0.3 * s },
        ));
    }

    // 납작한 바위
    for _ in 0..45 {
        let p = spot(&mut rng);
        let s = rng.range(0.6, 1.8);
        let yaw = random_yaw(&mut rng);
        world.spawn_with((
            Transform::at(p).with_yaw(yaw),
            Model {
                parts: vec![part(
                    meshes.sphere,
                    Vec3::Y * (0.15 * s),
                    Vec3::new(1.3 * s, 0.8 * s, s),
                    ROCK,
                    true,
                )],
            },
            Collider { radius: 0.55 * s },
        ));
    }

    // 꽃 무리 (충돌 없음): 무리 하나 = 엔티티 하나
    for _ in 0..70 {
        let center = spot(&mut rng);
        let color = *rng.pick(&FLOWERS);
        let parts = (0..6)
            .map(|_| {
                let offset = Vec3::new(rng.range(-1.2, 1.2), 0.18, rng.range(-1.2, 1.2));
                part(meshes.sphere, offset, Vec3::splat(0.22), color, false)
            })
            .collect();
        world.spawn_with((Transform::at(center), Model { parts }));
    }
}
