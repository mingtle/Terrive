//! 마을 바깥 풍경: 걸어 다니는 땅(±WORLD_HALF) 밖으로 낮은 언덕이 솟고, 멀리 산이 마을을 두른다.
//!
//! 화면에만 있는 배경이라 충돌은 없다 (사람은 마을 밖으로 나갈 수 없다). 고정된 시드로 만든다.

use terrive_core::Rng;
use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, Rgb};
use terrive_shared::WORLD_HALF;

use crate::Meshes;
use crate::components::Part;

/// 지형 격자의 반지름(m)과 칸 크기
const EXTENT: f32 = 1500.0;
const CELL: f32 = 15.0;
/// 마을 땅 가장자리부터 언덕이 오르기 시작하는 곳
const FLAT: f32 = WORLD_HALF + 3.0;

/// 지형 색 (잔디 텍스처에 곱함): 먼 산은 짙은 숲빛
pub const HILL_COLOR: Rgb = [0.70, 0.92, 0.50];

fn hash(x: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (z as u32).wrapping_mul(0xd816_3841);
    h ^= h >> 13;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0
}

fn noise(x: f32, z: f32) -> f32 {
    let (ix, iz) = (x.floor(), z.floor());
    let (fx, fz) = (x - ix, z - iz);
    let (ux, uz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
    let (ix, iz) = (ix as i32, iz as i32);
    let a = hash(ix, iz);
    let b = hash(ix + 1, iz);
    let c = hash(ix, iz + 1);
    let d = hash(ix + 1, iz + 1);
    a + (b - a) * ux + (c - a) * uz + (a - b - c + d) * ux * uz
}

fn fbm(x: f32, z: f32, octaves: u32) -> f32 {
    let (mut x, mut z) = (x, z);
    let (mut sum, mut amp) = (0.0, 0.5);
    for _ in 0..octaves {
        sum += noise(x, z) * amp;
        (x, z) = (x * 2.03 + 17.3, z * 2.03 + 9.1);
        amp *= 0.5;
    }
    sum
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 땅 높이 (m). 마을 안은 0보다 살짝 낮아 마을 땅에 가려진다.
pub fn height(x: f32, z: f32) -> f32 {
    // 네모난 마을 가장자리에서 멀어질수록
    let edge = x.abs().max(z.abs());
    let r = (x * x + z * z).sqrt();
    let hills = smoothstep(FLAT, FLAT + 70.0, edge) * (2.0 + fbm(x * 0.012, z * 0.012, 4) * 18.0);
    // 산: 능선이 날카로운 노이즈 (1 - |n|)
    let ridge = 1.0 - (fbm(x * 0.004 + 3.0, z * 0.004 + 7.0, 5) * 2.0 - 1.0).abs();
    let mountains = smoothstep(620.0, 1150.0, r) * (60.0 + ridge * ridge * 280.0);
    // 남쪽은 바다: 해변 너머로 땅이 물 밑으로 가라앉는다
    let sea = smoothstep(0.42, 0.62, z / r.max(1.0)) * smoothstep(FLAT - 80.0, FLAT, z);
    let h = (hills + mountains) * (1.0 - sea) - 6.0 * sea;
    // 해변 너머 마을 앞바다도 물 밑으로 (파도가 낮아질 때 땅이 비치지 않게)
    let offshore = smoothstep(
        terrive_shared::city::SEA_Z + 4.0,
        terrive_shared::city::SEA_Z + 20.0,
        z,
    );
    if edge < FLAT {
        -0.05 - 3.0 * offshore
    } else {
        h.min(-0.05 - 3.0 * offshore + h.max(0.0) * (1.0 - offshore))
    }
}

fn normal(x: f32, z: f32) -> Vec3 {
    let e = CELL * 0.5;
    let dx = height(x + e, z) - height(x - e, z);
    let dz = height(x, z + e) - height(x, z - e);
    let n = Vec3::new(-dx, 2.0 * e, -dz);
    n * (1.0 / n.length())
}

/// 지형 메시 (월드 좌표 그대로)
pub fn mesh() -> MeshData {
    let n = (EXTENT * 2.0 / CELL) as i32;
    let at = |i: i32| -EXTENT + i as f32 * CELL;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            let (x, z) = (at(i), at(j));
            // 마을 땅 가장자리에 격자 선을 맞춰 언덕이 땅 밑으로 파고들지 않게
            let snap = |v: f32| {
                if (v.abs() - FLAT).abs() < CELL * 0.5 {
                    FLAT * v.signum()
                } else {
                    v
                }
            };
            let (x, z) = (snap(x), snap(z));
            positions.push(Vec3::new(x, height(x, z), z));
            normals.push(normal(x, z));
        }
    }
    let row = (n + 1) as u32;
    let mut indices = Vec::new();
    for j in 0..n as u32 {
        for i in 0..n as u32 {
            let a = j * row + i;
            let (b, c, d) = (a + 1, a + row, a + row + 1);
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    MeshData::from_triangles(positions, Some(normals), indices).expect("지형 메시")
}

/// 언덕 위 숲: 소나무와 둥근 나무 (월드 좌표, 한 그루씩 부품 묶음)
pub fn forest(meshes: &Meshes) -> Vec<(Vec3, Vec<Part>)> {
    // 사진 잎에 곱하는 색: 멀리서 짙은 숲빛
    const GREENS: [Rgb; 3] = [[0.62, 0.78, 0.62], [0.72, 0.85, 0.66], [0.55, 0.7, 0.6]];
    let mut rng = Rng::new(0x666f_7265_7374);
    let mut out = Vec::new();
    while out.len() < 3600 {
        let x = rng.range(-1100.0, 1100.0);
        let z = rng.range(-1100.0, 1100.0);
        let edge = x.abs().max(z.abs());
        // 도시 가장자리 바로 밖은 비워 두고, 숲은 무리 지어 난다 (바다와 높은 산꼭대기는 빼고)
        if edge < FLAT + 14.0
            || fbm(x * 0.012 + 40.0, z * 0.012, 3) < 0.5
            || !(1.0..140.0).contains(&height(x, z))
        {
            continue;
        }
        let at = Vec3::new(x, height(x, z) - 0.3, z);
        let s = rng.range(0.6, 1.1);
        let green = GREENS[rng.next_u64() as usize % GREENS.len()];
        // 높은 곳은 침엽수, 낮은 곳은 활엽수가 많다
        let conifer = rng.next_f32() < 0.35 + height(x, z) / 120.0;
        let kind = if conifer { 0 } else { 2 } + (rng.next_u64() % 2) as usize;
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        let trunk = Part {
            mesh: meshes.cylinder,
            local: Mat4::from_trs(Vec3::Y * s * 1.6, 0.0, Vec3::new(0.3 * s, 3.2 * s, 0.3 * s)),
            color: [0.35, 0.28, 0.22],
            outline: false,
            night: Default::default(),
            surface: terrive_render::Surface::Solid,
            material: terrive_render::Material::Bark,
        };
        let crown = Part {
            mesh: meshes.far_trees[kind],
            local: Mat4::from_trs(Vec3::ZERO, yaw, Vec3::splat(s)),
            color: green,
            outline: false,
            night: Default::default(),
            surface: terrive_render::Surface::Foliage,
            material: terrive_render::Material::Foliage,
        };
        out.push((at, vec![trunk, crown]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn town_stays_flat_and_mountains_rise() {
        for x in [-WORLD_HALF, 0.0, WORLD_HALF] {
            for z in [-WORLD_HALF, 0.0, WORLD_HALF] {
                assert!(height(x, z) <= 0.0, "마을 안 ({x}, {z})");
            }
        }
        let far = (0..16)
            .map(|k| {
                let a = k as f32 / 16.0 * std::f32::consts::TAU;
                height(a.cos() * 1300.0, a.sin() * 1300.0)
            })
            .fold(0.0f32, f32::max);
        assert!(far > 80.0, "먼 산 높이 {far}");
        // 남쪽 먼바다는 물 밑
        assert!(height(0.0, 900.0) < -1.0);
    }
}
