//! 길가의 간단한 모양과 자리: 원기둥, 연석, 가로등이 보는 쪽 (차·벤치 같은 물건은 `props`).
//!
//! 자리는 공용 지도(`terrive_shared::city::StreetItem`, 충돌도 서버와 같다)에서 오고, 여기서는 생김새만 만든다.
//! 실제 크기(m)로 만든다: 차 4.4 x 1.85 x 1.45, 벤치 1.8m, 가로등 7m.

use std::f32::consts::TAU;

use terrive_math::{Mat4, Vec3};
use terrive_render::{Material, MeshData, MeshId, Rgb};
use terrive_shared::map::Rect;

use crate::Meshes;
use crate::components::{NightLight, Part};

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
