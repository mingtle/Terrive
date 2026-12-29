//! 건물 짓기: 집·가게·회사·빌딩의 모양을 코드로 만든다.
//!
//! 벽에는 진짜로 구멍을 내고 창과 문을 안쪽에 끼운다. 지붕은 두께와 처마가 있고, 가게에는 진열창과 천 차양이,
//! 빌딩에는 층마다 기둥·난간·발코니가 있다. 한 건물의 조각은 재질마다 한 메시로 합쳐 그리는 횟수를 줄이고,
//! 크기와 모습이 같은 건물은 메시를 나눠 쓴다.
//!
//! 부딪히는 모양은 공용 지도(`Building::solid`)가 정한다: 벽은 바닥 네모, 지붕은 박공 또는 평평한 옥상.
//! 여기서 만드는 큰 면은 모두 그 모양에 맞추고, 밖으로 내민 것은 장식뿐이다.

use std::collections::HashMap;
use std::f32::consts::PI;

use terrive_core::Rng;
use terrive_math::{Mat4, Vec3};
use terrive_render::{Material, MeshData, Renderer, Rgb};
use terrive_shared::map::{Building, BuildingKind, WorldMap};

use crate::components::{NightLight, Part};

// 벽: 흰 회벽, 크림, 살구, 옅은 하늘, 옅은 세이지
const WALLS: [Rgb; 5] = [
    [1.00, 0.95, 0.86],
    [1.00, 0.84, 0.62],
    [0.98, 0.74, 0.62],
    [0.72, 0.88, 0.98],
    [0.76, 0.93, 0.78],
];
// 지붕: 짙은 파랑, 테라코타, 짙은 갈색, 청록, 짙은 녹색
const ROOFS: [Rgb; 5] = [
    [0.22, 0.36, 0.62],
    [0.95, 0.36, 0.18],
    [0.62, 0.30, 0.18],
    [0.16, 0.46, 0.56],
    [0.24, 0.48, 0.32],
];
/// 문·덧창·가게 앞판에 칠하는 색
const ACCENTS: [Rgb; 5] = [
    [0.10, 0.22, 0.38],
    [0.42, 0.10, 0.07],
    [0.10, 0.27, 0.20],
    [0.52, 0.30, 0.08],
    [0.28, 0.12, 0.26],
];
/// 빌딩 벽
const TOWERS: [Rgb; 6] = [
    [0.98, 0.90, 0.78],
    [0.74, 0.82, 0.92],
    [0.52, 0.60, 0.72],
    [0.66, 0.82, 0.86],
    [1.00, 0.97, 0.92],
    [1.05, 0.80, 0.68],
];
const WHITE: Rgb = [0.92, 0.90, 0.85];
const TIMBER: Rgb = [0.42, 0.28, 0.18];
const STONE: Rgb = [0.86, 0.83, 0.78];
const PALE: Rgb = [0.95, 0.93, 0.90];
const DARK: Rgb = [0.09, 0.095, 0.11];
const STEEL: Rgb = [0.50, 0.52, 0.55];
const LAMP: Rgb = [1.0, 0.86, 0.60];
const GREENS: [Rgb; 3] = [[0.08, 0.26, 0.06], [0.14, 0.36, 0.08], [0.06, 0.20, 0.08]];
const BLOOMS: [Rgb; 4] = [
    [0.90, 0.22, 0.30],
    [0.98, 0.72, 0.20],
    [0.92, 0.52, 0.72],
    [0.95, 0.94, 0.90],
];

/// 창 너머의 쓰임 (`Material::Glass`)
const HOME: f32 = 0.0;
const STORE: f32 = 1.0;
const WORK: f32 = 2.0;

/// 집·가게를 간단한 모양으로 바꾸는 거리
const FAR: f32 = 70.0;
/// 빌딩은 이 거리부터 입구·옥상 기계·난간을 뺀다
const FAR_TOWER: f32 = 120.0;

#[derive(Default)]
struct Buf {
    p: Vec<Vec3>,
    n: Vec<Vec3>,
    c: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    i: Vec<u32>,
}

/// 재질마다 모으는 조각들
#[derive(Default)]
pub struct Builder {
    layers: Vec<((Material, NightLight), Buf)>,
}

/// 벽 한 면: 바닥 가운데 `o`, 밖에서 볼 때 오른쪽 `r`, 바깥쪽 `out`.
/// 자리는 (u 옆, v 높이, w 밖으로)로 적는다.
#[derive(Clone, Copy)]
pub struct Wall {
    o: Vec3,
    r: Vec3,
    out: Vec3,
}

impl Wall {
    pub fn new(o: Vec3, out: Vec3) -> Self {
        Self {
            o,
            r: Vec3::Y.cross(out),
            out,
        }
    }

    pub fn r(&self) -> Vec3 {
        self.r
    }

    /// 네모난 건물의 앞(+z), 뒤, 오른쪽(+x), 왼쪽 벽과 그 너비
    fn four(w: f32, d: f32) -> [(Wall, f32); 4] {
        [
            (Wall::new(Vec3::Z * (d / 2.0), Vec3::Z), w),
            (Wall::new(Vec3::Z * (-d / 2.0), -Vec3::Z), w),
            (Wall::new(Vec3::X * (w / 2.0), Vec3::X), d),
            (Wall::new(Vec3::X * (-w / 2.0), -Vec3::X), d),
        ]
    }

    pub fn at(&self, u: f32, v: f32, w: f32) -> Vec3 {
        self.o + self.r * u + Vec3::Y * v + self.out * w
    }
}

pub type Span = (f32, f32);

impl Builder {
    fn layer(&mut self, m: Material, night: NightLight) -> &mut Buf {
        let key = (m, night);
        let i = match self.layers.iter().position(|l| l.0 == key) {
            Some(i) => i,
            None => {
                self.layers.push((key, Buf::default()));
                self.layers.len() - 1
            }
        };
        &mut self.layers[i].1
    }

    fn quad_uv(&mut self, m: Material, q: [Vec3; 4], c: Rgb, uv: [[f32; 2]; 4]) {
        let n = (q[1] - q[0]).cross(q[3] - q[0]);
        if n.length() < 1e-8 {
            return;
        }
        let n = n.normalize();
        let b = self.layer(m, NightLight::None);
        let at = b.p.len() as u32;
        b.p.extend(q);
        b.n.extend([n; 4]);
        b.c.extend([c; 4]);
        b.uv.extend(uv);
        b.i.extend([0, 1, 2, 0, 2, 3].map(|k| at + k));
    }

    /// 네모 한 장 (밖에서 볼 때 시계 반대 방향)
    pub fn quad(&mut self, m: Material, q: [Vec3; 4], c: Rgb) {
        self.quad_uv(m, q, c, [[-1.0; 2]; 4]);
    }

    pub fn tri(&mut self, m: Material, t: [Vec3; 3], c: Rgb) {
        let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize();
        let b = self.layer(m, NightLight::None);
        let at = b.p.len() as u32;
        b.p.extend(t);
        b.n.extend([n; 3]);
        b.c.extend([c; 3]);
        b.uv.extend([[-1.0; 2]; 3]);
        b.i.extend([at, at + 1, at + 2]);
    }

    /// 만들어 둔 모양을 옮겨 붙인다
    pub fn mesh(&mut self, m: Material, night: NightLight, shape: &MeshData, at: Mat4, c: Rgb) {
        let mut moved = MeshData::default();
        moved.append(shape, at);
        let b = self.layer(m, night);
        let from = b.p.len() as u32;
        for (p, n) in moved.positions_and_normals() {
            b.p.push(p);
            b.n.push(n);
            b.c.push(c);
            b.uv.push([-1.0; 2]);
        }
        b.i.extend(moved.index_list().iter().map(|i| i + from));
    }

    /// 벽에 붙은 상자 (벽에 닿는 면은 그리지 않는다)
    pub fn slab(&mut self, wall: &Wall, u: Span, v: Span, w: Span, m: Material, c: Rgb) {
        let p = |a: f32, b: f32, z: f32| wall.at(a, b, z);
        let ((u0, u1), (v0, v1), (w0, w1)) = (u, v, w);
        self.quad(
            m,
            [p(u0, v0, w1), p(u1, v0, w1), p(u1, v1, w1), p(u0, v1, w1)],
            c,
        );
        self.quad(
            m,
            [p(u1, v0, w1), p(u1, v0, w0), p(u1, v1, w0), p(u1, v1, w1)],
            c,
        );
        self.quad(
            m,
            [p(u0, v0, w0), p(u0, v0, w1), p(u0, v1, w1), p(u0, v1, w0)],
            c,
        );
        self.quad(
            m,
            [p(u0, v1, w1), p(u1, v1, w1), p(u1, v1, w0), p(u0, v1, w0)],
            c,
        );
        self.quad(
            m,
            [p(u0, v0, w0), p(u1, v0, w0), p(u1, v0, w1), p(u0, v0, w1)],
            c,
        );
    }

    /// 어디에나 놓는 상자 (여섯 면)
    pub fn block(&mut self, center: Vec3, size: Vec3, m: Material, c: Rgb) {
        let wall = Wall::new(center - Vec3::Y * (size.y / 2.0), Vec3::Z);
        let (x, z) = (size.x / 2.0, size.z / 2.0);
        self.slab(&wall, (-x, x), (0.0, size.y), (-z, z), m, c);
        let back = Wall::new(wall.o - Vec3::Z * z, -Vec3::Z);
        let p = |u: f32, v: f32| back.at(u, v, 0.0);
        self.quad(m, [p(-x, 0.0), p(x, 0.0), p(x, size.y), p(-x, size.y)], c);
    }

