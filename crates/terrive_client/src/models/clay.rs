//! 점토: 거리 함수로 빚은 덩어리를 겉면으로 바꾼다.
//!
//! 머리카락을 조각으로 이어 붙이지 않고 한 덩어리로 빚는다: 뭉치가 서로 스미면서 골이 지고,
//! 바탕과 뭉치 사이에 이음매가 없다.

use std::collections::HashMap;

use terrive_math::Vec3;
use terrive_render::{MeshData, Rgb, SkinWeights};

pub const FAR: f32 = 1.0;

pub fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 두 덩어리를 `k`만큼 부드럽게 잇는다
pub fn join(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k.max(1e-6);
    a.min(b) - h * h * k * 0.25
}

/// 굵기가 달라지는 막대까지의 거리 (양 끝이 둥글다)
pub fn stick(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let t = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * t).length() - mix(ra, rb, t)
}

/// 타원체까지의 거리 (어림)
pub fn egg(p: Vec3, c: Vec3, r: Vec3) -> f32 {
    let d = p - c;
    let a = v3(d.x / r.x, d.y / r.y, d.z / r.z).length();
    let b = v3(d.x / (r.x * r.x), d.y / (r.y * r.y), d.z / (r.z * r.z)).length();
    if b < 1e-6 {
        return -r.x.min(r.y).min(r.z);
    }
    a * (a - 1.0) / b
}

/// 단면(옆 반지름, 앞뒤 반지름)까지의 거리. `power`가 2보다 크면 모서리가 네모에 가깝다
pub fn slab(x: f32, z: f32, rx: f32, rz: f32, power: f32) -> f32 {
    let (u, w) = (x.abs() / rx, z.abs() / rz);
    let s = u.powf(power) + w.powf(power);
    if s < 1e-9 {
        return -rx.min(rz);
    }
    let f = s.powf(1.0 / power);
    let g = f.powf(1.0 - power);
    let (gx, gz) = (u.powf(power - 1.0) * g / rx, w.powf(power - 1.0) * g / rz);
    (f - 1.0) / (gx * gx + gz * gz).sqrt().max(1e-6)
}

/// 거리를 적어 둔 칸들
pub struct Block {
    lo: Vec3,
    step: f32,
    n: [usize; 3],
    d: Vec<f32>,
}

