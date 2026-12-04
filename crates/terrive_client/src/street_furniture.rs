//! 길가 물건의 모양: 세워 둔 차, 벤치, 쓰레기통, 도시 가로등, 연석.
//!
//! 자리는 공용 지도(`terrive_shared::city::StreetItem`, 충돌도 서버와 같다)에서 오고, 여기서는 생김새만 만든다.
//! 실제 크기(m)로 만든다: 차 4.4 x 1.85 x 1.45, 벤치 1.8m, 가로등 7m.

use std::f32::consts::{FRAC_PI_2, TAU};

use terrive_math::{Mat4, Vec3};
use terrive_render::{Material, MeshData, MeshId, Rgb};
use terrive_shared::city::{CAR_LENGTH, CAR_WIDTH, StreetItem, StreetItemKind};
use terrive_shared::map::Rect;

use crate::Meshes;
use crate::components::{NightLight, Part};

/// 차 색: 흰색, 은색, 검정, 짙은 회색, 남색, 짙은 빨강, 베이지, 짙은 초록
const CAR_PAINT: [Rgb; 8] = [
    [0.86, 0.86, 0.85],
    [0.55, 0.57, 0.6],
    [0.04, 0.04, 0.05],
    [0.2, 0.21, 0.23],
    [0.07, 0.11, 0.24],
    [0.38, 0.05, 0.06],
    [0.62, 0.56, 0.45],
    [0.08, 0.18, 0.12],
];
const GLASS: Rgb = [0.03, 0.035, 0.04];
const TYRE: Rgb = [0.035, 0.035, 0.035];
const RIM: Rgb = [0.6, 0.6, 0.62];
const TRIM: Rgb = [0.06, 0.06, 0.065];
const HEADLIGHT: Rgb = [0.95, 0.95, 0.9];
const TAILLIGHT: Rgb = [0.55, 0.03, 0.03];
const BENCH_IRON: Rgb = [0.12, 0.13, 0.13];
const BENCH_WOOD: Rgb = [0.95, 0.82, 0.68];
const BIN: Rgb = [0.16, 0.24, 0.2];
const POLE: Rgb = [0.42, 0.43, 0.45];
const LAMP_LIGHT: Rgb = [1.0, 0.93, 0.78];
const CURB: Rgb = [0.78, 0.77, 0.74];

/// 원기둥: 반지름 0.5, 높이 1, 가운데가 원점, 축은 y. 위아래가 막혀 있다.
pub fn cylinder(segments: u32) -> MeshData {
    let mut p = Vec::new();
    let mut n = Vec::new();
    let mut idx = Vec::new();
    for k in 0..=segments {
        let a = k as f32 / segments as f32 * TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        p.push(d * 0.5 - Vec3::Y * 0.5);
        n.push(d);
        p.push(d * 0.5 + Vec3::Y * 0.5);
        n.push(d);
    }
    for k in 0..segments {
        let i = k * 2;
        idx.extend_from_slice(&[i, i + 1, i + 2, i + 1, i + 3, i + 2]);
    }
    for (y, up) in [(0.5f32, 1.0f32), (-0.5, -1.0)] {
        let center = p.len() as u32;
        p.push(Vec3::Y * y);
        n.push(Vec3::Y * up);
        for k in 0..=segments {
            let a = k as f32 / segments as f32 * TAU;
            p.push(Vec3::new(a.cos() * 0.5, y, a.sin() * 0.5));
            n.push(Vec3::Y * up);
        }
        for k in 0..segments {
            let (a, b) = (center + 1 + k, center + 2 + k);
            if up > 0.0 {
                idx.extend_from_slice(&[center, b, a]);
            } else {
                idx.extend_from_slice(&[center, a, b]);
            }
        }
    }
    MeshData::from_triangles(p, Some(n), idx).expect("원기둥")
}

