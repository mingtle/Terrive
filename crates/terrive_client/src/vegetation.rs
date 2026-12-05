//! 촘촘한 풀밭, 들꽃: 코드로 만드는 식물 메시 (나무는 `trees.rs`).
//!
//! - 풀 조각: 2m 네모 안에 휘어진 풀잎 수십 장. 마을 잔디 위에 수천 조각을 깔아 (GPU 인스턴싱) 수십만 장이 된다.
//!   풀잎은 양면이고 법선이 거의 위를 향해 땅과 같은 빛을 받는다 (풀밭이 땅에서 자연스럽게 솟은 것처럼).
//! - 들꽃 조각: 가는 줄기 끝에 꽃잎 다섯 장. 색은 그릴 때 정한다.

use std::f32::consts::TAU;

use terrive_core::Rng;
use terrive_math::Vec3;
use terrive_render::MeshData;

/// 풀 조각 한 변 (m)
pub const PATCH: f32 = 2.0;
/// 풀 조각 하나에 풀잎 수
const BLADES_PER_PATCH: usize = 150;

#[derive(Default)]
struct Builder {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    indices: Vec<u32>,
}

impl Builder {
    fn vertex(&mut self, p: Vec3, n: Vec3) -> u32 {
        self.positions.push(p);
        self.normals.push(n);
        self.positions.len() as u32 - 1
    }

    /// 양면 삼각형 (앞뒤 법선을 따로)
    fn tri2(&mut self, p: [Vec3; 3], front: Vec3, back: Vec3) {
        let a = self.vertex(p[0], front);
        let b = self.vertex(p[1], front);
        let c = self.vertex(p[2], front);
        self.indices.extend_from_slice(&[a, b, c]);
        let a = self.vertex(p[0], back);
        let b = self.vertex(p[1], back);
        let c = self.vertex(p[2], back);
        self.indices.extend_from_slice(&[a, c, b]);
    }

    fn quad2(&mut self, p: [Vec3; 4], front: Vec3, back: Vec3) {
        self.tri2([p[0], p[1], p[2]], front, back);
        self.tri2([p[0], p[2], p[3]], front, back);
    }

    fn build(self) -> MeshData {
        MeshData::from_triangles(self.positions, Some(self.normals), self.indices)
            .expect("식물 메시")
    }
}

fn norm(v: Vec3) -> Vec3 {
    v * (1.0 / v.length().max(1e-6))
}

/// 휘어진 풀잎 한 장: 뿌리 둘, 가운데 둘, 끝 하나
fn blade(b: &mut Builder, root: Vec3, yaw: f32, width: f32, height: f32, bend: f32) {
    let face = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    let side = Vec3::new(-face.z, 0.0, face.x);
    let lean = face * bend;
    let mid = root + Vec3::Y * (height * 0.55) + lean * 0.3;
    let tip = root + Vec3::Y * height + lean;
    let base = [root - side * (width * 0.5), root + side * (width * 0.5)];
    let middle = [mid + side * (width * 0.38), mid - side * (width * 0.38)];
    // 풀밭이 땅처럼 빛을 받도록 법선은 거의 위로
    let front = norm(Vec3::Y + face * 0.45);
    let back = norm(Vec3::Y - face * 0.45);
    b.quad2([base[0], base[1], middle[0], middle[1]], front, back);
    b.tri2([middle[1], middle[0], tip], front, back);
}

/// 풀 조각 (가운데 원점, 2m 네모). `seed`마다 다른 모양.
pub fn grass_patch(seed: u64) -> MeshData {
    grass_patch_lod(seed, 0)
}

/// 멀리서 쓰는 성긴 풀 조각: 같은 씨앗의 앞쪽 풀잎만 (가까운 조각의 일부라 바뀔 때 튀지 않는다)
/// lod 0: 전부, 1: 45%, 2: 20%
pub fn grass_patch_lod(seed: u64, lod: usize) -> MeshData {
    let count = match lod {
        0 => BLADES_PER_PATCH,
        1 => BLADES_PER_PATCH * 45 / 100,
        _ => BLADES_PER_PATCH / 5,
    };
    let mut rng = Rng::new(seed);
    let mut b = Builder::default();
    let h = PATCH * 0.5;
    for _ in 0..count {
        let root = Vec3::new(rng.range(-h, h), 0.0, rng.range(-h, h));
        // 깎은 잔디 높이 (발목 아래), 군데군데 웃자란 잎
        let height = rng.range(0.07, 0.2) * if rng.next_f32() < 0.12 { 1.6 } else { 1.0 };
        let width = rng.range(0.035, 0.06);
        let bend = height * rng.range(0.25, 0.75);
        blade(&mut b, root, rng.range(0.0, TAU), width, height, bend);
    }
    b.build()
}

/// 들꽃 무리 (가운데 원점, 반지름 약 0.6m): 줄기와 꽃잎 다섯 장
pub fn flower_patch(seed: u64) -> MeshData {
    let mut rng = Rng::new(seed);
    let mut b = Builder::default();
    for _ in 0..7 {
        let root = Vec3::new(rng.range(-0.6, 0.6), 0.0, rng.range(-0.6, 0.6));
        let height = rng.range(0.14, 0.28);
        let yaw = rng.range(0.0, TAU);
        blade(&mut b, root, yaw, 0.018, height, 0.04);
        // 꽃: 위를 보며 살짝 기운 다섯 장 꽃잎
        let top = root + Vec3::Y * height + Vec3::new(yaw.cos(), 0.0, yaw.sin()) * 0.04;
        let r = rng.range(0.045, 0.075);
        let up = Vec3::Y;
        for k in 0..5 {
            let a = yaw + k as f32 * TAU / 5.0;
            let dir = Vec3::new(a.cos(), 0.22, a.sin());
            let side = Vec3::new(-a.sin(), 0.0, a.cos()) * (r * 0.45);
            let tip = top + dir * r;
            let mid = top + dir * (r * 0.5);
            b.quad2([top, mid - side, tip, mid + side], up, -up);
        }
    }
    b.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meshes_stay_in_their_box() {
        let g = grass_patch(1);
        let (lo, hi) = g.bounds().unwrap();
        assert!(lo.y >= -1e-4 && hi.y < 0.9, "{lo:?} {hi:?}");
        assert!(hi.x <= PATCH && lo.x >= -PATCH);
        let f = flower_patch(3);
        assert!(!f.index_list().is_empty());
    }
}