impl Block {
    pub fn new(lo: Vec3, hi: Vec3, step: f32) -> Self {
        let n = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z].map(|v| (v / step).ceil() as usize + 1);
        Self {
            lo,
            step,
            n,
            d: vec![FAR; n[0] * n[1] * n[2]],
        }
    }

    fn at(&self, i: usize, j: usize, k: usize) -> usize {
        (k * self.n[1] + j) * self.n[0] + i
    }

    fn point(&self, i: usize, j: usize, k: usize) -> Vec3 {
        self.lo + v3(i as f32, j as f32, k as f32) * self.step
    }

    /// 상자 안의 칸마다 `f(자리, 이제까지의 거리)`로 고친다
    pub fn stamp(&mut self, lo: Vec3, hi: Vec3, f: impl Fn(Vec3, f32) -> f32) {
        let cell = |v: f32, o: f32, n: usize| (((v - o) / self.step).max(0.0) as usize).min(n - 1);
        let a = [
            cell(lo.x, self.lo.x, self.n[0]),
            cell(lo.y, self.lo.y, self.n[1]),
            cell(lo.z, self.lo.z, self.n[2]),
        ];
        let b = [
            cell(hi.x, self.lo.x, self.n[0]),
            cell(hi.y, self.lo.y, self.n[1]),
            cell(hi.z, self.lo.z, self.n[2]),
        ];
        for k in a[2]..=b[2] {
            for j in a[1]..=b[1] {
                for i in a[0]..=b[0] {
                    let at = self.at(i, j, k);
                    self.d[at] = f(self.point(i, j, k), self.d[at]);
                }
            }
        }
    }

    /// 거리 함수 하나로 채운다. 겉면에서 먼 곳은 성기게 재고 넘어간다
    pub fn fill(&mut self, f: impl Fn(Vec3) -> f32) {
        const SKIP: usize = 4;
        let reach = self.step * SKIP as f32 * 1.9;
        for k0 in (0..self.n[2]).step_by(SKIP) {
            for j0 in (0..self.n[1]).step_by(SKIP) {
                for i0 in (0..self.n[0]).step_by(SKIP) {
                    let mid = self.point(i0, j0, k0)
                        + v3(1.0, 1.0, 1.0) * (self.step * (SKIP as f32 - 1.0) * 0.5);
                    let far = f(mid);
                    let near = far.abs() < reach;
                    for k in k0..(k0 + SKIP).min(self.n[2]) {
                        for j in j0..(j0 + SKIP).min(self.n[1]) {
                            for i in i0..(i0 + SKIP).min(self.n[0]) {
                                let at = self.at(i, j, k);
                                self.d[at] = if near { f(self.point(i, j, k)) } else { far };
                            }
                        }
                    }
                }
            }
        }
    }

    /// 칸 사이의 거리
    pub fn read(&self, p: Vec3) -> f32 {
        let q = (p - self.lo) * (1.0 / self.step);
        let cell = |v: f32, n: usize| (v.max(0.0) as usize).min(n - 2);
        let (i, j, k) = (
            cell(q.x, self.n[0]),
            cell(q.y, self.n[1]),
            cell(q.z, self.n[2]),
        );
        let t = [q.x - i as f32, q.y - j as f32, q.z - k as f32].map(|v| v.clamp(0.0, 1.0));
        let row = |j, k| mix(self.d[self.at(i, j, k)], self.d[self.at(i + 1, j, k)], t[0]);
        mix(
            mix(row(j, k), row(j + 1, k), t[1]),
            mix(row(j, k + 1), row(j + 1, k + 1), t[1]),
            t[2],
        )
    }

    /// 겉면 (칸마다 점 하나를 두고 이웃 칸과 잇는다)
    pub fn sheet(&self) -> Sheet {
        let [nx, ny, nz] = self.n;
        let mut made = vec![u32::MAX; self.d.len()];
        let mut p = Vec::new();
        for k in 0..nz - 1 {
            for j in 0..ny - 1 {
                for i in 0..nx - 1 {
                    let c: [f32; 8] = std::array::from_fn(|n| {
                        self.d[self.at(i + (n & 1), j + (n >> 1 & 1), k + (n >> 2))]
                    });
                    let inside = c.iter().filter(|v| **v < 0.0).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    let corner =
                        |n: usize| v3((n & 1) as f32, (n >> 1 & 1) as f32, (n >> 2) as f32);
                    let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                    for n in 0..8 {
                        for axis in [1, 2, 4] {
                            let m = n | axis;
                            if m != n && (c[n] < 0.0) != (c[m] < 0.0) {
                                let t = c[n] / (c[n] - c[m]);
                                sum = sum + corner(n) + (corner(m) - corner(n)) * t;
                                count += 1.0;
                            }
                        }
                    }
                    made[self.at(i, j, k)] = p.len() as u32;
                    p.push(self.point(i, j, k) + sum * (self.step / count));
                }
            }
        }
        let mut idx = Vec::new();
        for k in 1..nz - 1 {
            for j in 1..ny - 1 {
                for i in 1..nx - 1 {
                    let here = self.d[self.at(i, j, k)] < 0.0;
                    let ends = [
                        self.at(i + 1, j, k),
                        self.at(i, j + 1, k),
                        self.at(i, j, k + 1),
                    ];
                    for (axis, end) in ends.into_iter().enumerate() {
                        if here == (self.d[end] < 0.0) {
                            continue;
                        }
                        let q = match axis {
                            0 => [(0, 0, 0), (0, 1, 0), (0, 1, 1), (0, 0, 1)],
                            1 => [(0, 0, 0), (0, 0, 1), (1, 0, 1), (1, 0, 0)],
                            _ => [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)],
                        }
                        .map(|(a, b, c)| made[self.at(i - a, j - b, k - c)]);
                        if q.contains(&u32::MAX) {
                            continue;
                        }
                        let [a, b, c, d] = q;
                        idx.extend(if here {
                            [a, b, c, a, c, d]
                        } else {
                            [a, c, b, a, d, c]
                        });
                    }
                }
            }
        }
        // 칸 계단을 편다: 거리의 기울기를 따라 겉면 위로
        let e = self.step * 0.75;
        let slope = |p: Vec3| {
            v3(
                self.read(p + Vec3::X * e) - self.read(p - Vec3::X * e),
                self.read(p + Vec3::Y * e) - self.read(p - Vec3::Y * e),
                self.read(p + Vec3::Z * e) - self.read(p - Vec3::Z * e),
            )
        };
        let n = p
            .iter()
            .map(|p| {
                let g = slope(*p);
                if g.length() > 1e-9 {
                    g.normalize()
                } else {
                    Vec3::Y
                }
            })
            .collect();
        Sheet {
            q: p.clone(),
            p,
            n,
            idx,
        }
    }
}

