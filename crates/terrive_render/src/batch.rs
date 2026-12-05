//! 그릴 목록 정리: 보이지 않는 것은 빼고(절두체 컬링), 같은 메시끼리 묶어
//! 한 번의 그리기 호출로 여러 개를 그린다(인스턴싱).

use terrive_math::{Mat4, Vec3};

use crate::{Draw, MeshData};

/// 메시를 감싸는 공 (메시 좌표)
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bounds {
    pub center: Vec3,
    pub radius: f32,
}

impl Bounds {
    pub fn of(mesh: &MeshData) -> Bounds {
        let Some((lo, hi)) = mesh.bounds() else {
            return Bounds {
                center: Vec3::ZERO,
                radius: 0.0,
            };
        };
        let center = (lo + hi) * 0.5;
        let radius = mesh
            .positions()
            .iter()
            .map(|p| (*p - center).length())
            .fold(0.0, f32::max);
        Bounds { center, radius }
    }

    /// 변환한 뒤의 공 (늘린 방향 중 가장 큰 배율로 반지름을 키운다)
    fn transformed(&self, m: &Mat4) -> (Vec3, f32) {
        let c = &m.cols;
        let axis = |i: usize| Vec3::new(c[i][0], c[i][1], c[i][2]).length();
        let scale = axis(0).max(axis(1)).max(axis(2));
        (m.transform_point(self.center), self.radius * scale)
    }
}

/// 보이는 공간 (평면 여섯 개, 안쪽이 양수)
pub(crate) struct Frustum {
    planes: [[f32; 4]; 6],
}

impl Frustum {
    /// 투영×시점 행렬에서 평면을 뽑는다 (깊이 0~1 규칙)
    pub fn from_view_proj(m: &Mat4) -> Frustum {
        let c = &m.cols;
        let row = |r: usize| [c[0][r], c[1][r], c[2][r], c[3][r]];
        let (r0, r1, r2, r3) = (row(0), row(1), row(2), row(3));
        let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
        let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
        let planes = [
            add(r3, r0),
            sub(r3, r0),
            add(r3, r1),
            sub(r3, r1),
            r2,
            sub(r3, r2),
        ]
        .map(|p| {
            let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-12);
            [p[0] / len, p[1] / len, p[2] / len, p[3] / len]
        });
        Frustum { planes }
    }

    pub fn sees(&self, center: Vec3, radius: f32) -> bool {
        self.planes
            .iter()
            .all(|p| p[0] * center.x + p[1] * center.y + p[2] * center.z + p[3] >= -radius)
    }
}

/// 한 번의 그리기 호출: 인스턴스 버퍼의 [first, first+count) 를 이 메시로
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Batch {
    pub mesh: usize,
    pub first: u32,
    pub count: u32,
    pub outline: bool,
    /// 만화풍 재질: 외곽선 설정과 상관없이 외곽선을 그린다
    pub toon: bool,
}

/// `draws` 가운데 `keep`을 통과하고 보이는 것의 번호를 메시·외곽선 순으로 `order`에 더하고,
/// 같은 메시·외곽선끼리 이어진 묶음을 `batches`에 더한다. 묶음 번호는 `order`의 위치다.
fn rank(d: &Draw) -> u8 {
    use crate::Material as M;
    match d.material {
        M::Grass | M::Dirt | M::Cobble | M::Sand | M::Asphalt | M::Paving => 2,
        _ if d.surface == crate::Surface::Water => 3,
        M::Blades | M::Foliage | M::Leaves => 1,
        _ => 0,
    }
}

/// 먼 거리 단순화: 메시마다 (이 거리부터, 바꿔 그릴 메시) 단계들
pub(crate) struct Lod<'a> {
    pub eye: Vec3,
    pub levels: &'a [Vec<(f32, usize)>],
    /// 거리 배율 (작을수록 가까이에서부터 단순화)
    pub scale: f32,
}

impl Lod<'_> {
    #[cfg(test)]
    pub const NONE: Lod<'static> = Lod {
        eye: Vec3::ZERO,
        levels: &[],
        scale: 1.0,
    };

    fn mesh(&self, mesh: usize, center: Vec3) -> usize {
        let Some(levels) = self.levels.get(mesh).filter(|l| !l.is_empty()) else {
            return mesh;
        };
        let d = center - self.eye;
        let d2 = d.dot(d);
        levels
            .iter()
            .rev()
            .find(|(at, _)| d2 > (at * self.scale) * (at * self.scale))
            .map_or(mesh, |(_, m)| *m)
    }
}

