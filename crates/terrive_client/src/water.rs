//! 물가: 호수·연못·바다의 물 메시와 물가 모래.
//!
//! 물 메시는 정점마다 물가까지의 거리(m)를 텍스처 좌표 u에 담는다 (v는 물의 종류 표시).
//! 셰이더가 이 거리로 얕은 물빛, 물가에 부서지는 물거품, 밀려오는 파도를 그린다.
//! 호수·연못의 물가는 둥글지 않고 조금씩 들쭉날쭉하다 (충돌 원보다 안쪽으로만: 물에 걸어 들어가지 않게).

use std::f32::consts::TAU;

use terrive_math::Vec3;
use terrive_render::MeshData;

/// 텍스처 좌표 v: 물가 거리를 담은 물 (셰이더 toon.wgsl과 같은 값)
pub const LAKE_WATER: f32 = 6.0;
pub const SEA_WATER: f32 = 7.0;
/// 물 높이 (땅 위)
pub const WATER_Y: f32 = 0.05;

fn hash(i: i32, salt: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 / 65535.0
}

/// 둘레를 따라 매끈하게 이어지는 잡음 (0~1, 한 바퀴 돌면 처음과 같다)
fn around(angle: f32, lobes: i32, salt: u32) -> f32 {
    let x = angle / TAU * lobes as f32;
    let i = x.floor() as i32;
    let f = x - x.floor();
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash(i.rem_euclid(lobes), salt);
    let b = hash((i + 1).rem_euclid(lobes), salt);
    a + (b - a) * u
}

/// 들쭉날쭉한 물가 반지름: 충돌 반지름 r보다 최대 `inset`만큼 안쪽
pub fn shore_radius(r: f32, inset: f32, angle: f32, salt: u32) -> f32 {
    let n = around(angle, 7, salt) * 0.65 + around(angle, 17, salt + 1) * 0.35;
    r - inset * n
}

fn grid(
    rows: &[f32],
    cols: usize,
    vertex: impl Fn(f32, usize) -> (Vec3, [f32; 2], [f32; 3]),
    closed: bool,
) -> MeshData {
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut colors = Vec::new();
    for &row in rows {
        for c in 0..cols {
            let (p, uv, color) = vertex(row, c);
            positions.push(p);
            uvs.push(uv);
            colors.push(color);
        }
    }
    let mut indices = Vec::new();
    let span = if closed { cols } else { cols - 1 };
    for r in 0..rows.len() - 1 {
        for c in 0..span {
            let c1 = (c + 1) % cols;
            let a = (r * cols + c) as u32;
            let b = (r * cols + c1) as u32;
            let d = ((r + 1) * cols + c) as u32;
            let e = ((r + 1) * cols + c1) as u32;
            for [i, j, k] in [[a, d, b], [b, d, e]] {
                // 앞면이 위를 보게 (셰이더가 뒷면을 버린다)
                let [pi, pj, pk] = [i, j, k].map(|v| positions[v as usize]);
                let up = (pj - pi).cross(pk - pi).y >= 0.0;
                indices.extend_from_slice(&if up { [i, j, k] } else { [i, k, j] });
            }
        }
    }
    let normals = vec![Vec3::Y; positions.len()];
    let mesh = MeshData::from_triangles(positions, Some(normals), indices).expect("물 메시");
    let mesh = mesh.with_uvs(uvs).expect("물 텍스처 좌표");
    mesh.with_colors(colors).expect("물 정점 색")
}

/// 둘레 칸 수 (반지름에 비례, 1m쯤마다)
fn segments(r: f32) -> usize {
    ((TAU * r / 1.2).ceil() as usize).clamp(48, 320)
}

/// 호수·연못 물: 가운데에서 들쭉날쭉한 물가까지 고리 여러 겹
pub fn pond_water(r: f32, inset: f32, salt: u32) -> MeshData {
    let segs = segments(r);
    // 물가 가까이 촘촘히 (물거품이 매끈하게), 가운데로 갈수록 듬성듬성
    let rows: Vec<f32> = [
        0.0, 0.3, 0.55, 0.72, 0.82, 0.88, 0.92, 0.95, 0.97, 0.985, 1.0,
    ]
    .iter()
    .map(|t| 1.0 - t)
    .rev()
    .collect();
    grid(
        &rows,
        segs,
        |t, c| {
            let a = c as f32 / segs as f32 * TAU;
            let edge = shore_radius(r, inset, a, salt);
            // t: 물가에서 가운데 쪽으로 (0 물가, 1 가운데)
            let rr = edge * (1.0 - t);
            let p = Vec3::new(a.cos() * rr, WATER_Y, a.sin() * rr);
            (p, [edge - rr, LAKE_WATER], [1.0; 3])
        },
        true,
    )
}