/// 거리 함수의 겉면. 점을 한 번 더 겉면 위로 옮기고 법선도 함수에서 바로 얻는다
pub fn sculpt(lo: Vec3, hi: Vec3, step: f32, f: impl Fn(Vec3) -> f32) -> Sheet {
    let mut block = Block::new(lo, hi, step);
    block.fill(&f);
    let mut s = block.sheet();
    let e = 0.0015;
    for (p, n) in s.p.iter_mut().zip(&mut s.n) {
        for _ in 0..2 {
            let g = v3(
                f(*p + Vec3::X * e) - f(*p - Vec3::X * e),
                f(*p + Vec3::Y * e) - f(*p - Vec3::Y * e),
                f(*p + Vec3::Z * e) - f(*p - Vec3::Z * e),
            );
            let len = g.length() / (2.0 * e);
            if len < 0.05 {
                break;
            }
            *n = g.normalize();
            *p = *p - *n * (f(*p) / len).clamp(-step * 0.5, step * 0.5);
        }
    }
    s.q = s.p.clone();
    s
}

/// 재단할 수 있는 천: 자리, 법선, 빚을 때의 자리(뼈 무게를 정한다)
#[derive(Clone, Default)]
pub struct Sheet {
    pub p: Vec<Vec3>,
    pub n: Vec<Vec3>,
    pub q: Vec<Vec3>,
    pub idx: Vec<u32>,
}