pub(crate) fn build(
    draws: &[Draw],
    bounds: &[Bounds],
    frustum: &Frustum,
    keep: impl Fn(&Draw) -> bool,
    lod: &Lod,
    order: &mut Vec<u32>,
    batches: &mut Vec<Batch>,
) {
    // (그릴 메시, draws 번호)
    let mut picked: Vec<(u32, u32)> = Vec::new();
    for (i, d) in draws.iter().enumerate() {
        if !keep(d) {
            continue;
        }
        let (center, radius) = bounds[d.mesh.0].transformed(&d.transform);
        if frustum.sees(center, radius) {
            picked.push((lod.mesh(d.mesh.0, center) as u32, i as u32));
        }
    }
    // 그리는 순서: 건물·사람·물건 → 풀·잎 → 땅·물 (넓고 비싼 땅이 앞의 것에 가려진 곳은 깊이 검사로 건너뛴다)
    picked.sort_unstable_by_key(|(mesh, i)| {
        let d = &draws[*i as usize];
        (rank(d), *mesh, d.outline, d.material.is_toon())
    });
    let start = order.len();
    for (k, (mesh, i)) in picked.iter().enumerate() {
        let at = start + k;
        order.push(*i);
        let d = &draws[*i as usize];
        match batches.last_mut() {
            Some(b)
                if b.mesh == *mesh as usize
                    && b.outline == d.outline
                    && b.toon == d.material.is_toon()
                    && (b.first + b.count) as usize == at =>
            {
                b.count += 1
            }
            _ => batches.push(Batch {
                mesh: *mesh as usize,
                first: at as u32,
                count: 1,
                outline: d.outline,
                toon: d.material.is_toon(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshId;

    fn draw(mesh: usize, x: f32, outline: bool) -> Draw {
        Draw {
            mesh: MeshId(mesh),
            transform: Mat4::from_translation(Vec3::new(x, 0.0, -10.0)),
            color: [1.0; 3],
            outline,
            glow: 0.0,
            surface: crate::Surface::Solid,
            material: crate::Material::Plain,
            skin: None,
        }
    }

    fn camera() -> Frustum {
        let proj = Mat4::perspective_rh(1.0, 1.0, 0.1, 100.0);
        let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0), Vec3::Y);
        Frustum::from_view_proj(&(proj * view))
    }

    #[test]
    fn frustum_keeps_in_front_drops_behind_and_far_side() {
        let f = camera();
        assert!(f.sees(Vec3::new(0.0, 0.0, -10.0), 0.5));
        assert!(!f.sees(Vec3::new(0.0, 0.0, 10.0), 0.5));
        assert!(!f.sees(Vec3::new(50.0, 0.0, -10.0), 0.5));
        // 가장자리에 걸친 큰 물체는 남긴다
        assert!(f.sees(Vec3::new(7.0, 0.0, -10.0), 3.0));
        assert!(!f.sees(Vec3::new(0.0, 0.0, -200.0), 1.0));
    }

    #[test]
    fn groups_same_mesh_and_outline() {
        let unit = Bounds {
            center: Vec3::ZERO,
            radius: 0.9,
        };
        let draws = [
            draw(1, 0.0, true),
            draw(0, 1.0, true),
            draw(1, 2.0, true),
            draw(1, 500.0, true), // 화면 밖
            draw(1, -1.0, false),
            draw(0, -2.0, true),
        ];
        let (mut order, mut batches) = (Vec::new(), Vec::new());
        build(
            &draws,
            &[unit, unit],
            &camera(),
            |_| true,
            &Lod::NONE,
            &mut order,
            &mut batches,
        );
        assert_eq!(order.len(), 5);
        assert_eq!(batches.len(), 3);
        let total: u32 = batches.iter().map(|b| b.count).sum();
        assert_eq!(total, 5);
        for b in &batches {
            for i in &order[b.first as usize..(b.first + b.count) as usize] {
                assert_eq!(draws[*i as usize].mesh.0, b.mesh);
                assert_eq!(draws[*i as usize].outline, b.outline);
            }
        }
        // 두 번째 목록은 앞 목록 뒤에 이어 붙는다
        let before = order.len() as u32;
        build(
            &draws,
            &[unit, unit],
            &camera(),
            |d| !d.outline,
            &Lod::NONE,
            &mut order,
            &mut batches,
        );
        assert_eq!(batches.last().unwrap().first, before);
        assert_eq!(batches.last().unwrap().count, 1);
    }

    #[test]
    fn bounds_grow_with_scale() {
        let b = Bounds {
            center: Vec3::new(0.0, 0.5, 0.0),
            radius: 1.0,
        };
        let m = Mat4::from_translation(Vec3::new(3.0, 0.0, 0.0))
            * Mat4::from_scale(Vec3::new(1.0, 4.0, 2.0));
        let (c, r) = b.transformed(&m);
        assert!((c.x - 3.0).abs() < 1e-5 && (c.y - 2.0).abs() < 1e-5);
        assert!((r - 4.0).abs() < 1e-5);
    }

    #[test]
    fn far_things_use_simpler_meshes() {
        let unit = Bounds {
            center: Vec3::ZERO,
            radius: 0.9,
        };
        let draws = [draw(0, 0.0, false), {
            let mut d = draw(0, 0.0, false);
            d.transform = Mat4::from_translation(Vec3::new(0.0, 0.0, -60.0));
            d
        }];
        let levels = vec![vec![(30.0, 1usize)], Vec::new()];
        let lod = Lod {
            eye: Vec3::ZERO,
            levels: &levels,
            scale: 1.0,
        };
        let (mut order, mut batches) = (Vec::new(), Vec::new());
        build(
            &draws,
            &[unit, unit],
            &camera(),
            |_| true,
            &lod,
            &mut order,
            &mut batches,
        );
        let mut meshes: Vec<usize> = batches.iter().map(|b| b.mesh).collect();
        meshes.sort();
        assert_eq!(
            meshes,
            vec![0, 1],
            "가까운 것은 그대로, 먼 것은 단순한 메시"
        );
    }
}