/// 물가 모래: 물 밑에서 시작해 풀밭 쪽으로 `width`만큼. 물에 닿은 쪽은 젖어 짙다
pub fn pond_bank(r: f32, inset: f32, width: f32, salt: u32) -> MeshData {
    let segs = segments(r + width);
    let rows = [-1.2, -0.4, 0.0, 0.35, 0.8, 1.4, 2.2, 3.2, 4.5, 6.0];
    let rows: Vec<f32> = rows
        .iter()
        .copied()
        .filter(|d| *d <= width)
        .chain([width])
        .collect();
    let mut rows = rows;
    rows.dedup();
    grid(
        &rows,
        segs,
        |d, c| {
            let a = c as f32 / segs as f32 * TAU;
            let edge = shore_radius(r, inset, a, salt);
            // 바깥 가장자리도 들쭉날쭉해 풀밭과 만나는 선이 동그랗지 않게
            let out = around(a, 23, salt + 5) * 0.4 * (d / width).clamp(0.0, 1.0);
            let rr = edge + d + out;
            let wet = 1.0 - smooth(0.0, 1.6, d);
            let dry = [1.0, 0.97, 0.9];
            let damp = [0.62, 0.58, 0.52];
            let color = std::array::from_fn(|k| dry[k] + (damp[k] - dry[k]) * wet);
            (
                Vec3::new(a.cos() * rr, 0.02, a.sin() * rr),
                [rr * 0.25, a * r * 0.25],
                color,
            )
        },
        true,
    )
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 바다 물가 띠: 물가(z = 0)에서 바다 쪽으로 `depth`만큼, 폭 ±`half`.
/// 물가 가까이 촘촘해 파도가 매끈하게 밀려온다
pub fn sea_strip(half: f32, depth: f32) -> MeshData {
    let mut rows = Vec::new();
    let mut d = 0.0;
    while d < depth {
        rows.push(d);
        d += if d < 6.0 {
            0.35
        } else if d < 30.0 {
            1.0
        } else {
            4.0
        };
    }
    rows.push(depth);
    let step = 2.0;
    let cols = (half * 2.0 / step).ceil() as usize + 1;
    grid(
        &rows,
        cols,
        |d, c| {
            let x = -half + c as f32 * step;
            (Vec3::new(x, WATER_Y, d), [d, SEA_WATER], [1.0; 3])
        },
        false,
    )
}

/// 해변 모래밭: 길 쪽(z = 0)에서 물가(z = depth)까지. 물가로 갈수록 젖어 짙고 매끈하다
pub fn beach(half: f32, depth: f32) -> MeshData {
    let mut rows: Vec<f32> = (0..=((depth - 6.0) / 2.0) as usize)
        .map(|i| i as f32 * 2.0)
        .collect();
    let mut z = rows.last().copied().unwrap_or(0.0);
    while z < depth {
        z = (z + 0.5).min(depth);
        rows.push(z);
    }
    // 물 밑으로 조금 더 (파도가 빠질 때 모래가 비친다)
    rows.push(depth + 2.0);
    let step = 4.0;
    let cols = (half * 2.0 / step).ceil() as usize + 1;
    grid(
        &rows,
        cols,
        |z, c| {
            let x = -half + c as f32 * step;
            let to_sea = depth - z;
            let wet = 1.0 - smooth(0.6, 6.0, to_sea);
            // 마른 모래도 군데군데 얼룩 (바람에 쓸린 결)
            let blot = 0.94 + 0.08 * hash((x * 0.13) as i32 * 31 + (z * 0.2) as i32, 9);
            let dry = [blot, blot * 0.98, blot * 0.94];
            let damp = [0.5, 0.43, 0.34];
            let color = std::array::from_fn(|k| dry[k] + (damp[k] - dry[k]) * wet);
            (Vec3::new(x, 0.01, z), [x * 0.25, z * 0.25], color)
        },
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shore_stays_inside_the_collision_circle() {
        for i in 0..720 {
            let a = i as f32 / 720.0 * TAU;
            let s = shore_radius(52.0, 1.5, a, 3);
            assert!((50.5..=52.0).contains(&s), "{s}");
        }
        // 한 바퀴 돌면 이어진다
        assert!((shore_radius(52.0, 1.5, 0.0, 3) - shore_radius(52.0, 1.5, TAU, 3)).abs() < 1e-3);
    }

    #[test]
    fn water_knows_how_far_the_shore_is() {
        let m = sea_strip(10.0, 40.0);
        assert!(m.vertex_count() > 100);
        let m = pond_water(6.0, 0.5, 1);
        assert!(m.vertex_count() > 100);
    }
}
