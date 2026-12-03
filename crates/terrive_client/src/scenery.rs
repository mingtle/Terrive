//! 임시 풍경: 들판, 나무, 바위, 꽃. 시드가 같으면 항상 같은 배치.
//! 나중에는 서버가 월드 데이터를 내려주게 된다.

use terrive_core::Rng;
use terrive_math::{Mat4, Vec3};
use terrive_render::{Draw, Rgb};

use crate::Meshes;

pub const WORLD_HALF: f32 = 100.0;
const SPAWN_CLEAR_RADIUS: f32 = 7.0;

pub const GRASS: Rgb = [0.36, 0.66, 0.24];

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

/// 원기둥 모양의 충돌체 (나무 줄기, 바위)
#[derive(Debug, Clone, Copy)]
pub struct Obstacle {
    pub x: f32,
    pub z: f32,
    pub radius: f32,
}

pub struct Scenery {
    pub draws: Vec<Draw>,
    pub obstacles: Vec<Obstacle>,
}

pub fn generate(seed: u64, meshes: &Meshes) -> Scenery {
    let mut rng = Rng::new(seed);
    let mut draws = Vec::new();
    let mut obstacles = Vec::new();

    draws.push(Draw {
        mesh: meshes.plane,
        transform: Mat4::IDENTITY,
        color: GRASS,
        outline: false,
    });

    let spot = |rng: &mut Rng| loop {
        let x = rng.range(-WORLD_HALF + 2.0, WORLD_HALF - 2.0);
        let z = rng.range(-WORLD_HALF + 2.0, WORLD_HALF - 2.0);
        if x * x + z * z > SPAWN_CLEAR_RADIUS * SPAWN_CLEAR_RADIUS {
            return Vec3::new(x, 0.0, z);
        }
    };

    // 둥근 활엽수 (가끔 꽃나무)
    for _ in 0..110 {
        let p = spot(&mut rng);
        let s = rng.range(0.8, 1.4);
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        let trunk_h = 1.6 * s;
        draws.push(part(
            meshes.cube,
            p + Vec3::Y * (trunk_h * 0.5),
            yaw,
            Vec3::new(0.35 * s, trunk_h, 0.35 * s),
            TRUNK,
        ));
        let leaf = if rng.next_f32() < 0.15 {
            *rng.pick(&BLOSSOMS)
        } else {
            *rng.pick(&LEAF_GREENS)
        };
        let crown = 2.4 * s;
        draws.push(part(
            meshes.sphere,
            p + Vec3::Y * (trunk_h + crown * 0.35),
            yaw,
            Vec3::splat(crown),
            leaf,
        ));
        let side = Vec3::new(yaw.cos(), 0.0, yaw.sin()) * (crown * 0.35);
        draws.push(part(
            meshes.sphere,
            p + side + Vec3::Y * (trunk_h + crown * 0.15),
            yaw,
            Vec3::splat(crown * 0.65),
            leaf,
        ));
        obstacles.push(Obstacle {
            x: p.x,
            z: p.z,
            radius: 0.35 * s,
        });
    }

    // 뾰족한 침엽수
    for _ in 0..60 {
        let p = spot(&mut rng);
        let s = rng.range(0.9, 1.6);
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        let green = *rng.pick(&LEAF_GREENS);
        draws.push(part(
            meshes.cube,
            p + Vec3::Y * (0.5 * s),
            yaw,
            Vec3::new(0.3 * s, s, 0.3 * s),
            TRUNK,
        ));
        for (i, (w, h)) in [(2.2, 1.8), (1.7, 1.5), (1.1, 1.3)].iter().enumerate() {
            let y = s * (0.8 + i as f32 * 0.95);
            draws.push(part(
                meshes.cone,
                p + Vec3::Y * y,
                yaw,
                Vec3::new(w * s, h * s, w * s),
                green,
            ));
        }
        obstacles.push(Obstacle {
            x: p.x,
            z: p.z,
            radius: 0.3 * s,
        });
    }

    // 납작한 바위
    for _ in 0..45 {
        let p = spot(&mut rng);
        let s = rng.range(0.6, 1.8);
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        draws.push(part(
            meshes.sphere,
            p + Vec3::Y * (0.15 * s),
            yaw,
            Vec3::new(1.3 * s, 0.8 * s, s),
            ROCK,
        ));
        obstacles.push(Obstacle {
            x: p.x,
            z: p.z,
            radius: 0.55 * s,
        });
    }

    // 꽃 무리 (충돌 없음)
    for _ in 0..70 {
        let center = spot(&mut rng);
        let color = *rng.pick(&FLOWERS);
        for _ in 0..6 {
            let p = center + Vec3::new(rng.range(-1.2, 1.2), 0.18, rng.range(-1.2, 1.2));
            draws.push(Draw {
                mesh: meshes.sphere,
                transform: Mat4::from_trs(p, 0.0, Vec3::splat(0.22)),
                color,
                outline: false,
            });
        }
    }

    Scenery { draws, obstacles }
}

fn part(mesh: terrive_render::MeshId, pos: Vec3, yaw: f32, scale: Vec3, color: Rgb) -> Draw {
    Draw {
        mesh,
        transform: Mat4::from_trs(pos, yaw, scale),
        color,
        outline: true,
    }
}