    /// 두 점을 잇는 각목
    pub fn beam(&mut self, a: Vec3, b: Vec3, thick: f32, m: Material, c: Rgb) {
        let d = (b - a).normalize();
        let side = if d.y.abs() > 0.95 {
            Vec3::X
        } else {
            Vec3::Y.cross(d).normalize()
        };
        let up = d.cross(side).normalize();
        let k = thick / 2.0;
        let ring = |o: Vec3| {
            [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .map(|(s, t)| o + side * (s * k) + up * (t * k))
        };
        let (p, q) = (ring(a), ring(b));
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.quad(m, [p[i], p[j], q[j], q[i]], c);
        }
        self.quad(m, [p[3], p[2], p[1], p[0]], c);
        self.quad(m, q, c);
    }

    /// 세운 원기둥 (아래 가운데, 반지름, 높이)
    pub fn tube(&mut self, at: Vec3, r: f32, h: f32, m: Material, c: Rgb) {
        let shape = crate::street_furniture::cylinder(12);
        let local = Mat4::from_translation(at + Vec3::Y * (h / 2.0))
            * Mat4::from_scale(Vec3::new(r * 2.0, h, r * 2.0));
        self.mesh(m, NightLight::None, &shape, local, c);
    }

    pub fn ball(&mut self, at: Vec3, size: Vec3, m: Material, c: Rgb) {
        let local = Mat4::from_translation(at) * Mat4::from_scale(size);
        self.mesh(m, NightLight::None, &MeshData::sphere(8, 6), local, c);
    }

    /// 밤에 켜지는 등
    pub fn light(&mut self, at: Vec3, size: Vec3) {
        let local = Mat4::from_translation(at) * Mat4::from_scale(size);
        self.mesh(
            Material::Plain,
            NightLight::Lamp,
            &MeshData::sphere(8, 6),
            local,
            LAMP,
        );
    }

    /// 꽃과 잎 무더기 (길이 방향 `along`으로 `len`만큼)
    pub fn greenery(
        &mut self,
        at: Vec3,
        along: Vec3,
        len: f32,
        size: f32,
        bloom: bool,
        rng: &mut Rng,
    ) {
        let n = (len / (size * 0.62)).ceil().max(1.0) as i32;
        let color = *rng.pick(&BLOOMS);
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32 - 0.5;
            let p = at + along * (t * len) + Vec3::Y * (size * rng.range(0.2, 0.45));
            let k = size * rng.range(0.85, 1.2);
            let green = *rng.pick(&GREENS);
            self.ball(p, Vec3::new(k, k * 0.9, k), Material::Plain, green);
            if bloom {
                for _ in 0..3 {
                    let q = Vec3::new(
                        rng.range(-0.4, 0.4),
                        rng.range(0.25, 0.5),
                        rng.range(-0.4, 0.4),
                    );
                    self.ball(p + q * k, Vec3::splat(k * 0.26), Material::Plain, color);
                }
            }
        }
    }

    /// 유리 한 장. `cells`: (가로 칸, 세로 칸)
    #[allow(clippy::too_many_arguments)]
    fn glass(
        &mut self,
        wall: &Wall,
        u: Span,
        v: Span,
        w: f32,
        kind: f32,
        seed: f32,
        cells: (f32, f32),
    ) {
        let size = ((u.1 - u.0) / cells.0, (v.1 - v.0) / cells.1);
        let c = [kind + seed.fract() * 0.9, size.0, size.1];
        let q = [(u.0, v.0), (u.1, v.0), (u.1, v.1), (u.0, v.1)].map(|(a, b)| wall.at(a, b, w));
        let uv = [
            [0.0, 0.0],
            [cells.0, 0.0],
            [cells.0, cells.1],
            [0.0, cells.1],
        ];
        self.quad_uv(Material::Glass, q, c, uv);
    }

    /// 구멍 난 벽: 구멍 둘레에는 안으로 들어간 옆면이 생긴다
    #[allow(clippy::too_many_arguments)]
    pub fn wall(
        &mut self,
        wall: &Wall,
        u: Span,
        v: Span,
        holes: &[(Span, Span)],
        deep: f32,
        m: Material,
        c: Rgb,
    ) {
        let cuts = |ends: Span, list: Vec<f32>| {
            let mut out = vec![ends.0, ends.1];
            out.extend(list.into_iter().filter(|x| *x > ends.0 && *x < ends.1));
            out.sort_by(f32::total_cmp);
            out.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
            out
        };
        let us = cuts(u, holes.iter().flat_map(|h| [h.0.0, h.0.1]).collect());
        let vs = cuts(v, holes.iter().flat_map(|h| [h.1.0, h.1.1]).collect());
        let p = |a: f32, b: f32, w: f32| wall.at(a, b, w);
        for y in vs.windows(2) {
            for x in us.windows(2) {
                let (cx, cy) = ((x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0);
                let open = |h: &(Span, Span)| cx > h.0.0 && cx < h.0.1 && cy > h.1.0 && cy < h.1.1;
                if !holes.iter().any(open) {
                    self.quad(
                        m,
                        [
                            p(x[0], y[0], 0.0),
                            p(x[1], y[0], 0.0),
                            p(x[1], y[1], 0.0),
                            p(x[0], y[1], 0.0),
                        ],
                        c,
                    );
                }
            }
        }
        for ((u0, u1), (v0, v1)) in holes.iter().copied() {
            let (v0, v1) = (v0.max(v.0), v1.min(v.1));
            if v1 <= v0 {
                continue;
            }
            self.quad(
                m,
                [
                    p(u0, v0, 0.0),
                    p(u0, v0, -deep),
                    p(u0, v1, -deep),
                    p(u0, v1, 0.0),
                ],
                c,
            );
            self.quad(
                m,
                [
                    p(u1, v0, -deep),
                    p(u1, v0, 0.0),
                    p(u1, v1, 0.0),
                    p(u1, v1, -deep),
                ],
                c,
            );
            self.quad(
                m,
                [
                    p(u0, v0, 0.0),
                    p(u1, v0, 0.0),
                    p(u1, v0, -deep),
                    p(u0, v0, -deep),
                ],
                c,
            );
            self.quad(
                m,
                [
                    p(u0, v1, -deep),
                    p(u1, v1, -deep),
                    p(u1, v1, 0.0),
                    p(u0, v1, 0.0),
                ],
                c,
            );
        }
    }

    /// 창틀: 둘레 나무와 가로세로 살
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        wall: &Wall,
        u: Span,
        v: Span,
        w: Span,
        thick: f32,
        bars: (i32, i32),
        c: Rgb,
    ) {
        let m = Material::Plain;
        self.slab(wall, (u.0, u.0 + thick), v, w, m, c);
        self.slab(wall, (u.1 - thick, u.1), v, w, m, c);
        self.slab(
            wall,
            (u.0 + thick, u.1 - thick),
            (v.0, v.0 + thick),
            w,
            m,
            c,
        );
        self.slab(
            wall,
            (u.0 + thick, u.1 - thick),
            (v.1 - thick, v.1),
            w,
            m,
            c,
        );
        let thin = thick * 0.6;
        let near = (w.0, w.1 - 0.02);
        for i in 1..=bars.0 {
            let x = u.0 + (u.1 - u.0) * i as f32 / (bars.0 + 1) as f32;
            self.slab(
                wall,
                (x - thin / 2.0, x + thin / 2.0),
                (v.0 + thick, v.1 - thick),
                near,
                m,
                c,
            );
        }
        for i in 1..=bars.1 {
            let y = v.0 + (v.1 - v.0) * i as f32 / (bars.1 + 1) as f32;
            self.slab(
                wall,
                (u.0 + thick, u.1 - thick),
                (y - thin / 2.0, y + thin / 2.0),
                near,
                m,
                c,
            );
        }
    }

    /// 정점 색이 든 모양을 그대로 옮겨 붙인다
    pub fn painted(&mut self, m: Material, shape: &MeshData, at: Mat4) {
        let mut moved = MeshData::default();
        moved.append(shape, at);
        let b = self.layer(m, NightLight::None);
        let from = b.p.len() as u32;
        for (i, (p, n)) in moved.positions_and_normals().enumerate() {
            b.p.push(p);
            b.n.push(n);
            b.c.push(moved.color(i));
            b.uv.push([-1.0; 2]);
        }
        b.i.extend(moved.index_list().iter().map(|i| i + from));
    }

    /// 감싸는 상자와 정점 수
    #[cfg(test)]
    pub fn extent(&self) -> (Vec3, Vec3, usize) {
        let far = Vec3::splat(1e9);
        let all = self.layers.iter().flat_map(|l| &l.1.p);
        all.fold((far, -far, 0), |(lo, hi, n), p| {
            (
                Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
                n + 1,
            )
        })
    }

    pub fn finish(self, renderer: &mut Renderer) -> Vec<Part> {
        self.layers
            .into_iter()
            .map(|((material, night), b)| {
                let mesh = MeshData::from_triangles(b.p, Some(b.n), b.i)
                    .and_then(|m| m.with_colors(b.c))
                    .and_then(|m| m.with_uvs(b.uv))
                    .expect("건물 메시");
                Part {
                    mesh: renderer.upload_mesh(&mesh),
                    local: Mat4::IDENTITY,
                    // 등은 밤에 이 색으로 빛난다 (정점 색과 곱한다)
                    color: [1.0; 3],
                    outline: false,
                    night,
                    surface: Default::default(),
                    material,
                }
            })
            .collect()
    }
}

