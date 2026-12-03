//! 촘촘한 풀밭, 들꽃, 잎이 달린 나무 갓: 코드로 만드는 식물 메시.
//!
//! - 풀 조각: 2m 네모 안에 휘어진 풀잎 수십 장. 마을 잔디 위에 수천 조각을 깔아 (GPU 인스턴싱) 수십만 장이 된다.
//!   풀잎은 양면이고 법선이 거의 위를 향해 땅과 같은 빛을 받는다 (풀밭이 땅에서 자연스럽게 솟은 것처럼).
//! - 들꽃 조각: 가는 줄기 끝에 꽃잎 다섯 장. 색은 그릴 때 정한다.
//! - 잎 갓: 둥근 속 덩어리를 작은 잎 수백 장이 덮어, 가장자리가 잎으로 들쭉날쭉하다.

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
    let mut rng = Rng::new(seed);
    let mut b = Builder::default();
    let h = PATCH * 0.5;
    for _ in 0..BLADES_PER_PATCH {
        let root = Vec3::new(rng.range(-h, h), 0.0, rng.range(-h, h));
        let height = rng.range(0.16, 0.42) * if rng.next_f32() < 0.12 { 1.5 } else { 1.0 };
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
        let height = rng.range(0.22, 0.42);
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

/// 잎 갓 (지름 1, 가운데 원점): 둥근 속과 겉을 덮은 작은 잎들
pub fn leaf_crown(seed: u64) -> MeshData {
    let mut rng = Rng::new(seed);
    let b = Builder::default();
    // 속 덩어리: 울퉁불퉁한 구 (잎 사이로 하늘이 비치지 않게)
    let core = MeshData::sphere(14, 10);
    let mut m = b.build_core(&core, &mut rng);
    // 겉 잎: 구 표면 근처에 바깥을 보며 흩어진다
    for _ in 0..520 {
        let dir = loop {
            let v = Vec3::new(
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
            );
            let l = v.length();
            if l > 0.2 && l <= 1.0 {
                break v * (1.0 / l);
            }
        };
        // 아래쪽은 덜 덮인다
        if dir.y < -0.5 && rng.next_f32() < 0.6 {
            continue;
        }
        let center = dir * rng.range(0.40, 0.53);
        let size = rng.range(0.07, 0.11);
        // 잎 평면: 바깥 방향에서 조금씩 기운다
        let tilt = norm(
            dir + Vec3::new(
                rng.range(-0.6, 0.6),
                rng.range(-0.3, 0.6),
                rng.range(-0.6, 0.6),
            ),
        );
        let t = norm(if tilt.y.abs() < 0.95 {
            Vec3::Y.cross(tilt)
        } else {
            Vec3::X
        });
        let s = tilt.cross(t);
        let (u, v) = (t * size, s * (size * 0.55));
        let n = norm(dir * 0.8 + tilt * 0.2);
        m.quad2([center - u, center - v, center + u, center + v], n, n);
    }
    m.build()
}

impl Builder {
    /// 속 덩어리 (반지름 0.42, 노이즈로 울퉁불퉁)
    fn build_core(self, core: &MeshData, rng: &mut Rng) -> Builder {
        let mut b = self;
        let bumps: Vec<(Vec3, f32)> = (0..9)
            .map(|_| {
                let d = norm(Vec3::new(
                    rng.range(-1.0, 1.0),
                    rng.range(-0.6, 1.0),
                    rng.range(-1.0, 1.0),
                ));
                (d, rng.range(0.05, 0.1))
            })
            .collect();
        let base = b.positions.len() as u32;
        for (p, n) in core.positions_and_normals() {
            let d = norm(p);
            let push: f32 = bumps
                .iter()
                .map(|(c, k)| k * d.dot(*c).max(0.0).powi(4))
                .sum();
            let r = 0.42 + push;
            b.vertex(d * r, n);
        }
        b.indices.extend(core.index_list().iter().map(|i| base + i));
        b
    }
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
        let c = leaf_crown(2);
        let (lo, hi) = c.bounds().unwrap();
        // 지름 1인 구 둘레에서 잎이 조금 삐져나올 뿐
        let max = [hi.x, hi.y, hi.z, -lo.x, -lo.y, -lo.z]
            .into_iter()
            .fold(0.0f32, f32::max);
        assert!(max < 0.7, "{lo:?} {hi:?}");
        let f = flower_patch(3);
        assert!(!f.index_list().is_empty());
    }
}
