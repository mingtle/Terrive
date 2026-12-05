//! 코드로 기르는 나무: 갈라지는 가지(나무껍질)와 잎 카드(잔가지 사진을 오려 붙인 판).
//!
//! - 가지는 끝으로 갈수록 가늘어지는 각기둥. 줄기에서 큰 가지가, 큰 가지에서 잔가지가 뻗는다.
//! - 잎 카드는 잔가지 끝 둘레에 달린다. 카드 한 장 = 잎 열댓 장이 달린 잔가지 그림 하나
//!   (`assets/textures/foliage_*`, 2x2 칸 중 하나). 양면이고, 법선은 갓 모양(타원체)을 따라 둥글게 줘서
//!   판이 아니라 잎이 모인 덩어리처럼 빛을 받는다. 갓 속 카드는 정점 색으로 어둡게 한다.
//! - 크기 1 기준: 활엽수는 높이 약 6.5m, 침엽수는 약 7m. 그릴 때 늘린다.

use std::f32::consts::TAU;

use terrive_core::Rng;
use terrive_math::Vec3;
use terrive_render::MeshData;

/// 나무 하나: 가지(나무껍질 재질)와 잎 카드(잎 재질)
pub struct TreeMesh {
    pub wood: MeshData,
    pub leaves: MeshData,
    /// 멀리서 쓰는 잎: 같은 자리에 더 적고 큰 카드 (가까운 단계부터)
    pub leaves_lod: [MeshData; 2],
}

/// 먼 거리 잎 단계: (카드 수 비율, 카드 크기 배율)
const LEAF_LODS: [(f32, f32); 2] = [(0.55, 1.3), (0.3, 1.7)];

/// 같은 잎 자리에 카드를 줄이고 키운 단계들
fn leaf_lods(
    seed: u64,
    anchors: &[Anchor],
    center: Vec3,
    radii: Vec3,
    count: usize,
    size: f32,
    lift: f32,
) -> [MeshData; 2] {
    LEAF_LODS.map(|(k, grow)| {
        let mut rng = Rng::new(seed ^ 0x10d0_10d0 ^ (k.to_bits() as u64));
        leaf_cards(
            &mut rng,
            anchors,
            center,
            radii,
            ((count as f32 * k) as usize).max(8),
            size * grow,
            lift,
        )
    })
}

#[derive(Default)]
struct Mesh {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    colors: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Mesh {
    fn vertex(&mut self, p: Vec3, n: Vec3, c: [f32; 3], uv: [f32; 2]) -> u32 {
        self.positions.push(p);
        self.normals.push(n);
        self.colors.push(c);
        self.uvs.push(uv);
        self.positions.len() as u32 - 1
    }

    /// 끝이 가늘어지는 각기둥 (끝은 막지 않는다: 다른 가지나 잎에 가린다)
    fn tube(&mut self, a: Vec3, b: Vec3, r0: f32, r1: f32) {
        let sides = if r0 > 0.06 { 8 } else { 5 };
        let axis = norm(b - a);
        let side = norm(if axis.y.abs() < 0.9 {
            axis.cross(Vec3::Y)
        } else {
            axis.cross(Vec3::X)
        });
        let up = side.cross(axis);
        let base = self.positions.len() as u32;
        for k in 0..=sides {
            let t = k as f32 / sides as f32 * TAU;
            let dir = side * t.cos() + up * t.sin();
            self.vertex(a + dir * r0, dir, [1.0; 3], [-1.0, -1.0]);
            self.vertex(b + dir * r1, dir, [1.0; 3], [-1.0, -1.0]);
        }
        for k in 0..sides {
            let i = base + k * 2;
            self.indices
                .extend_from_slice(&[i, i + 2, i + 1, i + 1, i + 2, i + 3]);
        }
    }