/// 차 지붕과 유리창: 아래가 넓고 위가 좁은 상자 (아래 2.5 x 1.66, 위 1.55 x 1.36, 높이 0.5, 위가 뒤로 0.25)
pub fn car_cabin() -> MeshData {
    let (bl, bw, tl, tw, h, back) = (2.5f32, 1.66f32, 1.55f32, 1.36f32, 0.5f32, -0.25f32);
    let b = |x: f32, z: f32| Vec3::new(x * bl / 2.0, 0.0, z * bw / 2.0);
    let t = |x: f32, z: f32| Vec3::new(x * tl / 2.0 + back, h, z * tw / 2.0);
    let corners = [
        b(-1.0, -1.0),
        b(1.0, -1.0),
        b(1.0, 1.0),
        b(-1.0, 1.0),
        t(-1.0, -1.0),
        t(1.0, -1.0),
        t(1.0, 1.0),
        t(-1.0, 1.0),
    ];
    // 면마다 정점을 따로 두어 각진 명암 (법선은 from_triangles가 면으로 만든다)
    let faces: [[usize; 4]; 5] = [
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
        [4, 5, 6, 7],
    ];
    let mut idx = Vec::new();
    for f in faces {
        idx.extend_from_slice(&[f[0] as u32, f[2] as u32, f[1] as u32]);
        idx.extend_from_slice(&[f[0] as u32, f[3] as u32, f[2] as u32]);
    }
    MeshData::from_triangles(corners.to_vec(), None, idx).expect("차 지붕")
}

fn piece(mesh: MeshId, at: Vec3, scale: Vec3, color: Rgb, material: Material) -> Part {
    piece_m(
        mesh,
        Mat4::from_translation(at) * Mat4::from_scale(scale),
        color,
        material,
    )
}

fn piece_m(mesh: MeshId, local: Mat4, color: Rgb, material: Material) -> Part {
    Part {
        mesh,
        local,
        color,
        outline: false,
        night: NightLight::None,
        surface: Default::default(),
        material,
    }
}

/// 세워 둔 차: 앞이 +x
fn car_parts(meshes: &Meshes, color: u8) -> Vec<Part> {
    let paint = CAR_PAINT[color as usize % CAR_PAINT.len()];
    let (l, w) = (CAR_LENGTH, CAR_WIDTH);
    let mut parts = vec![
        // 몸통: 아래는 범퍼까지 넓고, 허리선 위로 살짝 좁다
        piece(
            meshes.cube,
            Vec3::Y * 0.6,
            Vec3::new(l - 0.1, 0.5, w),
            paint,
            Material::Metal,
        ),
        piece(
            meshes.cube,
            Vec3::new(-0.05, 0.92, 0.0),
            Vec3::new(l - 0.35, 0.16, w - 0.08),
            paint,
            Material::Metal,
        ),
        // 유리 지붕 (차창) + 칠한 지붕판
        piece(
            meshes.car_cabin,
            Vec3::new(-0.15, 1.0, 0.0),
            Vec3::ONE,
            GLASS,
            Material::Metal,
        ),
        piece(
            meshes.cube,
            Vec3::new(-0.4, 1.51, 0.0),
            Vec3::new(1.4, 0.04, 1.3),
            paint,
            Material::Metal,
        ),
        // 앞뒤 범퍼와 문 아래 띠
        piece(
            meshes.cube,
            Vec3::new(l / 2.0 - 0.02, 0.45, 0.0),
            Vec3::new(0.12, 0.22, w - 0.05),
            TRIM,
            Material::Plain,
        ),
        piece(
            meshes.cube,
            Vec3::new(-l / 2.0 + 0.02, 0.45, 0.0),
            Vec3::new(0.12, 0.22, w - 0.05),
            TRIM,
            Material::Plain,
        ),
        piece(
            meshes.cube,
            Vec3::Y * 0.37,
            Vec3::new(l - 1.6, 0.1, w + 0.02),
            TRIM,
            Material::Plain,
        ),
    ];
    for z in [-1.0f32, 1.0] {
        // 전조등·후미등
        parts.push(piece(
            meshes.cube,
            Vec3::new(l / 2.0 - 0.02, 0.78, z * (w / 2.0 - 0.28)),
            Vec3::new(0.06, 0.12, 0.34),
            HEADLIGHT,
            Material::Metal,
        ));
        parts.push(piece(
            meshes.cube,
            Vec3::new(-l / 2.0 + 0.02, 0.8, z * (w / 2.0 - 0.25)),
            Vec3::new(0.06, 0.1, 0.4),
            TAILLIGHT,
            Material::Metal,
        ));
        // 옆거울
        parts.push(piece(
            meshes.cube,
            Vec3::new(0.75, 1.12, z * (w / 2.0 + 0.08)),
            Vec3::new(0.12, 0.1, 0.16),
            paint,
            Material::Metal,
        ));
        for x in [-1.0f32, 1.0] {
            let at = Vec3::new(x * 1.38, 0.33, z * (w / 2.0 - 0.14));
            let axis = Mat4::from_rotation_x(FRAC_PI_2);
            parts.push(piece_m(
                meshes.cylinder,
                Mat4::from_translation(at) * axis * Mat4::from_scale(Vec3::new(0.66, 0.24, 0.66)),
                TYRE,
                Material::Plain,
            ));
            parts.push(piece_m(
                meshes.cylinder,
                Mat4::from_translation(at + Vec3::Z * z * 0.01)
                    * axis
                    * Mat4::from_scale(Vec3::new(0.4, 0.25, 0.4)),
                RIM,
                Material::Metal,
            ));
        }
    }
    parts
}