/// 지은 건물: 가까운 모습과 먼 모습
#[derive(Clone)]
pub struct Built {
    pub parts: Vec<Part>,
    pub far: Vec<Part>,
    /// 이보다 멀면 `far`로 바꾼다
    pub far_at: f32,
    /// 이보다 멀면 그리지 않는다
    pub range: f32,
}

/// 지도의 모든 건물 (`WorldMap::buildings`와 같은 순서). 모두 문이 +z를 보게 지었다
pub struct Architecture {
    pub buildings: Vec<Built>,
}

/// 건물마다 정해진 수
fn seed_of(b: &Building) -> u64 {
    let c = b.footprint.center();
    let (x, z) = ((c.x * 8.0) as i64 as u64, (c.z * 8.0) as i64 as u64);
    x.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ z.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
}

/// 같은 크기의 집·가게가 갖는 모습의 수
const LOOKS: usize = 3;

/// 문이 +z를 보게 돌린 건물에서 문의 자리
fn door_of(b: &Building) -> f32 {
    b.door_side.signum() * (b.door_x - b.footprint.center().x)
}

impl Architecture {
    pub fn upload(renderer: &mut Renderer, map: &WorldMap) -> Self {
        let mut made: HashMap<[i32; 8], Built> = HashMap::new();
        let buildings = map
            .buildings
            .iter()
            .map(|b| {
                let look = Rng::new(seed_of(b)).index(LOOKS);
                // 빌딩만 겉모습 번호를 쓴다 (집과 가게는 같은 모양을 함께 쓴다)
                let style = match b.kind {
                    BuildingKind::Tower => terrive_shared::shops::tower_style(b),
                    _ => 0,
                };
                let cm = |v: f32| (v * 100.0).round() as i32;
                let (w, d) = (b.footprint.width(), b.footprint.depth());
                let key = [
                    b.kind as i32,
                    cm(w),
                    cm(d),
                    cm(b.height),
                    b.color as i32,
                    cm(door_of(b)),
                    look as i32,
                    style as i32,
                ];
                let build = || {
                    let far = raise(b, look, false).finish(renderer);
                    let size = (w * w + d * d).sqrt().max(b.height);
                    Built {
                        parts: raise(b, look, true).finish(renderer),
                        far,
                        far_at: match b.kind {
                            BuildingKind::House | BuildingKind::Shop => FAR,
                            _ => FAR_TOWER,
                        },
                        range: (size * 32.0).clamp(420.0, 3000.0),
                    }
                };
                made.entry(key).or_insert_with(build).clone()
            })
            .collect();
        Self { buildings }
    }
}

/// 건물 하나의 모양. `fine`이 아니면 멀리서 볼 간단한 모양
fn raise(b: &Building, look: usize, fine: bool) -> Builder {
    let mut out = Builder::default();
    let mut plan = Plan {
        style: 0,
        w: b.footprint.width(),
        d: b.footprint.depth(),
        h: b.height,
        door: door_of(b),
        color: b.color as usize,
        look,
        rng: Rng::new(look as u64 * 77 + b.color as u64 * 13 + (b.height * 10.0) as u64),
    };
    match b.kind {
        BuildingKind::House => plan.house(&mut out, fine),
        BuildingKind::Shop => plan.shop(&mut out, fine),
        BuildingKind::Office => plan.tower(&mut out, 3, true, fine),
        BuildingKind::Tower => {
            let floors = (b.height / 3.6).round().max(1.0) as i32;
            // 겉모습이 1층의 쓰임새와 맞는다
            plan.style = terrive_shared::shops::tower_style(b);
            plan.tower(&mut out, floors, false, fine)
        }
    }
    out
}

struct Plan {
    /// 빌딩 겉모습
    style: usize,
    w: f32,
    d: f32,
    h: f32,
    door: f32,
    color: usize,
    look: usize,
    rng: Rng,
}

impl Plan {
    fn rise(&self) -> f32 {
        (self.d * 0.36).clamp(2.0, 3.0)
    }

    fn wall_color(&self) -> Rgb {
        WALLS[self.color % WALLS.len()]
    }

    fn accent(&self) -> Rgb {
        ACCENTS[(self.color + self.look) % ACCENTS.len()]
    }

    /// 박공지붕의 비탈 높이 (용마루는 x 방향)
    fn slope(&self, z: f32) -> f32 {
        self.h + self.rise() * (1.0 - z.abs() / (self.d / 2.0))
    }

    /// 두께와 처마가 있는 박공지붕, 양 끝 삼각 벽, 물받이, 굴뚝
    fn roof(&mut self, b: &mut Builder, fine: bool) {
        let (hw, hd, h, rise) = (self.w / 2.0, self.d / 2.0, self.h, self.rise());
        let color = ROOFS[self.color % ROOFS.len()];
        let trim = if self.look == 0 { TIMBER } else { WHITE };
        // 처마는 비탈을 따라 더 내려온다
        let (side, eave) = (0.45, 0.5);
        let (x, z) = (hw + side, hd + eave);
        let low = self.slope(z);
        let top = h + rise;
        let thick = 0.16;
        let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        for s in [1.0f32, -1.0] {
            let tile = [
                p(-x * s, low, z * s),
                p(x * s, low, z * s),
                p(x * s, top, 0.0),
                p(-x * s, top, 0.0),
            ];
            b.quad(Material::RoofTiles, tile, color);
            if !fine {
                continue;
            }
            // 처마 밑과 앞 널
            let under = tile.map(|q| q - Vec3::Y * thick);
            b.quad(
                Material::Wood,
                [under[1], under[0], under[3], under[2]],
                trim,
            );
            b.quad(
                Material::Plain,
                [under[0], under[1], tile[1], tile[0]],
                trim,
            );
            // 물받이와 내림관
            let gutter = p(0.0, low - 0.07, (z + 0.05) * s);
            b.block(
                gutter,
                Vec3::new(x * 2.0, 0.11, 0.13),
                Material::Metal,
                STEEL,
            );
            for e in [-1.0f32, 1.0] {
                let head = p(e * (hw - 0.12), low - 0.1, z * s);
                let neck = p(e * (hw - 0.12), low - 0.45, (hd + 0.07) * s);
                b.beam(head, neck, 0.08, Material::Metal, STEEL);
                b.beam(neck, p(neck.x, 0.1, neck.z), 0.08, Material::Metal, STEEL);
            }
            // 서까래 끝
            let n = (self.w / 0.7).floor() as i32;
            for i in 0..=n {
                let rx = -hw + self.w * i as f32 / n as f32;
                let a = p(rx, self.slope(hd) - thick - 0.14, hd * s);
                b.beam(
                    a,
                    p(rx, low - thick - 0.03, (z - 0.06) * s),
                    0.09,
                    Material::Wood,
                    trim,
                );
            }
        }
        // 옆 삼각 벽
        let side_wall = if self.look == 2 {
            Material::Plaster
        } else {
            Material::Wood
        };
        let side_color = if self.look == 2 {
            self.wall_color()
        } else {
            trim.map(|c| c * 1.15)
        };
        for s in [1.0f32, -1.0] {
            let t = [
                p(hw * s, h, hd * s),
                p(hw * s, h, -hd * s),
                p(hw * s, top, 0.0),
            ];
            b.tri(side_wall, t, side_color);
            if !fine {
                continue;
            }
            // 박공 널, 다락 창
            for e in [1.0f32, -1.0] {
                let (a, c) = (p(x * s, low - 0.06, z * e), p(x * s, top - 0.06, 0.0));
                b.beam(a, c, 0.2, Material::Plain, trim);
            }
            let wall = Wall::new(p(hw * s, h, 0.0), Vec3::X * s);
            let (u, v) = ((-0.42, 0.42), (rise * 0.2, rise * 0.2 + 0.95));
            b.glass(&wall, u, v, 0.02, HOME, 0.3 + 0.2 * s, (1.0, 1.0));
            b.frame(
                &wall,
                (u.0 - 0.08, u.1 + 0.08),
                (v.0 - 0.08, v.1 + 0.08),
                (0.0, 0.08),
                0.09,
                (1, 1),
                WHITE,
            );
            b.slab(
                &wall,
                (-0.62, 0.62),
                (v.0 - 0.16, v.0 - 0.08),
                (0.0, 0.14),
                Material::Plain,
                WHITE,
            );
        }
        if !fine {
            return;
        }
        // 용마루 기와
        let n = (x * 2.0 / 0.42).round() as i32;
        for i in 0..n {
            let rx = -x + (i as f32 + 0.5) * 2.0 * x / n as f32;
            let k = if i % 2 == 0 { 0.26 } else { 0.23 };
            b.block(
                p(rx, top + 0.02, 0.0),
                Vec3::new(2.0 * x / n as f32, k * 0.6, k),
                Material::RoofTiles,
                color.map(|c| c * 0.85),
            );
        }
        // 굴뚝: 뒤쪽 비탈
        let cz = -hd * 0.42;
        let foot = self.slope(cz) - 0.6;
        let at = p(self.w * 0.3, foot, cz);
        b.block(
            at + Vec3::Y * 0.85,
            Vec3::new(0.62, 1.7, 0.62),
            Material::Brick,
            [1.0, 0.92, 0.88],
        );
        b.block(
            at + Vec3::Y * 1.74,
            Vec3::new(0.78, 0.12, 0.78),
            Material::Concrete,
            STONE,
        );
        for s in [-0.14f32, 0.14] {
            b.tube(
                at + Vec3::new(s, 1.8, 0.0),
                0.09,
                0.3,
                Material::Plain,
                [0.62, 0.30, 0.18],
            );
        }
    }