    /// 잎 카드 (양면). base: 잔가지 밑동, up: 잔가지가 뻗는 쪽, face: 판의 앞쪽,
    /// normal: 빛을 받을 법선, cell: 그림 칸 (0~3)
    #[allow(clippy::too_many_arguments)]
    fn card(
        &mut self,
        base: Vec3,
        up: Vec3,
        face: Vec3,
        size: f32,
        normal: Vec3,
        tint: [f32; 3],
        cell: u32,
    ) {
        let across = norm(up.cross(face)) * (size * 0.5);
        let up = up * size;
        let (cu, cv) = ((cell % 2) as f32 * 0.5, (cell / 2) as f32 * 0.5);
        // 그림은 아래 가운데가 잔가지 밑동, 위가 끝
        let corners = [
            (base - across, [cu, cv + 0.5]),
            (base + across, [cu + 0.5, cv + 0.5]),
            (base + across + up, [cu + 0.5, cv]),
            (base - across + up, [cu, cv]),
        ];
        let front = norm(across.cross(up));
        for flip in [false, true] {
            let i = corners.map(|(p, uv)| self.vertex(p, normal, tint, uv));
            // 감김 방향이 앞면이 되도록 (뒷면은 뒤집어서)
            let facing = front.dot(if flip { -face } else { face }) > 0.0;
            if facing {
                self.indices
                    .extend_from_slice(&[i[0], i[1], i[2], i[0], i[2], i[3]]);
            } else {
                self.indices
                    .extend_from_slice(&[i[0], i[2], i[1], i[0], i[3], i[2]]);
            }
        }
    }