impl Sheet {
    /// `f(자리, 빚을 때의 자리, 법선)`가 0보다 큰 쪽만 남긴다. 걸친 면은 선을 따라 자른다
    pub fn cut(&self, f: impl Fn(Vec3, Vec3, Vec3) -> f32) -> Sheet {
        let d: Vec<f32> = (0..self.p.len())
            .map(|i| f(self.p[i], self.q[i], self.n[i]))
            .collect();
        let mut out = Sheet::default();
        let mut own = vec![u32::MAX; self.p.len()];
        let mut made: HashMap<(u32, u32), u32> = HashMap::new();
        for t in self.idx.chunks(3) {
            let inside = t.iter().filter(|i| d[**i as usize] > 0.0).count();
            if inside == 0 {
                continue;
            }
            let mut ring: Vec<u32> = Vec::with_capacity(4);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let (da, db) = (d[a as usize], d[b as usize]);
                if da > 0.0 {
                    let v = &mut own[a as usize];
                    if *v == u32::MAX {
                        *v = out.push(self.p[a as usize], self.q[a as usize], self.n[a as usize]);
                    }
                    ring.push(*v);
                }
                if (da > 0.0) != (db > 0.0) {
                    ring.push(*made.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        let (a, b) = (a.min(b) as usize, a.max(b) as usize);
                        let t = d[a] / (d[a] - d[b]);
                        let on = |v: &[Vec3]| v[a] + (v[b] - v[a]) * t;
                        out.push(on(&self.p), on(&self.q), on(&self.n).normalize())
                    }));
                }
            }
            for k in 1..ring.len() - 1 {
                out.idx.extend([ring[0], ring[k], ring[k + 1]]);
            }
        }
        out
    }

    fn push(&mut self, p: Vec3, q: Vec3, n: Vec3) -> u32 {
        self.p.push(p);
        self.q.push(q);
        self.n.push(n);
        self.p.len() as u32 - 1
    }

    /// 법선만 이웃과 고르게 한다: 셀 음영의 경계가 매끈해진다
    pub fn calm(mut self, rounds: usize) -> Sheet {
        for _ in 0..rounds {
            let mut sum = self.n.clone();
            for t in self.idx.chunks(3) {
                for k in 0..3 {
                    let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
                    sum[a] += self.n[b] * 0.25;
                }
            }
            for (n, m) in self.n.iter_mut().zip(sum) {
                if m.length() > 1e-3 {
                    *n = m.normalize();
                }
            }
        }
        self
    }

    /// 칸의 결을 지운다: 자리와 법선을 이웃과 고르게 한다 (줄어들지 않게 밀었다가 되민다)
    pub fn relaxed(mut self) -> Sheet {
        let count = self.p.len();
        let around = |v: &[Vec3], idx: &[u32]| {
            let (mut sum, mut n) = (vec![Vec3::ZERO; count], vec![0.0f32; count]);
            for t in idx.chunks(3) {
                for k in 0..3 {
                    let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
                    sum[a] += v[b];
                    n[a] += 1.0;
                }
            }
            sum.iter()
                .zip(n)
                .map(|(s, n)| *s * (1.0 / n.max(1.0)))
                .collect::<Vec<_>>()
        };
        for k in [0.5, -0.52] {
            let mean = around(&self.p, &self.idx);
            for (p, m) in self.p.iter_mut().zip(mean) {
                *p += (m - *p) * k;
            }
        }
        self.n = super::tailor::smooth_normals(&self.p, &self.idx);
        self = self.calm(2);
        self.q = self.p.clone();
        self
    }

    pub fn add(&mut self, other: &Sheet) {
        let base = self.p.len() as u32;
        self.p.extend(&other.p);
        self.q.extend(&other.q);
        self.n.extend(&other.n);
        self.idx.extend(other.idx.iter().map(|i| i + base));
    }

    /// 그릴 메시로: 빚을 때의 자리로 뼈 무게를 정하고 한 가지 색을 칠한다
    pub fn mesh(&self, color: Rgb, weigh: impl Fn(Vec3) -> SkinWeights) -> MeshData {
        let n = self.p.len();
        MeshData::from_triangles(self.p.clone(), Some(self.n.clone()), self.idx.clone())
            .and_then(|m| m.with_skin(self.q.iter().map(|q| weigh(*q)).collect()))
            .and_then(|m| m.with_colors(vec![color; n]))
            .expect("정점 수")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ball() -> Sheet {
        let r = v3(0.12, 0.12, 0.12);
        sculpt(r * -1.2, r * 1.2, 0.01, |p| p.length() - 0.1)
    }

    /// 빚은 공은 구멍이 없고, 점은 겉면 위에 있고, 면은 바깥을 본다
    #[test]
    fn a_ball_is_closed_and_faces_out() {
        let b = ball();
        assert!(b.idx.len() > 600);
        for (p, n) in b.p.iter().zip(&b.n) {
            assert!((p.length() - 0.1).abs() < 5e-4);
            assert!(p.normalize().dot(*n) > 0.99);
        }
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in b.idx.chunks(3) {
            let [x, y, z] = [0, 1, 2].map(|k| b.p[t[k] as usize]);
            assert!((y - x).cross(z - x).dot(x) >= -1e-9);
            for k in 0..3 {
                *edges.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
            }
        }
        assert!(edges.keys().all(|(a, b)| edges.contains_key(&(*b, *a))));
    }

    /// 자른 두 쪽은 같은 선에서 만난다
    #[test]
    fn a_cut_leaves_two_matching_edges() {
        let b = ball();
        let (up, down) = (b.cut(|p, _, _| p.y - 0.02), b.cut(|p, _, _| 0.02 - p.y));
        assert!(up.p.iter().all(|p| p.y > 0.0199));
        assert!(down.p.iter().all(|p| p.y < 0.0201));
        let edge = |s: &Sheet| s.p.iter().filter(|p| (p.y - 0.02).abs() < 1e-5).count();
        assert!(edge(&up) > 20);
        assert_eq!(edge(&up), edge(&down));
    }
}