    /// 지붕 앞 비탈의 지붕창
    fn dormer(&mut self, b: &mut Builder, x: f32) {
        let (hd, rise) = (self.d / 2.0, self.rise());
        let front = hd * 0.66;
        let base = self.slope(front) - 0.05;
        let tall = 1.0f32.min(self.h + rise - base - 0.62);
        let (half, over) = (0.72, 0.2);
        let color = ROOFS[self.color % ROOFS.len()];
        let wall = Wall::new(Vec3::new(x, base, front), Vec3::Z);
        let hole = ((-0.46, 0.46), (0.18, tall - 0.06));
        b.wall(
            &wall,
            (-half, half),
            (0.0, tall),
            &[hole],
            0.08,
            Material::Plaster,
            self.wall_color(),
        );
        b.glass(&wall, hole.0, hole.1, -0.08, HOME, 0.71, (1.0, 1.0));
        b.frame(&wall, hole.0, hole.1, (-0.08, 0.02), 0.07, (1, 1), WHITE);
        let p = |u: f32, v: f32, z: f32| Vec3::new(x + u, base + v, z);
        for s in [-1.0f32, 1.0] {
            // 옆벽 (안쪽은 큰 지붕 속에 묻힌다)
            let (a, c) = (front, 0.0);
            let q = [
                p(half * s, 0.0, a),
                p(half * s, 0.0, c),
                p(half * s, tall, c),
                p(half * s, tall, a),
            ];
            let q = if s > 0.0 { q } else { [q[1], q[0], q[3], q[2]] };
            b.quad(Material::Plaster, q, self.wall_color());
            // 작은 박공지붕
            let peak = tall + 0.5;
            let drop = tall - 0.5 * over / half;
            let e = (half + over) * s;
            let q = [
                p(e, drop, a + over),
                p(e, drop, c),
                p(0.0, peak, c),
                p(0.0, peak, a + over),
            ];
            let q = if s > 0.0 { q } else { [q[1], q[0], q[3], q[2]] };
            b.quad(Material::RoofTiles, q, color);
            let q = q.map(|v| v - Vec3::Y * 0.1);
            b.quad(Material::Plain, [q[1], q[0], q[3], q[2]], WHITE);
            b.beam(
                p(e, drop - 0.04, a + over),
                p(0.0, peak - 0.04, a + over),
                0.13,
                Material::Plain,
                WHITE,
            );
        }
        b.tri(
            Material::Plaster,
            [
                p(-half, tall, front),
                p(half, tall, front),
                p(0.0, tall + 0.5, front),
            ],
            self.wall_color(),
        );
    }

    /// 벽 하나에 낸 창: 유리, 창틀, 창턱, 머릿돌 (덧창과 꽃 상자)
    fn window(&mut self, b: &mut Builder, wall: &Wall, u: Span, v: Span, dressed: bool) {
        let seed = self.rng.next_f32();
        b.glass(wall, u, v, -0.13, HOME, seed, (1.0, 1.0));
        b.frame(wall, u, v, (-0.13, -0.05), 0.075, (1, 1), WHITE);
        // 창턱과 머릿단
        b.slab(
            wall,
            (u.0 - 0.12, u.1 + 0.12),
            (v.0 - 0.1, v.0),
            (0.0, 0.13),
            Material::Concrete,
            PALE,
        );
        let head = if self.look == 0 {
            (Material::Wood, TIMBER)
        } else {
            (Material::Concrete, PALE)
        };
        b.slab(
            wall,
            (u.0 - 0.14, u.1 + 0.14),
            (v.1, v.1 + 0.15),
            (0.0, 0.06),
            head.0,
            head.1,
        );
        if !dressed {
            return;
        }
        let c = self.accent();
        for s in [-1.0f32, 1.0] {
            let edge = if s < 0.0 { u.0 } else { u.1 };
            let (a, z) = (edge + 0.03 * s, edge + 0.42 * s);
            let span = (a.min(z), a.max(z));
            b.slab(wall, span, (v.0, v.1), (0.0, 0.05), Material::Plain, c);
            // 덧창의 비늘살
            let n = 9;
            for i in 0..n {
                let y = v.0 + 0.08 + (v.1 - v.0 - 0.16) * (i as f32 + 0.5) / n as f32;
                let slat = (span.0 + 0.05, span.1 - 0.05);
                b.slab(
                    wall,
                    slat,
                    (y - 0.03, y + 0.03),
                    (0.05, 0.068),
                    Material::Plain,
                    c.map(|k| k * 1.5),
                );
            }
        }
        // 꽃 상자
        let (y, mid) = (v.0 - 0.36, (u.0 + u.1) / 2.0);
        let half = (u.1 - u.0) / 2.0 - 0.02;
        b.slab(
            wall,
            (mid - half, mid + half),
            (y, y + 0.24),
            (0.0, 0.26),
            Material::Wood,
            TIMBER,
        );
        let along = wall.r;
        b.greenery(
            wall.at(mid, y + 0.18, 0.13),
            along,
            half * 2.0 - 0.1,
            0.24,
            true,
            &mut self.rng,
        );
    }

    /// 집: 돌 받침, 회벽(또는 벽돌·널벽), 나무 띠, 현관, 창, 지붕
    fn house(mut self, b: &mut Builder, fine: bool) {
        let (w, d, h) = (self.w, self.d, self.h);
        let color = self.wall_color();
        let upper = if self.look == 2 {
            Material::Wood
        } else {
            Material::Plaster
        };
        let upper_c = if self.look == 2 {
            color.map(|c| c * 1.25)
        } else {
            color
        };
        self.roof(b, fine);
        if !fine {
            for (wall, len) in Wall::four(w, d) {
                b.wall(
                    &wall,
                    (-len / 2.0, len / 2.0),
                    (0.0, h),
                    &[],
                    0.0,
                    upper,
                    upper_c,
                );
                let n = ((len - 1.5) / 2.1).floor().max(1.0) as i32;
                for i in 0..n {
                    let x = -len / 2.0 + 0.75 + (i as f32 + 0.5) * (len - 1.5) / n as f32;
                    let u = (x - 0.6, x + 0.6);
                    b.glass(
                        &wall,
                        u,
                        (0.95, 2.4),
                        0.03,
                        HOME,
                        0.17 * i as f32,
                        (1.0, 1.0),
                    );
                }
            }
            return;
        }
        let trim = if self.look == 0 {
            (Material::Wood, TIMBER)
        } else {
            (Material::Plain, WHITE)
        };
        // 벽돌 받침이 높은 집, 낮은 돌 받침이 있는 집
        let (base_h, base_m, base_c) = match self.look {
            1 => (0.95, Material::Brick, [1.0, 0.95, 0.9]),
            _ => (0.42, Material::Concrete, STONE),
        };
        for (k, (wall, len)) in Wall::four(w, d).into_iter().enumerate() {
            let half = len / 2.0;
            let front = k == 0;
            let sill = if self.look == 1 { 1.08 } else { 0.95 };
            let mut holes = Vec::new();
            let n = if k < 2 {
                ((len - 1.5) / 2.1).floor().max(1.0) as i32
            } else {
                2
            };
            let mut windows = Vec::new();
            for i in 0..n {
                let x = -half + 0.75 + (i as f32 + 0.5) * (len - 1.5) / n as f32;
                if front && (x - self.door).abs() < 1.75 {
                    continue;
                }
                let u = (x - 0.56, x + 0.56);
                holes.push((u, (sill, 2.42)));
                windows.push(u);
            }
            let door = ((self.door - 0.55, self.door + 0.55), (0.0, 2.25));
            if front {
                holes.push(door);
            }
            b.wall(
                &wall,
                (-half, half),
                (base_h, h),
                &holes,
                0.13,
                upper,
                upper_c,
            );
            let low = if front {
                vec![((door.0.0, door.0.1), (0.0, base_h))]
            } else {
                Vec::new()
            };
            // 받침은 벽보다 조금 나와 있다
            let foot = Wall {
                o: wall.o + wall.out * 0.07,
                ..wall
            };
            b.wall(
                &foot,
                (-half - 0.07, half + 0.07),
                (0.0, base_h),
                &low,
                0.2,
                base_m,
                base_c,
            );
            let lip = wall.at(0.0, base_h, 0.0);
            let cap = Wall { o: lip, ..wall };
            for u in split((-half - 0.1, half + 0.1), front.then_some(door.0)) {
                b.slab(
                    &cap,
                    u,
                    (-0.03, 0.06),
                    (0.0, 0.11),
                    Material::Concrete,
                    PALE,
                );
            }
            for u in windows {
                self.window(b, &wall, u, (sill, 2.42), front || k == 1);
            }
            // 허리 띠와 그 위 나무 뼈대
            b.slab(
                &wall,
                (-half - 0.06, half + 0.06),
                (2.82, 3.0),
                (0.0, 0.07),
                trim.0,
                trim.1,
            );
            b.slab(
                &wall,
                (-half - 0.06, half + 0.06),
                (h - 0.24, h - 0.08),
                (0.0, 0.07),
                trim.0,
                trim.1,
            );
            for s in [-1.0f32, 1.0] {
                let e = half * s;
                let u = (e.min(e - 0.16 * s), e.max(e - 0.16 * s));
                b.slab(&wall, u, (base_h, h), (0.0, 0.07), trim.0, trim.1);
            }
            if self.look == 0 {
                let bays = (len / 1.35).round().max(2.0) as i32;
                for i in 0..bays {
                    let x0 = -half + len * i as f32 / bays as f32;
                    let x1 = x0 + len / bays as f32;
                    if i > 0 {
                        b.slab(
                            &wall,
                            (x0 - 0.06, x0 + 0.06),
                            (3.0, h - 0.18),
                            (0.0, 0.06),
                            trim.0,
                            trim.1,
                        );
                    }
                    let (a, c) = if i % 2 == 0 { (x0, x1) } else { (x1, x0) };
                    b.beam(
                        wall.at(a, 3.02, 0.0),
                        wall.at(c, h - 0.2, 0.0),
                        0.1,
                        trim.0,
                        trim.1,
                    );
                }
            }
        }
        self.porch(b);
        // 지붕창: 문에서 비켜선 쪽
        if self.look != 1 {
            let x = if self.door > 0.5 { -w * 0.24 } else { w * 0.24 };
            self.dormer(b, x);
        }
        // 옆벽: 실외기와 계량기
        let (side, _) = Wall::four(w, d)[2 + self.look % 2];
        self.ac_unit(b, side.at(-d * 0.28, 0.0, 0.42), side.out);
    }