    fn build(self) -> MeshData {
        MeshData::from_triangles(self.positions, Some(self.normals), self.indices)
            .and_then(|m| m.with_colors(self.colors))
            .and_then(|m| m.with_uvs(self.uvs))
            .expect("나무 메시")
    }
}

fn norm(v: Vec3) -> Vec3 {
    let l = v.length();
    if l > 1e-6 { v * (1.0 / l) } else { Vec3::Y }
}

fn random_unit(rng: &mut Rng) -> Vec3 {
    loop {
        let v = Vec3::new(
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
        );
        let l = v.length();
        if l > 0.1 && l <= 1.0 {
            return v * (1.0 / l);
        }
    }
}

/// 잎이 달릴 자리: 위치와 잔가지가 뻗는 방향
struct Anchor {
    at: Vec3,
    dir: Vec3,
}

/// 굽은 가지 하나를 마디로 나눠 그린다. 마디 끝 위치들을 돌려준다.
#[allow(clippy::too_many_arguments)]
fn branch(
    m: &mut Mesh,
    rng: &mut Rng,
    from: Vec3,
    dir: Vec3,
    len: f32,
    r0: f32,
    r1: f32,
    droop: f32,
) -> Vec<Vec3> {
    let segs = 4;
    let mut p = from;
    let mut d = dir;
    let mut out = Vec::new();
    for k in 0..segs {
        let t0 = k as f32 / segs as f32;
        let t1 = (k + 1) as f32 / segs as f32;
        // 조금씩 꺾이고, 끝으로 갈수록 무게로 처진다
        d = norm(d + random_unit(rng) * 0.18 - Vec3::Y * droop * t1);
        let q = p + d * (len / segs as f32);
        m.tube(p, q, r0 + (r1 - r0) * t0, r0 + (r1 - r0) * t1);
        out.push(q);
        p = q;
    }
    out
}

/// 활엽수 (가로수·공원 나무)
pub fn broadleaf(seed: u64) -> TreeMesh {
    let mut rng = Rng::new(seed);
    let mut wood = Mesh::default();
    let mut anchors = Vec::new();

    // 줄기: 살짝 기울어 올라가다 갈라진다
    let lean = Vec3::new(rng.range(-0.08, 0.08), 1.0, rng.range(-0.08, 0.08));
    let trunk = branch(
        &mut wood,
        &mut rng,
        Vec3::ZERO,
        norm(lean),
        4.6,
        0.17,
        0.05,
        0.0,
    );
    let fork_lo = trunk[1];
    let top = trunk[3];
    // 큰 가지: 줄기 중간부터 위로 비스듬히
    let mains = 6 + (rng.next_f32() * 2.0) as usize;
    let turn = rng.range(0.0, TAU);
    for b in 0..mains {
        let a = turn + b as f32 / mains as f32 * TAU + rng.range(-0.3, 0.3);
        let h = rng.range(0.0, 1.0);
        let from = fork_lo + (top - fork_lo) * h;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let dir = norm(out * rng.range(0.7, 1.1) + Vec3::Y * rng.range(0.7, 1.2));
        let len = rng.range(1.8, 2.6) * (1.0 - 0.3 * h);
        let r = 0.085 * (1.0 - 0.4 * h);
        let joints = branch(&mut wood, &mut rng, from, dir, len, r, 0.025, 0.25);
        for at in &joints[1..] {
            anchors.push(Anchor { at: *at, dir });
        }
        // 잔가지: 큰 가지 중간·끝에서
        for (j, at) in joints.iter().enumerate().skip(1) {
            let side = norm(random_unit(&mut rng) + dir * 0.6 + Vec3::Y * 0.3);
            let twig_len = rng.range(0.7, 1.2);
            let twig = branch(&mut wood, &mut rng, *at, side, twig_len, 0.03, 0.01, 0.35);
            for p in twig.iter().skip(1) {
                anchors.push(Anchor { at: *p, dir: side });
            }
            if j == joints.len() - 1 {
                anchors.push(Anchor { at: *at, dir });
            }
        }
    }
    for p in &trunk[2..] {
        anchors.push(Anchor {
            at: *p,
            dir: Vec3::Y,
        });
    }

    // 갓 모양: 잎 자리들을 감싸는 타원체 (법선과 속 그늘에 쓴다)
    let (lo, hi) = anchors
        .iter()
        .fold((Vec3::splat(1e9), Vec3::splat(-1e9)), |(lo, hi), a| {
            (
                Vec3::new(lo.x.min(a.at.x), lo.y.min(a.at.y), lo.z.min(a.at.z)),
                Vec3::new(hi.x.max(a.at.x), hi.y.max(a.at.y), hi.z.max(a.at.z)),
            )
        });
    let center = (lo + hi) * 0.5;
    let radii = Vec3::new(
        (hi.x - lo.x).max(1.0) * 0.5 + 0.6,
        (hi.y - lo.y).max(1.0) * 0.5 + 0.6,
        (hi.z - lo.z).max(1.0) * 0.5 + 0.6,
    );
    let leaves = leaf_cards(&mut rng, &anchors, center, radii, 420, 1.3, 0.55);
    TreeMesh {
        wood: wood.build(),
        leaves,
        leaves_lod: leaf_lods(seed, &anchors, center, radii, 420, 1.3, 0.55),
    }
}

/// 침엽수 (뾰족한 나무): 곧은 줄기에 층층이 처진 가지
pub fn conifer(seed: u64) -> TreeMesh {
    let mut rng = Rng::new(seed);
    let mut wood = Mesh::default();
    let mut anchors = Vec::new();
    let height = rng.range(6.5, 7.5);
    wood.tube(Vec3::ZERO, Vec3::Y * height, 0.2, 0.02);
    let mut y = 1.3;
    while y < height - 0.4 {
        let left = 1.0 - (y - 1.3) / (height - 1.3);
        let count = 6;
        let turn = rng.range(0.0, TAU);
        for b in 0..count {
            let a = turn + b as f32 / count as f32 * TAU + rng.range(-0.25, 0.25);
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let dir = norm(out + Vec3::Y * rng.range(-0.15, 0.1));
            let len = 0.35 + 2.1 * left * rng.range(0.85, 1.1);
            let joints = branch(&mut wood, &mut rng, Vec3::Y * y, dir, len, 0.04, 0.01, 0.3);
            for p in &joints {
                anchors.push(Anchor { at: *p, dir });
            }
        }
        y += rng.range(0.42, 0.55);
    }
    anchors.push(Anchor {
        at: Vec3::Y * (height - 0.3),
        dir: Vec3::Y,
    });
    let center = Vec3::Y * (height * 0.5);
    let radii = Vec3::new(2.4, height * 0.5, 2.4);
    let leaves = leaf_cards(&mut rng, &anchors, center, radii, 260, 0.85, 0.2);
    TreeMesh {
        wood: wood.build(),
        leaves,
        leaves_lod: leaf_lods(seed, &anchors, center, radii, 260, 0.85, 0.2),
    }
}

/// 먼 숲의 나무 (원경용): 가지 없이 큰 잎 카드 수십 장만. 침엽수는 뾰족하게, 활엽수는 둥글게.
/// 줄기는 따로 그린다. 크기 1 = 높이 약 7m.
pub fn far_tree(seed: u64, conifer: bool) -> MeshData {
    let mut rng = Rng::new(seed);
    let mut anchors = Vec::new();
    for _ in 0..30 {
        let h = rng.range(0.0, 1.0);
        let (y, r) = if conifer {
            (1.5 + h * 5.3, (1.0 - h) * 2.0 + 0.2)
        } else {
            (
                2.6 + h * 4.0,
                (1.0 - (h * 2.0 - 1.0).powi(2)).sqrt() * 2.4 + 0.3,
            )
        };
        let a = rng.range(0.0, TAU);
        let at = Vec3::new(
            a.cos() * r * rng.range(0.3, 1.0),
            y,
            a.sin() * r * rng.range(0.3, 1.0),
        );
        anchors.push(Anchor {
            at,
            dir: norm(Vec3::new(at.x, if conifer { -0.2 } else { 0.5 }, at.z)),
        });
    }
    let (center, radii) = if conifer {
        (Vec3::Y * 4.0, Vec3::new(2.2, 3.2, 2.2))
    } else {
        (Vec3::Y * 4.6, Vec3::new(2.7, 2.2, 2.7))
    };
    leaf_cards(
        &mut rng,
        &anchors,
        center,
        radii,
        46,
        2.2,
        if conifer { 0.2 } else { 0.5 },
    )
}

/// 덤불: 땅에서 바로 잔가지가 솟아 낮고 둥근 덩어리 (지름 약 1.4m, 높이 1m)
pub fn bush(seed: u64) -> MeshData {
    let mut rng = Rng::new(seed);
    let anchors: Vec<Anchor> = (0..40)
        .map(|_| {
            let a = rng.range(0.0, TAU);
            let r = rng.range(0.0, 0.5);
            let at = Vec3::new(a.cos() * r, rng.range(0.15, 0.65), a.sin() * r);
            Anchor {
                at,
                dir: norm(Vec3::new(at.x, 0.6, at.z)),
            }
        })
        .collect();
    leaf_cards(
        &mut rng,
        &anchors,
        Vec3::Y * 0.4,
        Vec3::new(0.75, 0.5, 0.75),
        70,
        0.6,
        0.5,
    )
}

/// 잎 카드를 잎 자리 둘레에 단다. lift: 잔가지가 위로 서는 정도
fn leaf_cards(
    rng: &mut Rng,
    anchors: &[Anchor],
    center: Vec3,
    radii: Vec3,
    count: usize,
    size: f32,
    lift: f32,
) -> MeshData {
    let mut m = Mesh::default();
    if anchors.is_empty() {
        return m.build();
    }
    for _ in 0..count {
        let a = &anchors[(rng.next_f32() * anchors.len() as f32) as usize % anchors.len()];
        let base = a.at + random_unit(rng) * rng.range(0.0, 0.35);
        // 갓 겉면 쪽 방향 (타원체를 공으로 펴서)
        let rel = base - center;
        let shell = norm(Vec3::new(rel.x / radii.x, rel.y / radii.y, rel.z / radii.z));
        let up = norm(a.dir * 0.6 + shell * 0.6 + Vec3::Y * lift + random_unit(rng) * 0.45);
        let face = norm(random_unit(rng).cross(up));
        // 빛: 대부분 갓 모양을 따르고, 판 방향은 조금만 (덩어리처럼 둥글게)
        let side = if face.dot(shell) >= 0.0 { face } else { -face };
        let normal = norm(shell * 0.8 + side * 0.2);
        // 갓 속(가운데에 가까울수록)은 바깥 잎에 가려 어둡다
        let depth = Vec3::new(rel.x / radii.x, rel.y / radii.y, rel.z / radii.z)
            .length()
            .min(1.0);
        let shade = (0.62 + 0.4 * depth) * rng.range(0.88, 1.1);
        let warm = rng.range(0.95, 1.05);
        let tint = [shade * warm, shade, shade * (2.0 - warm)];
        let cell = (rng.next_f32() * 4.0) as u32 % 4;
        let card_size = size * rng.range(0.8, 1.2);
        // 카드의 가장 낮은 곳 (잔가지 끝이 아래로 처지거나 판이 옆으로 기울어 내려간 만큼)
        let across = norm(up.cross(face)) * (card_size * 0.5);
        let lowest = base.y + (up.y * card_size).min(0.0) - across.y.abs();
        if lowest < 0.15 {
            // 땅에 닿는 잎은 달지 않는다
            continue;
        }
        m.card(base, up, face, card_size, normal, tint, cell);
    }
    m.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_have_wood_and_leaves() {
        for t in [broadleaf(1), broadleaf(2), conifer(3)] {
            assert!(t.wood.vertex_count() > 100);
            assert!(t.leaves.vertex_count() > 400);
            let (lo, hi) = t.leaves.bounds().unwrap();
            // 잎은 줄기 위에 달린다 (아래 가지 끝 잎 카드가 조금 처질 뿐 땅에 닿지 않는다)
            assert!(hi.y > 4.0 && lo.y > 0.1, "{lo:?} {hi:?}");
            // 먼 단계는 점점 가볍다
            let n = [&t.leaves, &t.leaves_lod[0], &t.leaves_lod[1]].map(|m| m.vertex_count());
            assert!(n[0] > n[1] && n[1] > n[2] && n[2] > 0, "{n:?}");
        }
    }
}