/// 벤치: 앞(앉는 쪽)이 +z. 무쇠 다리 둘에 나무 살.
fn bench_parts(meshes: &Meshes) -> Vec<Part> {
    let mut parts = Vec::new();
    for x in [-0.78f32, 0.78] {
        parts.push(piece(
            meshes.cube,
            Vec3::new(x, 0.22, 0.02),
            Vec3::new(0.06, 0.44, 0.5),
            BENCH_IRON,
            Material::Metal,
        ));
        parts.push(piece_m(
            meshes.cube,
            Mat4::from_translation(Vec3::new(x, 0.68, -0.24))
                * Mat4::from_rotation_x(-0.2)
                * Mat4::from_scale(Vec3::new(0.06, 0.5, 0.06)),
            BENCH_IRON,
            Material::Metal,
        ));
    }
    for k in 0..3 {
        parts.push(piece(
            meshes.cube,
            Vec3::new(0.0, 0.45, 0.17 - k as f32 * 0.15),
            Vec3::new(1.8, 0.04, 0.12),
            BENCH_WOOD,
            Material::Wood,
        ));
    }
    for k in 0..2 {
        parts.push(piece_m(
            meshes.cube,
            Mat4::from_translation(Vec3::new(
                0.0,
                0.62 + k as f32 * 0.18,
                -0.25 - k as f32 * 0.035,
            )) * Mat4::from_rotation_x(-0.2)
                * Mat4::from_scale(Vec3::new(1.8, 0.12, 0.035)),
            BENCH_WOOD,
            Material::Wood,
        ));
    }
    parts
}

fn bin_parts(meshes: &Meshes) -> Vec<Part> {
    vec![
        piece(
            meshes.cylinder,
            Vec3::Y * 0.42,
            Vec3::new(0.52, 0.84, 0.52),
            BIN,
            Material::Metal,
        ),
        piece(
            meshes.cylinder,
            Vec3::Y * 0.87,
            Vec3::new(0.56, 0.06, 0.56),
            TRIM,
            Material::Metal,
        ),
    ]
}

/// 도시 가로등: 7m 기둥에서 팔이 +x(차도 쪽)로 뻗고, 납작한 등이 아래를 비춘다
pub fn city_lamp_parts(meshes: &Meshes) -> Vec<Part> {
    let mut light = piece(
        meshes.cube,
        Vec3::new(1.65, 6.88, 0.0),
        Vec3::new(0.62, 0.03, 0.24),
        LAMP_LIGHT,
        Material::Plain,
    );
    light.night = NightLight::Lamp;
    vec![
        piece(
            meshes.cylinder,
            Vec3::Y * 0.3,
            Vec3::new(0.3, 0.6, 0.3),
            POLE,
            Material::Metal,
        ),
        piece(
            meshes.cylinder,
            Vec3::Y * 3.5,
            Vec3::new(0.16, 7.0, 0.16),
            POLE,
            Material::Metal,
        ),
        piece(
            meshes.cube,
            Vec3::new(0.85, 6.98, 0.0),
            Vec3::new(1.7, 0.07, 0.07),
            POLE,
            Material::Metal,
        ),
        piece(
            meshes.cube,
            Vec3::new(1.65, 6.95, 0.0),
            Vec3::new(0.72, 0.1, 0.3),
            POLE,
            Material::Metal,
        ),
        light,
    ]
}