    /// 현관: 디딤돌, 널문, 작은 박공 지붕, 등
    fn porch(&mut self, b: &mut Builder) {
        let wall = Wall::new(Vec3::new(self.door, 0.0, self.d / 2.0), Vec3::Z);
        let c = self.accent();
        b.slab(
            &wall,
            (-0.95, 0.95),
            (0.0, 0.09),
            (0.0, 0.85),
            Material::Concrete,
            STONE,
        );
        // 문틀과 문짝
        b.frame(
            &wall,
            (-0.55, 0.55),
            (0.0, 2.25),
            (-0.13, 0.05),
            0.08,
            (0, 0),
            WHITE,
        );
        b.slab(
            &wall,
            (-0.47, 0.47),
            (0.08, 2.17),
            (-0.16, -0.1),
            Material::Wood,
            c.map(|k| k * 2.2),
        );
        for (u, v) in [((-0.36, -0.05), (0.25, 0.95)), ((0.05, 0.36), (0.25, 0.95))] {
            b.slab(
                &wall,
                u,
                v,
                (-0.1, -0.08),
                Material::Wood,
                c.map(|k| k * 1.6),
            );
        }
        b.glass(
            &wall,
            (-0.34, 0.34),
            (1.2, 1.98),
            -0.095,
            HOME,
            0.4,
            (1.0, 1.0),
        );
        b.frame(
            &wall,
            (-0.38, 0.38),
            (1.16, 2.02),
            (-0.1, -0.07),
            0.05,
            (1, 1),
            c.map(|k| k * 1.3),
        );
        b.ball(
            wall.at(0.38, 1.05, -0.06),
            Vec3::splat(0.075),
            Material::Metal,
            [0.75, 0.58, 0.25],
        );
        // 지붕: 벽에서 나온 버팀목 위에
        let roof = ROOFS[self.color % ROOFS.len()];
        let (half, out, y, peak) = (1.12, 1.05, 2.5, 3.02);
        for s in [-1.0f32, 1.0] {
            let q = [
                wall.at(half * s, y, out),
                wall.at(half * s, y, 0.0),
                wall.at(0.0, peak, 0.0),
                wall.at(0.0, peak, out),
            ];
            let q = if s > 0.0 { q } else { [q[1], q[0], q[3], q[2]] };
            b.quad(Material::RoofTiles, q, roof);
            let q = q.map(|v| v - Vec3::Y * 0.09);
            b.quad(Material::Wood, [q[1], q[0], q[3], q[2]], WHITE);
            b.beam(
                wall.at(half * s, y - 0.04, out),
                wall.at(0.0, peak - 0.04, out),
                0.12,
                Material::Plain,
                WHITE,
            );
            let k = 0.92 * s;
            b.beam(
                wall.at(k, 1.75, 0.03),
                wall.at(k, y - 0.08, 0.82),
                0.09,
                Material::Wood,
                TIMBER,
            );
            b.beam(
                wall.at(k, y - 0.07, 0.0),
                wall.at(k, y - 0.07, out - 0.05),
                0.09,
                Material::Wood,
                TIMBER,
            );
            // 벽 등
            let at = wall.at(0.78 * s, 1.95, 0.12);
            b.block(
                at + Vec3::Y * 0.14,
                Vec3::new(0.15, 0.04, 0.15),
                Material::Metal,
                DARK,
            );
            b.block(
                at - Vec3::Y * 0.13,
                Vec3::new(0.12, 0.03, 0.12),
                Material::Metal,
                DARK,
            );
            b.light(at, Vec3::new(0.12, 0.22, 0.12));
        }
        // 화분 둘과 우편함
        for s in [-1.0f32, 1.0] {
            let at = wall.at(0.82 * s, 0.09, 0.35);
            b.tube(at, 0.15, 0.28, Material::Plain, [0.60, 0.28, 0.17]);
            b.greenery(
                at + Vec3::Y * 0.27,
                Vec3::X,
                0.2,
                0.36,
                s > 0.0,
                &mut self.rng,
            );
        }
        b.slab(
            &wall,
            (1.25, 1.55),
            (1.15, 1.45),
            (0.0, 0.14),
            Material::Metal,
            c.map(|k| k * 1.4),
        );
    }

    /// 실외기 (바닥 가운데 자리)
    fn ac_unit(&mut self, b: &mut Builder, at: Vec3, out: Vec3) {
        let size = if out.x.abs() > 0.5 {
            Vec3::new(0.36, 0.62, 0.86)
        } else {
            Vec3::new(0.86, 0.62, 0.36)
        };
        b.block(
            at + Vec3::Y * 0.4,
            size,
            Material::Metal,
            [0.80, 0.80, 0.77],
        );
        let wall = Wall::new(at + out * 0.18, out);
        for i in 0..7 {
            let y = 0.18 + i as f32 * 0.07;
            b.slab(
                &wall,
                (-0.36, 0.16),
                (y, y + 0.03),
                (0.0, 0.012),
                Material::Plain,
                DARK,
            );
        }
    }

    /// 가게: 칠한 앞판, 큰 진열창, 줄무늬 천 차양, 간판 자리, 내놓은 물건
    fn shop(mut self, b: &mut Builder, fine: bool) {
        let (w, d, h) = (self.w, self.d, self.h);
        let (color, accent) = (self.wall_color(), self.accent());
        let brick = self.look == 1;
        let (body, body_c) = if brick {
            (Material::Brick, [1.05, 0.98, 0.92])
        } else {
            (Material::Plaster, color)
        };
        self.roof(b, fine);
        let half = w / 2.0;
        let front = Wall::new(Vec3::Z * (d / 2.0), Vec3::Z);
        // 앞면: 문 양옆으로 진열창
        let door = (self.door - 0.6, self.door + 0.6);
        let bays: Vec<Span> = [(-half + 0.4, door.0 - 0.28), (door.1 + 0.28, half - 0.4)]
            .into_iter()
            .filter(|s| s.1 - s.0 > 0.8)
            .collect();
        let (sill, top) = (0.55, 2.42);
        if !fine {
            for (wall, len) in Wall::four(w, d) {
                b.wall(
                    &wall,
                    (-len / 2.0, len / 2.0),
                    (0.0, h),
                    &[],
                    0.0,
                    body,
                    body_c,
                );
            }
            for u in &bays {
                b.glass(&front, *u, (sill, top), 0.03, STORE, 0.3, (1.0, 1.0));
                b.quad(
                    Material::Plain,
                    [
                        front.at(u.0, 2.1, 1.05),
                        front.at(u.1, 2.1, 1.05),
                        front.at(u.1, 2.52, 0.0),
                        front.at(u.0, 2.52, 0.0),
                    ],
                    accent.map(|c| c * 1.8),
                );
            }
            return;
        }
        let mut holes: Vec<(Span, Span)> = bays.iter().map(|u| (*u, (sill, top))).collect();
        holes.push((door, (0.0, top)));
        b.wall(&front, (-half, half), (0.0, h), &holes, 0.2, body, body_c);
        // 앞판: 기둥, 아래 널, 간판 바탕, 돌림띠
        let paint = accent;
        for u in &bays {
            b.slab(
                &front,
                *u,
                (0.12, sill - 0.04),
                (0.0, 0.05),
                Material::Plain,
                paint,
            );
            let n = ((u.1 - u.0) / 0.62).round().max(1.0);
            for i in 0..n as i32 {
                let x = u.0 + (u.1 - u.0) * (i as f32 + 0.5) / n;
                let k = (u.1 - u.0) / n / 2.0 - 0.06;
                b.slab(
                    &front,
                    (x - k, x + k),
                    (0.18, sill - 0.1),
                    (0.05, 0.075),
                    Material::Plain,
                    paint.map(|c| c * 1.45),
                );
            }
            b.slab(
                &front,
                (u.0 - 0.05, u.1 + 0.05),
                (sill - 0.05, sill + 0.03),
                (-0.1, 0.12),
                Material::Plain,
                WHITE,
            );
            let seed = self.rng.next_f32();
            b.glass(&front, *u, (sill, top), -0.18, STORE, seed, (1.0, 1.0));
            let bars = ((u.1 - u.0) / 1.3).round() as i32 - 1;
            b.frame(
                &front,
                *u,
                (sill, top),
                (-0.18, -0.08),
                0.07,
                (bars.max(0), 0),
                paint,
            );
            b.slab(
                &front,
                (u.0, u.1),
                (2.0, 2.05),
                (-0.16, -0.1),
                Material::Plain,
                paint,
            );
        }
        for x in [-half + 0.18, door.0 - 0.14, door.1 + 0.14, half - 0.18] {
            b.slab(
                &front,
                (x - 0.12, x + 0.12),
                (0.0, 2.5),
                (0.0, 0.08),
                Material::Plain,
                paint,
            );
            b.slab(
                &front,
                (x - 0.16, x + 0.16),
                (0.0, 0.14),
                (0.0, 0.11),
                Material::Concrete,
                STONE,
            );
            b.slab(
                &front,
                (x - 0.16, x + 0.16),
                (2.4, 2.5),
                (0.0, 0.11),
                Material::Plain,
                WHITE,
            );
        }
        b.slab(
            &front,
            (-half + 0.05, half - 0.05),
            (2.5, 3.55),
            (0.0, 0.03),
            Material::Plain,
            paint,
        );
        b.slab(
            &front,
            (-half - 0.05, half + 0.05),
            (3.55, 3.72),
            (0.0, 0.16),
            Material::Plain,
            WHITE,
        );
        b.slab(
            &front,
            (-half - 0.02, half + 0.02),
            (3.46, 3.55),
            (0.0, 0.09),
            Material::Plain,
            WHITE,
        );
        // 유리문
        b.glass(&front, door, (0.05, 2.1), -0.19, STORE, 0.55, (1.0, 1.0));
        b.frame(
            &front,
            door,
            (0.05, 2.1),
            (-0.19, -0.1),
            0.1,
            (0, 0),
            paint.map(|c| c * 1.3),
        );
        b.glass(&front, door, (2.1, top), -0.19, STORE, 0.15, (1.0, 1.0));
        b.slab(
            &front,
            (door.1 - 0.2, door.1 - 0.16),
            (0.9, 1.35),
            (-0.1, -0.03),
            Material::Metal,
            [0.75, 0.60, 0.28],
        );
        b.slab(
            &front,
            (door.0 - 0.25, door.1 + 0.25),
            (0.0, 0.06),
            (0.0, 0.55),
            Material::Concrete,
            STONE,
        );
        // 차양: 진열창마다
        for u in &bays {
            self.awning(b, &front, (u.0 - 0.1, u.1 + 0.1), 2.52, accent);
        }
        // 간판을 비추는 등
        for i in 0..4 {
            let x = -half + w * (i as f32 + 0.5) / 4.0;
            let (a, c) = (front.at(x, 3.62, 0.14), front.at(x, 3.72, 0.5));
            b.beam(a, c, 0.035, Material::Metal, DARK);
            b.ball(
                c - Vec3::Y * 0.03,
                Vec3::new(0.2, 0.14, 0.2),
                Material::Metal,
                DARK,
            );
            b.light(c - Vec3::Y * 0.09, Vec3::splat(0.1));
        }
        // 옆과 뒤: 창과 받침
        for (k, (wall, len)) in Wall::four(w, d).into_iter().enumerate().skip(1) {
            let half = len / 2.0;
            let n = if k == 1 { 3 } else { 2 };
            let list: Vec<Span> = (0..n)
                .map(|i| -half + len * (i as f32 + 0.5) / n as f32)
                .map(|x| (x - 0.56, x + 0.56))
                .collect();
            let holes: Vec<_> = list.iter().map(|u| (*u, (1.0, 2.42))).collect();
            b.wall(&wall, (-half, half), (0.0, h), &holes, 0.13, body, body_c);
            for u in list {
                self.window(b, &wall, u, (1.0, 2.42), false);
            }
            b.slab(
                &wall,
                (-half - 0.05, half + 0.05),
                (0.0, 0.4),
                (0.0, 0.07),
                Material::Concrete,
                STONE,
            );
            b.slab(
                &wall,
                (-half, half),
                (2.95, 3.1),
                (0.0, 0.06),
                Material::Concrete,
                PALE,
            );
            b.slab(
                &wall,
                (-half, half),
                (h - 0.22, h - 0.08),
                (0.0, 0.07),
                Material::Plain,
                WHITE,
            );
        }
        self.ac_unit(b, Vec3::new(w * 0.3, 0.0, -d / 2.0 - 0.42), -Vec3::Z);
        self.goods(b, &front, &bays);
        let x = if self.door.abs() < 0.5 {
            0.0
        } else {
            -self.door
        };
        if self.look != 2 {
            self.dormer(b, x);
        }
    }

    /// 줄무늬 천 차양: 아래 끝은 물결 모양으로 늘어진다
    fn awning(&mut self, b: &mut Builder, wall: &Wall, u: Span, y: f32, color: Rgb) {
        let n = (((u.1 - u.0) / 0.3).round() as i32).max(3) | 1;
        let (out, drop) = (1.05, 0.42);
        let bright = color.map(|c| (c * 2.4).min(0.95));
        for i in 0..n {
            let a = u.0 + (u.1 - u.0) * i as f32 / n as f32;
            let c = u.0 + (u.1 - u.0) * (i + 1) as f32 / n as f32;
            let paint = if i % 2 == 0 { bright } else { WHITE };
            let m = Material::Plain;
            // 살짝 처진 천: 두 단
            let steps = [(0.0, y), (out * 0.55, y - drop * 0.5), (out, y - drop)];
            for s in steps.windows(2) {
                let q = [
                    wall.at(a, s[1].1, s[1].0),
                    wall.at(c, s[1].1, s[1].0),
                    wall.at(c, s[0].1, s[0].0),
                    wall.at(a, s[0].1, s[0].0),
                ];
                b.quad(m, q, paint);
                b.quad(
                    m,
                    [q[1], q[0], q[3], q[2]].map(|p| p - Vec3::Y * 0.015),
                    paint.map(|k| k * 0.7),
                );
            }
            // 물결 끝단
            let mid = (a + c) / 2.0;
            let edge = y - drop;
            let q = [
                wall.at(a, edge - 0.13, out),
                wall.at(c, edge - 0.13, out),
                wall.at(c, edge, out),
                wall.at(a, edge, out),
            ];
            b.quad(m, q, paint);
            b.quad(m, [q[1], q[0], q[3], q[2]], paint);
            let tip = [
                wall.at(a, edge - 0.13, out),
                wall.at(mid, edge - 0.21, out),
                wall.at(c, edge - 0.13, out),
            ];
            b.tri(m, tip, paint);
            b.tri(m, [tip[2], tip[1], tip[0]], paint);
        }
        for e in [u.0 + 0.03, u.1 - 0.03] {
            b.beam(
                wall.at(e, y - drop - 0.02, out - 0.02),
                wall.at(e, y - drop - 0.1, 0.0),
                0.035,
                Material::Metal,
                STEEL,
            );
        }
    }

    /// 가게 앞에 내놓은 것: 과일 상자, 화분, 세움 간판
    fn goods(&mut self, b: &mut Builder, wall: &Wall, bays: &[Span]) {
        for (i, u) in bays.iter().enumerate() {
            let mid = (u.0 + u.1) / 2.0;
            if (i + self.look).is_multiple_of(2) {
                for k in 0..2 {
                    let x = mid - 0.5 + k as f32 * 0.85;
                    let at = wall.at(x, 0.0, 0.42);
                    b.block(
                        at + Vec3::Y * 0.2,
                        Vec3::new(0.66, 0.4, 0.5),
                        Material::Wood,
                        [0.80, 0.60, 0.40],
                    );
                    b.block(
                        at + Vec3::new(0.0, 0.46, 0.0),
                        Vec3::new(0.72, 0.13, 0.56),
                        Material::Wood,
                        [0.95, 0.74, 0.50],
                    );
                    let c = BLOOMS[(k + self.color) % 3];
                    for j in 0..12 {
                        let p = Vec3::new(
                            (j % 4) as f32 * 0.155 - 0.23,
                            0.55,
                            (j / 4) as f32 * 0.155 - 0.155,
                        );
                        let r = self.rng.range(0.135, 0.165);
                        b.ball(at + p, Vec3::splat(r), Material::Plain, c);
                    }
                }
            } else {
                for k in 0..3 {
                    let at = wall.at(mid + (k as f32 - 1.0) * 0.6, 0.0, 0.36);
                    b.tube(
                        at,
                        0.17,
                        0.32,
                        Material::Plain,
                        [[0.60, 0.28, 0.17], PALE][k % 2],
                    );
                    b.greenery(
                        at + Vec3::Y * 0.3,
                        Vec3::X,
                        0.24,
                        0.42,
                        k != 1,
                        &mut self.rng,
                    );
                }
            }
        }
        // 세움 간판
        let at = wall.at(self.door + 0.95, 0.0, 0.75);
        for s in [-1.0f32, 1.0] {
            let (a, c) = (
                at + Vec3::new(0.0, 0.42, 0.13 * s),
                Vec3::new(0.5, 0.8, 0.03),
            );
            b.block(a, c, Material::Wood, TIMBER);
            b.block(
                a + Vec3::new(0.0, 0.03, 0.017 * s),
                Vec3::new(0.42, 0.62, 0.01),
                Material::Plain,
                [0.05, 0.07, 0.06],
            );
            for i in 0..4 {
                let y = 0.2 - i as f32 * 0.12;
                let wide = self.rng.range(0.16, 0.3);
                b.block(
                    a + Vec3::new(0.0, y, 0.024 * s),
                    Vec3::new(wide, 0.03, 0.006),
                    Material::Plain,
                    WHITE,
                );
            }
        }
    }