/// 가로등 팔이 가장 가까운 차도 쪽을 보게 하는 방향 (yaw)
pub fn lamp_yaw(p: Vec3, streets: &[Rect]) -> Option<f32> {
    let dist = |s: &Rect| {
        let dx = (s.min_x - p.x).max(p.x - s.max_x).max(0.0);
        let dz = (s.min_z - p.z).max(p.z - s.max_z).max(0.0);
        dx * dx + dz * dz
    };
    let s = streets.iter().min_by(|a, b| dist(a).total_cmp(&dist(b)))?;
    if dist(s) > 25.0 {
        return None;
    }
    let c = s.center();
    let along_x = s.width() > s.depth();
    let dir = if along_x {
        Vec3::new(0.0, 0.0, (c.z - p.z).signum())
    } else {
        Vec3::new((c.x - p.x).signum(), 0.0, 0.0)
    };
    // from_rotation_y(yaw)는 +x를 (cos, 0, -sin)으로 돌린다
    Some((-dir.z).atan2(dir.x))
}

pub fn item_parts(item: &StreetItem, meshes: &Meshes) -> Vec<Part> {
    match item.kind {
        StreetItemKind::Car(c) => car_parts(meshes, c),
        StreetItemKind::Bench => bench_parts(meshes),
        StreetItemKind::Bin => bin_parts(meshes),
    }
}

/// 연석: 차도 긴 두 변을 따라 (다른 길과 만나는 교차로 구간은 비운다)
pub fn curb_parts(street: &Rect, streets: &[Rect], meshes: &Meshes) -> Vec<Part> {
    let along_x = street.width() > street.depth();
    let c = street.center();
    let mut parts = Vec::new();
    for side in [-1.0f32, 1.0] {
        let edge = if along_x {
            if side > 0.0 {
                street.max_z
            } else {
                street.min_z
            }
        } else if side > 0.0 {
            street.max_x
        } else {
            street.min_x
        };
        let (lo, hi) = if along_x {
            (street.min_x, street.max_x)
        } else {
            (street.min_z, street.max_z)
        };
        // 이 변을 가로지르는 다른 길의 구간
        let mut cuts: Vec<(f32, f32)> = streets
            .iter()
            .filter(|o| *o != street)
            .filter_map(|o| {
                let (a0, a1, b0, b1) = if along_x {
                    (o.min_z, o.max_z, o.min_x, o.max_x)
                } else {
                    (o.min_x, o.max_x, o.min_z, o.max_z)
                };
                (edge > a0 - 0.01 && edge < a1 + 0.01 && b1 > lo && b0 < hi)
                    .then_some((b0 - 0.2, b1 + 0.2))
            })
            .collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut start = lo;
        let mut runs = Vec::new();
        for (a, b) in cuts {
            if a > start {
                runs.push((start, a));
            }
            start = start.max(b);
        }
        if hi > start {
            runs.push((start, hi));
        }
        for (a, b) in runs {
            let len = b - a;
            if len < 0.5 {
                continue;
            }
            let mid = (a + b) / 2.0;
            let off = edge + side * 0.08;
            let (at, size) = if along_x {
                (
                    Vec3::new(mid - c.x, 0.07, off - c.z),
                    Vec3::new(len, 0.14, 0.16),
                )
            } else {
                (
                    Vec3::new(off - c.x, 0.07, mid - c.z),
                    Vec3::new(0.16, 0.14, len),
                )
            };
            parts.push(piece(meshes.cube, at, size, CURB, Material::Concrete));
        }
    }
    parts
}