    /// 빌딩과 회사: 유리는 안으로 들이고 기둥과 층 띠를 앞세운다. 바깥 면은 바닥 네모에 맞춘다
    fn tower(mut self, b: &mut Builder, floors: i32, office: bool, fine: bool) {
        let (w, d, h) = (self.w, self.d, self.h);
        let fh = h / floors as f32;
        let color = TOWERS[self.color % TOWERS.len()];
        // 0 돌기둥, 1 가로 띠창, 2 유리 벽, 3 발코니 아파트
        let style = if office { 1 } else { self.style };
        let body = match (style, self.color % 3) {
            (0, 2) | (3, 1) => (Material::Brick, [1.0, 0.95, 0.9]),
            (2, _) => (Material::Metal, color.map(|c| c * 0.42)),
            _ => (Material::Concrete, color),
        };
        let trim = (Material::Concrete, color.map(|c| (c * 1.1).min(1.1)));
        let deep = 0.38;
        // 벽마다 기둥 너비, 층 띠 (바닥 아래, 위, 앞면 깊이)
        let (pier, below, above, push) = match style {
            0 => (0.95, 0.45, 0.75, -0.14),
            1 => (0.16, 0.5, 0.85, 0.0),
            2 => (0.12, 0.18, 0.12, -0.2),
            _ => (0.6, 0.35, 0.25, -0.05),
        };
        let kind = if style == 3 { HOME } else { WORK };
        let ground = if office || style == 2 || self.look == 1 {
            WORK
        } else {
            STORE
        };
        for (side, (wall, len)) in Wall::four(w, d).into_iter().enumerate() {
            let half = len / 2.0;
            let bay = if style == 3 { 3.6 } else { 3.0 };
            let bays = ((len - 1.4) / bay).round().max(2.0) as i32;
            let (from, to) = (-half + 0.7, half - 0.7);
            let bw = (to - from) / bays as f32;
            let seed = 0.13 + side as f32 * 0.21 + self.look as f32 * 0.07;
            b.glass(
                &wall,
                (from, to),
                (0.0, fh),
                -deep,
                ground,
                seed,
                (bays as f32, 1.0),
            );
            b.glass(
                &wall,
                (from, to),
                (fh, h),
                -deep,
                kind,
                seed,
                (bays as f32, floors as f32 - 1.0),
            );
            // 모서리 기둥
            for s in [-1.0f32, 1.0] {
                let e = half * s;
                let u = (e.min(e - 0.7 * s), e.max(e - 0.7 * s));
                b.slab(&wall, u, (0.0, h), (-deep, 0.0), body.0, body.1);
            }
            // 층 띠
            for f in 1..floors {
                let y = f as f32 * fh;
                let first = f == 1;
                let (m, c, out) = if first {
                    (trim.0, trim.1, 0.0)
                } else {
                    (body.0, body.1, push)
                };
                b.slab(
                    &wall,
                    (from, to),
                    (y - below, y + above),
                    (-deep, out),
                    m,
                    c,
                );
                if style == 0 || first {
                    b.slab(
                        &wall,
                        (from, to),
                        (y + above, y + above + 0.1),
                        (-deep, out + 0.04),
                        trim.0,
                        trim.1,
                    );
                }
            }
            b.slab(
                &wall,
                (from, to),
                (h - below - 0.4, h),
                (-deep, 0.0),
                body.0,
                body.1,
            );
            // 기둥
            for i in 1..bays {
                let x = from + i as f32 * bw;
                let fin = style == 2 && i % 2 == 0;
                let (k, out) = match style {
                    2 if fin => (0.1, 0.0),
                    2 => (0.05, -0.24),
                    1 => (0.08, -0.12),
                    _ => (pier / 2.0, 0.0),
                };
                let m = if style == 1 {
                    (Material::Metal, DARK)
                } else {
                    body
                };
                b.slab(
                    &wall,
                    (x - k, x + k),
                    (fh + above, h),
                    (-deep, out),
                    m.0,
                    m.1,
                );
                if !fine {
                    continue;
                }
                // 1층은 굵은 돌기둥
                b.slab(
                    &wall,
                    (x - 0.24, x + 0.24),
                    (0.0, fh - below),
                    (-deep, -0.06),
                    trim.0,
                    trim.1,
                );
                b.slab(
                    &wall,
                    (x - 0.32, x + 0.32),
                    (0.0, 0.35),
                    (-deep, 0.0),
                    Material::Concrete,
                    STONE,
                );
            }
            b.slab(
                &wall,
                (from, to),
                (0.0, 0.32),
                (-deep, -0.12),
                Material::Concrete,
                STONE.map(|c| c * 0.7),
            );
            // 발코니: 앞뒤 벽의 칸마다
            if style == 3 && side < 2 {
                for f in 1..floors {
                    for i in 0..bays {
                        if (i + self.look as i32) % 3 == 2 {
                            continue;
                        }
                        let x = from + (i as f32 + 0.5) * bw;
                        self.balcony(
                            b,
                            &wall,
                            (x - bw / 2.0 + 0.3, x + bw / 2.0 - 0.3),
                            f as f32 * fh,
                            body,
                            fine,
                        );
                    }
                }
            }
            // 돌림띠
            b.slab(
                &wall,
                (-half - 0.12, half + 0.12),
                (h - 0.1, h + 0.32),
                (0.0, 0.14),
                trim.0,
                trim.1,
            );
            b.slab(
                &wall,
                (-half - 0.05, half + 0.05),
                (h - 0.42, h - 0.3),
                (0.0, 0.07),
                trim.0,
                trim.1,
            );
        }
        self.rooftop(b, trim, style, fine);
        if fine {
            self.lobby(b, fh, office);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn balcony(
        &mut self,
        b: &mut Builder,
        wall: &Wall,
        u: Span,
        y: f32,
        body: (Material, Rgb),
        fine: bool,
    ) {
        let out = 0.85;
        b.slab(
            wall,
            u,
            (y - 0.12, y + 0.06),
            (-0.3, out),
            Material::Concrete,
            PALE,
        );
        // 난간: 칠한 판과 금속 손잡이
        b.slab(
            wall,
            u,
            (y + 0.06, y + 0.72),
            (out - 0.07, out),
            body.0,
            body.1,
        );
        if !fine {
            return;
        }
        b.slab(
            wall,
            u,
            (y + 0.92, y + 0.98),
            (out - 0.07, out),
            Material::Metal,
            STEEL,
        );
        for e in [(u.0, u.0 + 0.06), (u.1 - 0.06, u.1)] {
            b.slab(
                wall,
                e,
                (y + 0.06, y + 0.98),
                (-0.05, out - 0.07),
                body.0,
                body.1,
            );
        }
        if self.rng.chance(0.3) {
            let mid = (u.0 + u.1) / 2.0 + self.rng.range(-0.5, 0.5);
            b.greenery(
                wall.at(mid, y + 0.7, out - 0.25),
                wall.r,
                0.7,
                0.42,
                false,
                &mut self.rng,
            );
        }
    }

    /// 옥상: 난간 턱, 바닥, 기계실, 실외기, 물탱크, 안테나 (가끔 정원)
    fn rooftop(&mut self, b: &mut Builder, trim: (Material, Rgb), style: usize, fine: bool) {
        let (w, d, h) = (self.w, self.d, self.h);
        let floor = h + 0.38;
        b.block(
            Vec3::Y * (floor - 0.05),
            Vec3::new(w + 0.1, 0.1, d + 0.1),
            Material::Concrete,
            [0.66, 0.66, 0.68],
        );
        for (wall, len) in Wall::four(w, d) {
            let half = len / 2.0;
            let inner = Wall {
                o: wall.o - wall.out * 0.3,
                ..wall
            };
            b.slab(
                &inner,
                (-half, half),
                (floor, floor + 0.34),
                (0.0, 0.42),
                trim.0,
                trim.1,
            );
            let back = Wall::new(inner.o, -wall.out);
            let half = half - 0.3;
            b.slab(
                &back,
                (-half, half),
                (floor, floor + 0.34),
                (-0.01, 0.0),
                trim.0,
                trim.1,
            );
        }
        let room = Vec3::new(w * 0.34, 2.7, d * 0.34);
        let at = Vec3::new(w * 0.12, floor, -d * 0.12);
        b.block(
            at + Vec3::Y * 1.35,
            room,
            Material::Concrete,
            trim.1.map(|c| c * 0.92),
        );
        b.block(
            at + Vec3::Y * 2.76,
            Vec3::new(room.x + 0.3, 0.14, room.z + 0.3),
            Material::Concrete,
            PALE,
        );
        if !fine {
            return;
        }
        for (wall, len) in Wall::four(room.x, room.z) {
            let wall = Wall {
                o: wall.o + at,
                ..wall
            };
            // 환기창
            let k = (len / 2.0 - 0.4).min(1.6);
            for i in 0..6 {
                let y = 1.2 + i as f32 * 0.17;
                b.slab(
                    &wall,
                    (-k, k),
                    (y, y + 0.09),
                    (0.0, 0.05),
                    Material::Metal,
                    STEEL,
                );
            }
        }
        for i in 0..4 {
            let p = Vec3::new(
                -w * 0.32 + (i % 2) as f32 * 1.7,
                floor,
                -d * 0.24 + (i / 2) as f32 * 1.9,
            );
            b.block(
                p + Vec3::Y * 0.6,
                Vec3::new(1.3, 1.1, 1.3),
                Material::Metal,
                [0.74, 0.75, 0.76],
            );
            b.tube(p + Vec3::Y * 1.15, 0.48, 0.1, Material::Metal, DARK);
        }
        // 물탱크
        let tank = Vec3::new(w * 0.3, floor, d * 0.26);
        for (x, z) in [(-0.6f32, -0.6f32), (0.6, -0.6), (-0.6, 0.6), (0.6, 0.6)] {
            b.block(
                tank + Vec3::new(x, 0.5, z),
                Vec3::new(0.12, 1.0, 0.12),
                Material::Metal,
                STEEL,
            );
        }
        b.tube(
            tank + Vec3::Y * 1.0,
            0.95,
            1.7,
            Material::Metal,
            [0.55, 0.60, 0.64],
        );
        b.tube(tank + Vec3::Y * 2.7, 0.98, 0.1, Material::Metal, STEEL);
        if h > 30.0 {
            let foot = at + Vec3::new(room.x * 0.3, 2.8, 0.0);
            b.tube(foot, 0.07, 6.0, Material::Metal, STEEL);
            for y in [2.0, 3.4, 4.6] {
                b.block(
                    foot + Vec3::Y * y,
                    Vec3::new(1.2 - y * 0.15, 0.05, 0.05),
                    Material::Metal,
                    STEEL,
                );
            }
            let red =
                Mat4::from_translation(foot + Vec3::Y * 6.1) * Mat4::from_scale(Vec3::splat(0.3));
            b.mesh(
                Material::Plain,
                NightLight::Lamp,
                &MeshData::sphere(8, 6),
                red,
                [0.95, 0.12, 0.08],
            );
        }
        if style == 3 || h < 16.0 {
            for i in 0..3 {
                let p = Vec3::new(-w * 0.25 + i as f32 * w * 0.2, floor, d * 0.34);
                b.block(
                    p + Vec3::Y * 0.25,
                    Vec3::new(w * 0.15, 0.5, 0.9),
                    Material::Wood,
                    [0.72, 0.52, 0.36],
                );
                b.greenery(
                    p + Vec3::Y * 0.45,
                    Vec3::X,
                    w * 0.14,
                    0.75,
                    i == 1,
                    &mut self.rng,
                );
            }
        }
    }

    /// 입구: 차양, 유리문, 화분과 등
    fn lobby(&mut self, b: &mut Builder, fh: f32, office: bool) {
        let wall = Wall::new(Vec3::new(self.door, 0.0, self.d / 2.0), Vec3::Z);
        let wide = if office { 2.6 } else { 3.0 };
        let top = (fh - 0.55).min(2.9);
        // 간판이 차양 위 벽에 붙는다
        b.slab(
            &wall,
            (-wide, wide),
            (0.0, top),
            (-0.38, -0.3),
            Material::Metal,
            DARK,
        );
        let leaves = 4;
        for i in 0..leaves {
            let k = (wide * 2.0 - 0.6) / leaves as f32;
            let u = -wide + 0.3 + i as f32 * k;
            let span = (u + 0.03, u + k - 0.03);
            b.glass(
                &wall,
                span,
                (0.08, 2.3),
                -0.28,
                WORK,
                0.2 + i as f32 * 0.17,
                (1.0, 1.0),
            );
            b.frame(
                &wall,
                span,
                (0.05, 2.33),
                (-0.3, -0.22),
                0.06,
                (0, 0),
                STEEL,
            );
            b.glass(&wall, span, (2.4, top - 0.06), -0.28, WORK, 0.6, (1.0, 1.0));
            let handle = if i % 2 == 0 { u + k - 0.16 } else { u + 0.12 };
            b.slab(
                &wall,
                (handle, handle + 0.04),
                (0.85, 1.45),
                (-0.22, -0.15),
                Material::Metal,
                [0.80, 0.80, 0.80],
            );
        }
        for s in [-1.0f32, 1.0] {
            let e = (wide + 0.2) * s;
            b.slab(
                &wall,
                (e - 0.28, e + 0.28),
                (0.0, fh - 0.3),
                (-0.38, 0.08),
                Material::Concrete,
                PALE,
            );
            // 화분
            let at = wall.at((wide + 1.15) * s, 0.0, 0.75);
            b.block(
                at + Vec3::Y * 0.3,
                Vec3::new(1.0, 0.6, 0.7),
                Material::Concrete,
                STONE,
            );
            b.greenery(
                at + Vec3::Y * 0.55,
                Vec3::X,
                0.8,
                0.62,
                s > 0.0,
                &mut self.rng,
            );
            let lamp = wall.at(e, 2.1, 0.17);
            b.block(lamp, Vec3::new(0.12, 0.62, 0.1), Material::Metal, DARK);
            b.light(lamp + Vec3::Z * 0.06, Vec3::new(0.09, 0.5, 0.06));
        }
        // 차양: 얇은 판과 매단 줄
        let (y, out) = (top + 0.05, 2.3);
        b.slab(
            &wall,
            (-wide - 0.7, wide + 0.7),
            (y, y + 0.16),
            (-0.1, out),
            Material::Metal,
            [0.22, 0.23, 0.26],
        );
        b.slab(
            &wall,
            (-wide - 0.5, wide + 0.5),
            (y - 0.02, y),
            (0.1, out - 0.2),
            Material::Plain,
            WHITE,
        );
        for i in 0..5 {
            let x = -wide + 0.4 + i as f32 * (wide * 2.0 - 0.8) / 4.0;
            b.light(
                wall.at(x, y - 0.03, out * 0.55),
                Vec3::new(0.24, 0.05, 0.24),
            );
        }
        b.slab(
            &wall,
            (-wide - 0.3, wide + 0.3),
            (0.0, 0.05),
            (-0.1, 2.0),
            Material::Concrete,
            STONE,
        );
        b.slab(
            &wall,
            (-1.4, 1.4),
            (0.05, 0.065),
            (0.2, 1.5),
            Material::Plain,
            [0.20, 0.07, 0.07],
        );
    }
}

/// 구간에서 문 자리를 뺀 나머지
fn split(all: Span, cut: Option<Span>) -> Vec<Span> {
    match cut {
        Some(c) => vec![(all.0, c.0), (c.1, all.1)],
        None => vec![all],
    }
}

/// 문이 +z를 보게 지은 건물을 지도에 놓는 방향
pub fn yaw(b: &Building) -> f32 {
    if b.door_side > 0.0 { 0.0 } else { PI }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 모든 건물이 부딪히는 모양 언저리에 있고, 정점 수가 지나치지 않다
    #[test]
    fn buildings_match_their_colliders() {
        let map = WorldMap::build();
        for b in &map.buildings {
            let (w, d) = (b.footprint.width(), b.footprint.depth());
            for look in 0..LOOKS {
                for fine in [true, false] {
                    let built = raise(b, look, fine);
                    let (lo, hi, n) = built.extent();
                    assert!(lo.y > -0.01, "{b:?}");
                    assert!(
                        hi.x < w / 2.0 + 1.1 && lo.x > -w / 2.0 - 1.1,
                        "{b:?} {hi:?}"
                    );
                    assert!(
                        hi.z < d / 2.0 + 2.4 && lo.z > -d / 2.0 - 1.1,
                        "{b:?} {hi:?}"
                    );
                    let most = match (b.kind, fine) {
                        (BuildingKind::Tower | BuildingKind::Office, _) => 60_000,
                        (_, true) => 30_000,
                        _ => 400,
                    };
                    assert!(n < most, "{:?} {n}", b.kind);
                }
            }
        }
    }

    /// 면의 법선이 삼각형이 도는 쪽과 같다 (뒤집혀 보이지 않는 면이 없다)
    #[test]
    fn faces_look_outward() {
        let map = WorldMap::build();
        let homes = map
            .buildings
            .iter()
            .filter(|b| matches!(b.kind, BuildingKind::House | BuildingKind::Shop));
        for b in homes.take(12) {
            let (hw, hd) = (b.footprint.width() / 2.0, b.footprint.depth() / 2.0);
            for ((m, _), buf) in raise(b, 0, false).layers {
                for t in buf.i.chunks(3) {
                    let [p, q, r] = [0, 1, 2].map(|k| buf.p[t[k] as usize]);
                    let n = (q - p).cross(r - p);
                    assert!(n.dot(buf.n[t[0] as usize]) > 0.0, "{m:?}");
                    // 벽 면은 건물 밖을 본다
                    let c = (p + q + r) * (1.0 / 3.0);
                    if n.y.abs() < 1e-4
                        && (c.x.abs() > hw - 0.01 || c.z.abs() > hd - 0.01)
                        && b.kind == BuildingKind::House
                    {
                        let away = Vec3::new(c.x / hw, 0.0, c.z / hd);
                        assert!(n.dot(away) > 0.0, "{m:?} {c:?} {n:?}");
                    }
                }
            }
        }
    }
}
