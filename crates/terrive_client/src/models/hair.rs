//! 머리카락: 스타일마다 부피와 결을 따로 정해 한 덩어리로 빚는다.
//!
//! 머리 하나는 두피를 덮는 바탕(자리마다 부푼 정도가 다르다)과, 그 위로 흐르는 뭉치들이다.
//! 뭉치는 가마나 가르마에서 나와 끝으로 뾰족하게 모이고, 서로 스미면서 골이 진다.
//! 바탕을 돌려 쓰지 않는다: 윤곽·가르마·길이·끝의 방향이 스타일마다 다르다.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, SkinWeights, Surface};

use super::clay::{Block, Sheet, egg, join, mix, sculpt, slab, stick, v3};
use super::tailor::{BAKED_HAIR, Groups, along, head_box, style};
use super::{Feature, Look, Tint};
use crate::components::NightLight;
use crate::face::{Marks, smooth};
use crate::skeleton::Bone;
use terrive_render::Material;

/// 빚는 머리 모양 모두 (단발은 모델의 것을 쓴다)
pub(super) const NAMES: [&str; 15] = [
    "long", "pony", "short", "mid", "bun", "twin", "braid", "odango", "cap", "crop", "dandy",
    "parted", "swept", "spiky", "wolf",
];

pub(super) fn hair_look(feature: Feature) -> Look {
    Look {
        color: [0.5; 3],
        outline: true,
        night: NightLight::None,
        tint: Some(Tint::Hair),
        surface: Surface::Fine,
        bone: Some(Bone::Head),
        bend: None,
        feature,
        material: Material::Hair,
    }
}

/// 머리통: 두피 위의 자리를 방위(앞 0, 왼쪽 +)와 높이각으로 읽는다
struct Head {
    c: Vec3,
    r: Vec3,
    /// 방위와 높이각의 칸마다 타원에서 부푼 배율
    bulge: Vec<f32>,
    eye: f32,
}

const AROUND: usize = 48;
const TALL: usize = 24;

impl Head {
    fn of(skull: &MeshData, eye: f32, top: f32) -> Self {
        let c = v3(0.0, eye + 0.03, -0.017);
        let r = v3(0.131, top - c.y + 0.002, 0.137);
        let mut bulge = vec![1.0f32; AROUND * TALL];
        for p in skull.positions() {
            let d = *p - c;
            let e = v3(d.x / r.x, d.y / r.y, d.z / r.z);
            let len = e.length();
            // 얼굴 쪽 아래는 머리카락이 닿지 않는다
            if len < 0.8 || (e.z > 0.3 && e.y < 0.2) {
                continue;
            }
            let (x, y) = Self::cell(e.x.atan2(e.z), (e.y / len).clamp(-1.0, 1.0).asin());
            let (i, j) = (x.round() as usize % AROUND, y.round() as isize);
            for di in [AROUND - 1, 0, 1] {
                for dj in -1..=1 {
                    let row = (j + dj).clamp(0, TALL as isize - 1) as usize;
                    let at = &mut bulge[row * AROUND + (i + di) % AROUND];
                    *at = at.max(len.min(1.12));
                }
            }
        }
        Self { c, r, bulge, eye }
    }

    fn cell(az: f32, el: f32) -> (f32, f32) {
        (
            (az / TAU).rem_euclid(1.0) * AROUND as f32,
            (el / PI + 0.5).clamp(0.0, 1.0) * (TALL - 1) as f32,
        )
    }

    fn swell(&self, az: f32, el: f32) -> f32 {
        let (x, y) = Self::cell(az, el);
        let (i, j) = (x.floor() as usize, (y.floor() as usize).min(TALL - 2));
        let (u, v) = (x.fract(), y - j as f32);
        let get = |i: usize, j: usize| self.bulge[j * AROUND + i % AROUND];
        let row = |j: usize| mix(get(i, j), get(i + 1, j), u);
        mix(row(j), row(j + 1), v)
    }

    /// 두피에서 `lift`만큼 뜬 자리
    fn on(&self, az: f32, el: f32, lift: f32) -> Vec3 {
        // 정수리를 넘어간 각도는 반대쪽으로
        let (az, el) = if el > FRAC_PI_2 {
            (az + PI, PI - el)
        } else {
            (az, el)
        };
        let d = v3(el.cos() * az.sin(), el.sin(), el.cos() * az.cos());
        let k = self.swell(az, el);
        self.c + v3(d.x * self.r.x, d.y * self.r.y, d.z * self.r.z) * k + d * lift
    }

    /// 눈에서 잰 높이 → 높이각
    fn el(&self, y: f32) -> f32 {
        ((self.eye + y - self.c.y) / self.r.y)
            .clamp(-0.97, 0.97)
            .asin()
    }

    /// 두피까지의 거리와 그 방위·높이각
    fn far(&self, p: Vec3) -> (f32, f32, f32) {
        let d = p - self.c;
        let e = v3(d.x / self.r.x, d.y / self.r.y, d.z / self.r.z);
        let len = e.length().max(1e-4);
        let (az, el) = (e.x.atan2(e.z), (e.y / len).clamp(-1.0, 1.0).asin());
        let k = self.swell(az, el);
        ((len / k - 1.0) * d.length() / len * k, az, el)
    }
}

/// 0..1 사이의 고르게 흩어진 값
fn dice(n: usize) -> f32 {
    (n as f32 * 0.618_034 + 0.37).fract()
}

/// -1..1
fn toss(n: usize) -> f32 {
    dice(n) * 2.0 - 1.0
}

const fn deg(a: f32) -> f32 {
    a * PI / 180.0
}

/// 뭉치가 지나간 자리: 겉면의 점이 어느 뭉치의 어디쯤인지 찾아 결을 그린다
struct Strip {
    a: Vec3,
    b: Vec3,
    mid: Vec3,
    half: f32,
    side: Vec3,
    w: f32,
    id: usize,
}

/// 뭉치 하나의 굵기: 반 너비, 반 두께, 뿌리에서의 몫
#[derive(Clone, Copy)]
struct Bulk {
    w: f32,
    h: f32,
    root: f32,
}

const fn bulk(w: f32, h: f32) -> Bulk {
    Bulk { w, h, root: 0.55 }
}

struct Mane<'a> {
    head: &'a Head,
    clay: Block,
    /// 브리지로 물들일 뭉치까지의 거리
    dyed: Block,
    smooth: f32,
    strips: Vec<Strip>,
    count: usize,
}

impl<'a> Mane<'a> {
    /// `low`: 머리카락이 닿는 가장 낮은 자리 (눈에서)
    fn new(head: &'a Head, low: f32) -> Self {
        let step = if low < -0.2 { 0.0056 } else { 0.0050 };
        let lo = v3(-0.245, head.eye + low - 0.03, -0.30);
        let hi = v3(0.245, head.c.y + head.r.y + 0.12, 0.19);
        Self {
            head,
            clay: Block::new(lo, hi, step),
            dyed: Block::new(lo, hi, step),
            smooth: 0.0018,
            strips: Vec::new(),
            count: 0,
        }
    }

    /// 두피를 덮는 바탕. `line`: 방위마다 머리가 나는 선 (눈에서), `full`: 자리마다 부푼 정도
    fn base(&mut self, line: impl Fn(f32) -> f32, full: impl Fn(f32, f32) -> f32) {
        let head = self.head;
        let r = v3(0.20, 0.21, 0.21);
        self.clay.stamp(head.c - r, head.c + r, |p, d| {
            let (far, az, el) = head.far(p);
            if far > 0.075 {
                return d.min(far - 0.05);
            }
            // 머리가 나는 선에서 끊고, 선에 가까울수록 살에 붙인다
            let y = p.y - head.eye - line(az);
            let on = smooth(-0.004, 0.030, y);
            join(
                d,
                (far - mix(0.0005, full(az, el), on)).max(-y * 0.8),
                0.004,
            )
        });
    }

    /// 길을 따라 흐르는 뭉치
    fn tress(&mut self, path: &[Vec3], b: Bulk, dye: bool) {
        self.lock(path, 16, dye, |t| {
            // 끝 가까이까지 도톰하다가 뾰족하게 모인다
            let tip = ((t - 0.42) / 0.58).max(0.0).powf(1.7);
            let k = mix(b.root, 1.0, smooth(0.0, 0.38, t)) * (1.0 - tip);
            (b.w * k, b.h * (0.30 + 0.70 * k))
        });
    }

    fn lock(&mut self, path: &[Vec3], steps: usize, dye: bool, size: impl Fn(f32) -> (f32, f32)) {
        let last = (path.len() - 1) as f32;
        // 굽은 곳에서 마디가 보이지 않게 잘게 나눈다
        let long: f32 = path.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        let steps = steps.max((long / 0.011) as usize);
        let spots: Vec<(Vec3, f32, f32)> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let (w, h) = size(t);
                (along(path, t * last), w.max(0.0014), h.max(0.0012))
            })
            .collect();
        let c = self.head.c;
        let k = self.smooth;
        let mut before: Option<Vec3> = None;
        self.count += 1;
        for s in spots.windows(2) {
            let ((a, wa, ha), (b, wb, hb)) = (s[0], s[1]);
            let line = b - a;
            let long = line.length();
            if long < 1e-5 {
                continue;
            }
            let dir = line * (1.0 / long);
            let mid = (a + b) * 0.5;
            // 넓은 면이 머리통 바깥을 본다. 목 아래로는 목을 둘러싼 기둥의 바깥
            let from = v3(0.0, mid.y.min(c.y), c.z);
            let side = (mid - from).normalize().cross(dir);
            // 바깥으로 곧게 뻗는 곳에서는 앞 마디의 방향을 이어 간다
            let side = match before {
                Some(b) if side.length() < 0.5 => b - dir * b.dot(dir),
                _ if side.length() < 1e-3 => dir.cross(v3(0.31, 0.2, 0.93)),
                _ => side,
            }
            .normalize();
            before = Some(side);
            let out = dir.cross(side);
            self.strips.push(Strip {
                a,
                b,
                mid,
                half: long * 0.5,
                side,
                w: wa.max(wb),
                id: self.count,
            });
            let far = wa.max(wb).max(ha).max(hb) + 0.012;
            let pad = v3(far, far, far);
            let lo = v3(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)) - pad;
            let hi = v3(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)) + pad;
            let dist = move |p: Vec3| {
                let d = p - a;
                let t = (d.dot(dir) / long).clamp(0.0, 1.0);
                let o = d - line * t;
                let (w, h) = (mix(wa, wb, t), mix(ha, hb, t));
                let beyond = o.dot(dir);
                let flat = slab(o.dot(side), o.dot(out), w, h, 1.75);
                if beyond.abs() < 1e-6 {
                    flat
                } else {
                    (flat.max(0.0).powi(2) + beyond * beyond).sqrt()
                }
            };
            self.clay.stamp(lo, hi, |p, d| join(d, dist(p), k));
            if dye {
                self.dyed.stamp(lo, hi, |p, d| d.min(dist(p)));
            }
        }
    }

    /// 둥근 덩어리
    fn ball(&mut self, at: Vec3, r: Vec3) {
        let pad = v3(0.012, 0.012, 0.012);
        let k = self.smooth;
        self.clay
            .stamp(at - r - pad, at + r + pad, |p, d| join(d, egg(p, at, r), k));
    }

    /// 두피를 따라 (방위, 높이각)에서 (방위, 눈에서 잰 높이)로 흘러내리는 길.
    /// lift: 뿌리·가운데·끝이 두피에서 뜬 높이, `hang`: 옆머리의 가장 넓은 곳에서 곧게 떨어진다
    fn fall(&self, from: (f32, f32), to: (f32, f32), lift: [f32; 3], hang: bool) -> Vec<Vec3> {
        let head = self.head;
        let turn = if hang { -0.12 } else { -0.72 };
        let tip = head.eye + to.1;
        let edge = head.c.y + head.r.y * f32::sin(turn);
        let (low, drop) = if tip < edge {
            (turn, edge - tip)
        } else {
            (head.el(to.1), 0.0)
        };
        let round = (from.1 - low).abs() * 0.142;
        let total = round + drop;
        (0..=7)
            .map(|i| {
                let t = i as f32 / 7.0;
                let az = mix(from.0, to.0, t.powf(1.2));
                let up = lift[0] * (1.0 - t) * (1.0 - 2.0 * t)
                    + lift[1] * 4.0 * t * (1.0 - t)
                    + lift[2] * t * (2.0 * t - 1.0);
                let gone = t * total;
                if gone <= round || drop == 0.0 {
                    let el = mix(from.1, low, (gone / round.max(1e-5)).min(1.0));
                    head.on(az, el, up)
                } else {
                    // 어깨 쪽으로 조금 모이며 떨어진다
                    let p = head.on(az, low, up);
                    let k = 1.0 - 0.24 * smooth(0.02, 0.30, gone - round);
                    v3(p.x * k, p.y - (gone - round), mix(head.c.z, p.z, k))
                }
            })
            .collect()
    }

    fn done(self) -> Grown {
        let all = self.clay.sheet().relaxed();
        let dyed = &self.dyed;
        Grown {
            plain: all.cut(|p, _, _| dyed.read(p) - 0.0012),
            dyed: all.cut(|p, _, _| 0.0012 - dyed.read(p)),
            strips: self.strips,
        }
    }
}

/// 다 빚은 머리 하나
struct Grown {
    plain: Sheet,
    dyed: Sheet,
    strips: Vec<Strip>,
}

impl Grown {
    /// 결을 적은 메시: 뭉치마다 색이 조금씩 다르고, uv.y에 뭉치를 가로지르는 자리(0..1)를 담는다
    fn mesh(&self, sheet: &Sheet, weigh: impl Fn(Vec3) -> SkinWeights) -> MeshData {
        let (mut colors, mut uvs) = (Vec::new(), Vec::new());
        let mesh = sheet.mesh(BAKED_HAIR, weigh);
        for p in mesh.positions() {
            let mut near: Option<(f32, Vec3, &Strip)> = None;
            for s in &self.strips {
                // 아무리 가까워도 이제까지의 것보다 먼 마디는 건너뛴다
                let far = near.map_or(f32::MAX, |n| n.0 * s.w + s.half);
                let d = *p - s.mid;
                if d.dot(d) > far * far {
                    continue;
                }
                let line = s.b - s.a;
                let t = ((*p - s.a).dot(line) / line.dot(line)).clamp(0.0, 1.0);
                let o = *p - (s.a + line * t);
                let k = o.length() / s.w;
                if near.is_none_or(|n| k < n.0) {
                    near = Some((k, o, s));
                }
            }
            let (across, tone) = near.map_or((0.5, 1.0), |(_, o, s)| {
                let u = (o.dot(s.side) / s.w).clamp(-1.0, 1.0);
                (u * 0.5 + 0.5, 1.0 + 0.17 * toss(s.id * 5))
            });
            colors.push(BAKED_HAIR.map(|c| c * tone));
            uvs.push([FLOW, 0.05 + 0.9 * across]);
        }
        mesh.with_colors(colors)
            .and_then(|m| m.with_uvs(uvs))
            .expect("정점 수")
    }
}

/// uv.x에 이 값이 있으면 uv.y가 머리 결이다 (tipped가 uv.x를 끝 자리로 바꾸고 uv.y는 남긴다)
pub(super) const FLOW: f32 = -9.0;

/// 묶은 자리의 끈
fn ties(name: &str, head: &Head) -> MeshData {
    let mut out = MeshData::default();
    // `axis`를 감는 고리
    let mut ring = |at: Vec3, axis: Vec3, r: f32, thick: f32| {
        let y = axis.normalize();
        let x = y.cross(v3(0.31, 0.2, 0.93)).normalize();
        let z = x.cross(y);
        let mut one = super::tailor::torus(r, thick, 0.0, TAU);
        one.map_positions(|p| at + x * p.x + y * p.y + z * p.z);
        out.append(&one, Mat4::IDENTITY);
    };
    let up = |az: f32, el: f32, lift: f32| {
        let p = head.on(az, el, lift);
        (p, (p - head.c).normalize())
    };
    match name {
        "pony" => {
            let (k, _) = up(PI, deg(46.0), 0.012);
            let d = v3(0.0, 0.60, -0.80);
            ring(k + d * 0.020, d, 0.0255, 0.0085);
        }
        "bun" => {
            let (k, d) = up(PI, deg(58.0), 0.013);
            ring(k, d, 0.0440, 0.0075);
        }
        "twin" => {
            for s in [-1.0f32, 1.0] {
                let (k, _) = up(deg(104.0) * s, deg(20.0), 0.014);
                let d = v3(0.92 * s, 0.38, -0.08);
                ring(k + d * 0.014, d, 0.0215, 0.0080);
            }
        }
        "odango" => {
            for s in [-1.0f32, 1.0] {
                let (k, d) = up(deg(104.0) * s, deg(56.0), 0.018);
                ring(k, d, 0.0350, 0.0070);
            }
        }
        "braid" => {
            for s in [-1.0f32, 1.0] {
                let end = v3(0.090 * s, head.eye - 0.312, 0.110);
                ring(end, v3(0.0, 1.0, -0.12), 0.0135, 0.0068);
            }
        }
        _ => {}
    }
    out
}

/// 보통의 머리 나는 선: 이마는 높고 귀 앞에서 내려오고 목덜미에서 끝난다 (눈에서 잰 높이)
fn natural(az: f32, brow: f32, ear: f32, nape: f32) -> f32 {
    let a = az.abs();
    // 이마 선은 가운데가 살짝 높다 (일자면 가발의 끝처럼 보인다)
    let brow = brow + 0.010 - 0.016 * smooth(0.0, deg(40.0), a);
    let side = mix(brow, ear, smooth(deg(36.0), deg(66.0), a));
    mix(side, nape, smooth(deg(96.0), deg(176.0), a))
}

/// 앞머리 뭉치 하나: 뿌리 (방위, 높이각), 끝 (방위, 눈에서 잰 높이 cm), 반 너비 mm, 물들임
type Bang = (f32, f32, f32, f32, f32, bool);

fn bangs(m: &mut Mane, list: &[Bang], lift: [f32; 3], thick: f32) {
    for (n, &(a0, e0, a1, y, w, dye)) in list.iter().enumerate() {
        let up = 0.0022 * (n % 2) as f32;
        let path = m.fall(
            (deg(a0), deg(e0)),
            (deg(a1), y * 0.01),
            lift.map(|l| l + up),
            false,
        );
        m.tress(&path, bulk(w * 0.001, thick), dye);
    }
}

/// 층을 낸 짧은 머리의 틀: 구레나룻은 뾰족하게 내려오고, 귀를 돌아, 목덜미로 좁아지며 붙는다
struct Layers {
    /// 끝 높이 (눈에서): 구레나룻, 귀 위, 귀 뒤, 목덜미
    hem: [f32; 4],
    /// 부푼 정도: 정수리, 옆
    crown: f32,
    side: f32,
    /// 아래층부터 (뭉치 수, 끝을 올리는 높이, 뜨는 높이)
    rows: &'static [(usize, f32, f32)],
    /// 끝이 바깥으로 뻗치는 만큼
    kick: f32,
    wide: f32,
    /// 가마에서 도는 방향과 세기
    turn: f32,
    /// 물들이는 뭉치 (층, 번호)
    dye: (usize, usize),
}

impl Layers {
    fn hem(&self, az: f32) -> f32 {
        let a = (PI - (az.rem_euclid(TAU) - PI).abs()).abs();
        let [burn, ear, behind, nape] = self.hem;
        let y = mix(burn, ear, smooth(deg(72.0), deg(84.0), a));
        let y = mix(y, behind, smooth(deg(98.0), deg(122.0), a));
        mix(y, nape, smooth(deg(122.0), deg(168.0), a))
    }
}

fn layered(m: &mut Mane, l: &Layers) {
    // 옆은 살에 붙고, 정수리로 갈수록 둥글게 솟는다 (모서리가 지면 투구처럼 보인다)
    let full =
        |el: f32| mix(l.side, l.crown, smooth(0.10, 1.45, el)) * smooth(-0.9, -0.1, el).max(0.25);
    m.base(
        |az| natural(az, 0.085, l.hem[1].max(-0.004) + 0.004, -0.066),
        |_, el| full(el) - 0.002,
    );
    for (row, &(n, raise, up)) in l.rows.iter().enumerate() {
        for i in 0..n {
            let az = deg(60.0) + (i as f32 + 0.5) / n as f32 * deg(240.0);
            let (j, q) = (toss(i * 3 + row * 11), toss(i * 5 + row * 7 + 2));
            let back = smooth(deg(95.0), deg(150.0), PI - (az - PI).abs());
            let end = az + 0.07 * j;
            let tip = l.hem(end) + raise * (1.0 + 0.2 * back) + 0.009 * q;
            // 위층 끝은 저마다 조금씩 들려 층이 보인다. 맨 아래층은 살로 스민다
            let lift = if row == 0 {
                -0.003 + l.kick * 0.5 * (0.5 + 0.5 * j)
            } else {
                full(m.head.el(tip)) + up + 0.009 + l.kick * (0.75 + 0.5 * j)
            };
            let path = m.fall(
                (
                    az + l.turn * (1.0 - 0.6 * back),
                    deg(80.0 - 3.0 * row as f32),
                ),
                (end, tip),
                [full(1.4), full(0.7) + up, lift],
                false,
            );
            let thin = if row == 0 { 0.0062 } else { 0.0098 };
            m.tress(
                &path,
                bulk(l.wide * (1.0 + 0.14 * q), thin),
                (row, i) == l.dye,
            );
        }
    }
    // 귀 앞의 구레나룻: 관자놀이에서 뺨으로 좁아진다
    for s in [-1.0f32, 1.0] {
        for (a, y, w) in [(66.0, 0.0, 0.0165), (76.0, 0.016, 0.0150)] {
            let path = m.fall(
                (deg(a * 0.86 * s), deg(48.0)),
                (deg(a * s), l.hem[0] + y),
                [full(0.8), 0.006, 0.0],
                false,
            );
            m.tress(&path, bulk(w, 0.0058), false);
        }
        // 앞머리와 옆머리 사이의 관자놀이를 메운다
        for (a, y, w) in [
            (40.0, 0.078, 0.026),
            (50.0, 0.046, 0.026),
            (60.0, 0.022, 0.024),
        ] {
            let path = m.fall(
                (deg(a * 0.80 * s), deg(70.0)),
                (deg(a * s), l.hem[0].max(-0.035) + y),
                [full(1.2), full(0.6) + 0.004, 0.003],
                false,
            );
            m.tress(&path, bulk(w, 0.0075), false);
        }
    }
}

/// 묶은 머리의 바탕: 이마와 옆에서 매듭으로 빗어 모은다
fn combed(m: &mut Mane, knot: (f32, f32), full: f32) {
    m.base(
        |az| natural(az, 0.092, 0.018, -0.078),
        |_, el| full * (0.55 + 0.45 * smooth(0.0, 1.0, el)),
    );
    let end = m.head.on(knot.0, knot.1, 0.004);
    for i in 0..26 {
        let az = (i as f32 + 0.5) / 26.0 * TAU - PI;
        let low = natural(az, 0.094, 0.016, -0.082);
        let start = m.head.on(az, m.head.el(low), 0.001);
        // 두피를 따라 휘어 매듭으로 간다
        let path: Vec<Vec3> = (0..=6)
            .map(|k| {
                let t = k as f32 / 6.0;
                let p = start + (end - start) * t;
                let d = (p - m.head.c).normalize();
                let e = v3(d.x / m.head.r.x, d.y / m.head.r.y, d.z / m.head.r.z);
                let skin = m.head.c + d * (1.0 / e.length());
                skin + d * (full * (0.55 + 0.6 * (PI * t).sin()))
            })
            .collect();
        m.lock(&path, 12, false, |t| {
            let k = 1.0 - 0.55 * t;
            (
                0.0175 * k,
                0.0052 * (0.5 + 0.5 * (PI * t.clamp(0.1, 0.9)).sin()),
            )
        });
    }
    // 앞머리 뒤로 이마 옆이 비치지 않게
    for s in [-1.0f32, 1.0] {
        let path = m.fall(
            (deg(30.0 * s), deg(72.0)),
            (deg(43.0 * s), 0.060),
            [full, full + 0.003, 0.002],
            false,
        );
        m.tress(&path, bulk(0.026, 0.0065), false);
    }
}

/// 매듭에서 떨어지는 꼬리: 뭉치 여럿이 부풀었다가 한데 모인다
fn tail(m: &mut Mane, path: &[Vec3], count: usize, fat: f32, wave: f32) {
    let last = (path.len() - 1) as f32;
    for i in 0..count {
        let a = i as f32 * 2.399_963;
        let r = if i == 0 {
            0.0
        } else {
            fat * (0.45 + 0.35 * dice(i))
        };
        let long = 1.0 - 0.22 * dice(i + 5);
        let own: Vec<Vec3> = (0..=8)
            .map(|k| {
                let t = k as f32 / 8.0;
                let p = along(path, t * long * last);
                let open = r * (PI * (0.10 + 0.80 * t)).sin();
                let swing = wave * (t * 9.0 + a).sin() * t;
                p + v3(a.cos() * open + swing, 0.0, a.sin() * open * 0.8)
            })
            .collect();
        m.lock(&own, 18, false, |t| {
            let k = smooth(-0.15, 0.25, t) * (1.0 - t.powf(2.6)).max(0.0);
            (fat * 0.62 * k, fat * 0.42 * k)
        });
    }
}

// ───────── 스타일 ─────────

/// 빚을 때 가장 낮은 자리 (눈에서)
fn lowest(name: &str) -> f32 {
    match name {
        "long" => -0.42,
        "braid" => -0.34,
        "twin" => -0.33,
        "pony" => -0.26,
        "wolf" => -0.19,
        _ => -0.15,
    }
}

fn shape(name: &str, m: &mut Mane) {
    match name {
        // 왼쪽 가르마에서 이마를 비스듬히 덮고, 옆과 뒤는 층을 내어 붙는다
        "dandy" => {
            layered(
                m,
                &Layers {
                    hem: [-0.034, 0.012, -0.022, -0.086],
                    crown: 0.022,
                    side: 0.003,
                    rows: &[(15, 0.0, 0.001), (12, 0.048, 0.005), (9, 0.098, 0.009)],
                    kick: 0.004,
                    wide: 0.0285,
                    turn: 0.3,
                    dye: (1, 2),
                },
            );
            bangs(
                m,
                &[
                    (34.0, 72.0, -58.0, -1.4, 23.0, false),
                    (32.0, 70.0, -40.0, 0.9, 28.0, false),
                    (30.0, 68.0, -20.0, 0.1, 29.0, true),
                    (32.0, 64.0, -2.0, 1.9, 25.0, false),
                    (34.0, 62.0, 14.0, 1.0, 21.0, false),
                    (38.0, 66.0, 42.0, 1.6, 22.0, false),
                    (42.0, 68.0, 60.0, -0.8, 22.0, false),
                ],
                [0.018, 0.022, 0.005],
                0.0085,
            );
        }
        // 가운데서 솟아 양옆으로 갈라지고, 광대까지 둥글게 떨어진다
        "parted" => {
            layered(
                m,
                &Layers {
                    hem: [-0.044, 0.002, -0.030, -0.090],
                    crown: 0.022,
                    side: 0.004,
                    rows: &[(15, 0.0, 0.001), (12, 0.046, 0.006), (9, 0.096, 0.009)],
                    kick: 0.004,
                    wide: 0.0285,
                    turn: 0.3,
                    dye: (1, 2),
                },
            );
            for s in [-1.0f32, 1.0] {
                let list: Vec<Bang> = [
                    (5.0, 58.0, 35.0, 1.9, 21.0, true),
                    (5.0, 66.0, 49.0, -0.4, 27.0, false),
                    (6.0, 74.0, 62.0, -2.6, 27.0, false),
                    (10.0, 80.0, 78.0, -4.4, 26.0, false),
                    (16.0, 82.0, 94.0, -3.2, 26.0, false),
                ]
                .iter()
                .map(|&(a, e, b, y, w, d)| (6.0 + a * s, e, b * s, y, w, d && s > 0.0))
                .collect();
                bangs(m, &list, [0.018, 0.037, 0.011], 0.0085);
            }
        }
        // 이마에서 솟아 뒤로 넘어간다. 한 가닥만 흘러내린다
        "swept" => {
            m.base(
                |az| natural(az, 0.090, 0.012, -0.084),
                |az, el| 0.004 + 0.016 * smooth(0.3, 1.2, el) * (0.7 + 0.3 * az.cos()),
            );
            for (row, n) in [(0usize, 15usize), (1, 12), (2, 9)] {
                for i in 0..n {
                    let t = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                    let az = t * deg(98.0);
                    let j = toss(i + row * 11);
                    let low = m.head.el(natural(az, 0.086, 0.012, 0.0)) + 0.30 * row as f32;
                    let over = 1.0 - t.abs().powf(1.7);
                    let path: Vec<Vec3> = (0..=7)
                        .map(|k| {
                            let u = k as f32 / 7.0;
                            let el = low + (0.10 + 1.55 * over) * u;
                            let a = az + az.signum() * (0.25 + 1.35 * t.abs()) * u;
                            let rise =
                                -0.006 + (0.012 + 0.020 * over) * (PI * (0.02 + 0.80 * u)).sin();
                            m.head.on(a, el, rise + 0.003 * row as f32)
                        })
                        .collect();
                    let b = Bulk {
                        w: 0.0205 + 0.003 * j,
                        h: 0.0082,
                        root: 0.30,
                    };
                    m.tress(&path, b, row == 1 && i == 5);
                }
            }
            for (row, (n, y, up)) in [(12, -0.086f32, 0.0f32), (9, -0.030, 0.012)]
                .into_iter()
                .enumerate()
            {
                for i in 0..n {
                    let az = deg(98.0) + (i as f32 + 0.5) / n as f32 * deg(164.0);
                    let j = toss(i + 40 + row * 9);
                    let away = smooth(deg(20.0), deg(80.0), (az - PI).abs());
                    let path = m.fall(
                        (az, deg(74.0)),
                        (az + 0.08 * j, y + 0.052 * away + 0.008 * j),
                        [0.022, 0.014 + up, up - 0.003 + 0.012 * row as f32],
                        false,
                    );
                    m.tress(&path, bulk(0.0275, 0.0088), false);
                }
            }
            bangs(
                m,
                &[
                    (16.0, 56.0, 27.0, 0.2, 9.5, false),
                    (18.0, 54.0, 20.0, 2.6, 7.0, false),
                ],
                [0.018, 0.026, 0.008],
                0.0055,
            );
        }
        // 가마에서 사방으로 뻗친다. 끝이 두피를 떠나 바깥을 찌른다
        "spiky" => {
            layered(
                m,
                &Layers {
                    hem: [-0.032, 0.010, -0.020, -0.086],
                    crown: 0.024,
                    side: 0.005,
                    rows: &[
                        (14, 0.0, 0.002),
                        (11, 0.046, 0.007),
                        (10, 0.088, 0.010),
                        (8, 0.128, 0.013),
                    ],
                    kick: 0.030,
                    wide: 0.0295,
                    turn: 0.12,
                    dye: (2, 1),
                },
            );
            for i in 0..7 {
                let a = i as f32 * 2.399_963;
                let el = deg(80.0 - 5.0 * i as f32);
                let b = m.head.on(a, el, 0.010);
                let d = (b - m.head.c).normalize();
                let e = b + (d + v3(0.0, 0.3, -0.5)).normalize() * (0.052 + 0.012 * toss(i));
                m.lock(
                    &[b - d * 0.012, (b + e) * 0.5 + d * 0.005, e],
                    12,
                    false,
                    |t| {
                        let k = 1.0 - t.powf(1.4);
                        (0.026 * k, 0.018 * k)
                    },
                );
            }
            bangs(
                m,
                &[
                    (-34.0, 66.0, -60.0, -1.2, 20.0, false),
                    (-24.0, 64.0, -42.0, 1.8, 24.0, false),
                    (-12.0, 62.0, -23.0, -0.4, 23.0, false),
                    (0.0, 60.0, -4.0, 2.2, 19.0, false),
                    (10.0, 62.0, 15.0, 0.2, 24.0, true),
                    (24.0, 64.0, 36.0, 1.9, 22.0, false),
                    (36.0, 66.0, 57.0, -1.0, 21.0, false),
                ],
                [0.020, 0.026, 0.012],
                0.009,
            );
        }
        // 정수리는 짧은 층, 옆은 얼굴을 감싸고 뒷덜미는 길게 뻗친다
        "wolf" => {
            layered(
                m,
                &Layers {
                    hem: [-0.064, -0.022, -0.088, -0.15],
                    crown: 0.024,
                    side: 0.005,
                    rows: &[
                        (14, 0.0, 0.001),
                        (12, 0.056, 0.007),
                        (10, 0.108, 0.011),
                        (7, 0.15, 0.014),
                    ],
                    kick: 0.016,
                    wide: 0.0285,
                    turn: 0.3,
                    dye: (1, 2),
                },
            );
            bangs(
                m,
                &[
                    (-26.0, 78.0, -62.0, -4.6, 21.0, false),
                    (-18.0, 74.0, -44.0, -0.6, 24.0, false),
                    (-8.0, 72.0, -24.0, 0.8, 22.0, false),
                    (2.0, 70.0, -7.0, -1.4, 18.0, false),
                    (8.0, 72.0, 10.0, 1.0, 20.0, false),
                    (16.0, 74.0, 29.0, -0.9, 23.0, true),
                    (24.0, 76.0, 47.0, 0.2, 23.0, false),
                    (32.0, 78.0, 64.0, -4.9, 21.0, false),
                ],
                [0.020, 0.024, 0.007],
                0.0085,
            );
        }
        // 짧게 친 머리: 두피에 붙고 앞만 살짝 세운다
        "crop" => {
            layered(
                m,
                &Layers {
                    hem: [-0.022, 0.024, -0.006, -0.070],
                    crown: 0.013,
                    side: 0.0035,
                    rows: &[
                        (17, 0.0, 0.0),
                        (15, 0.036, 0.002),
                        (13, 0.072, 0.004),
                        (10, 0.108, 0.006),
                    ],
                    kick: 0.004,
                    wide: 0.0235,
                    turn: 0.3,
                    dye: (1, 2),
                },
            );
            bangs(
                m,
                &[
                    (-42.0, 58.0, -56.0, 2.6, 17.0, false),
                    (-28.0, 60.0, -39.0, 4.0, 19.0, false),
                    (-14.0, 60.0, -22.0, 3.2, 19.0, false),
                    (0.0, 60.0, -5.0, 4.6, 18.0, false),
                    (14.0, 60.0, 11.0, 3.6, 19.0, true),
                    (28.0, 60.0, 28.0, 4.7, 19.0, false),
                    (42.0, 58.0, 47.0, 3.0, 18.0, false),
                ],
                [0.008, 0.017, 0.013],
                0.0078,
            );
        }
        // 귀를 반쯤 덮고 뒷덜미까지 층이 진다
        "mid" => {
            layered(
                m,
                &Layers {
                    hem: [-0.050, -0.016, -0.046, -0.104],
                    crown: 0.022,
                    side: 0.006,
                    rows: &[(15, 0.0, 0.002), (12, 0.044, 0.006), (9, 0.094, 0.009)],
                    kick: 0.005,
                    wide: 0.0285,
                    turn: 0.3,
                    dye: (1, 2),
                },
            );
            bangs(
                m,
                &[
                    (28.0, 76.0, -60.0, -3.4, 21.0, false),
                    (28.0, 74.0, -42.0, -0.4, 25.0, false),
                    (28.0, 72.0, -22.0, 0.9, 25.0, true),
                    (28.0, 70.0, -3.0, -0.6, 22.0, false),
                    (28.0, 70.0, 16.0, 1.3, 22.0, false),
                    (32.0, 72.0, 38.0, 0.3, 22.0, false),
                    (36.0, 74.0, 60.0, -3.2, 21.0, false),
                ],
                [0.018, 0.022, 0.006],
                0.0085,
            );
        }
        // 목덜미 위에서 틀어 올린 머리
        "cap" => {
            let knot = (PI, deg(2.0));
            combed(m, knot, 0.011);
            let d = (m.head.on(knot.0, knot.1, 0.0) - m.head.c).normalize();
            let k = m.head.on(knot.0, knot.1, 0.018);
            m.ball(k, v3(0.044, 0.030, 0.024));
            // 옆으로 누운 타래를 감는다
            for turn in 0..3 {
                let path: Vec<Vec3> = (0..=12)
                    .map(|i| {
                        let a = i as f32 / 12.0 * TAU + turn as f32 * 2.1;
                        let r = 0.040 - 0.013 * turn as f32;
                        k + v3(a.cos() * r * 1.25, a.sin() * r * 0.85, 0.0)
                            + d * (0.004 + 0.011 * turn as f32)
                    })
                    .collect();
                m.lock(&path, 26, false, |_| (0.0140, 0.0125));
            }
            for s in [-1.0f32, 1.0] {
                let path = m.fall(
                    (deg(40.0 * s), deg(56.0)),
                    (deg(68.0 * s), -0.080),
                    [0.010, 0.018, 0.010],
                    true,
                );
                m.tress(&path, bulk(0.0115, 0.0060), false);
            }
            bangs(
                m,
                &[
                    (-22.0, 68.0, 52.0, -0.4, 20.0, false),
                    (-22.0, 66.0, 34.0, 1.6, 23.0, true),
                    (-22.0, 66.0, 14.0, 2.7, 22.0, false),
                    (-22.0, 64.0, -6.0, 3.0, 18.0, false),
                    (-28.0, 66.0, -34.0, 2.0, 19.0, false),
                    (-32.0, 68.0, -52.0, -0.6, 18.0, false),
                ],
                [0.014, 0.021, 0.006],
                0.007,
            );
        }
        // 등까지 곧게. 옆머리는 어깨 앞으로 내려온다
        "long" => {
            m.base(
                |az| natural(az, 0.085, -0.02, -0.07),
                |_, el| 0.008 + 0.006 * smooth(0.0, 1.0, el),
            );
            for (row, (n, up)) in [(12, 0.008f32), (10, 0.017)].into_iter().enumerate() {
                for i in 0..n {
                    let az = deg(74.0) + (i as f32 + 0.5) / n as f32 * deg(212.0);
                    let j = toss(i + row * 23);
                    let back = smooth(deg(80.0), deg(170.0), PI - (az - PI).abs());
                    let path = m.fall(
                        (az, deg(78.0)),
                        (
                            az + 0.04 * j,
                            -0.30 - 0.06 * back + 0.03 * j + 0.06 * row as f32,
                        ),
                        [0.013, up + 0.010 + 0.002 * j, up + 0.004 + 0.012 * back],
                        true,
                    );
                    m.tress(&path, bulk(0.0355, 0.0125), row == 1 && i == 1);
                }
            }
            for s in [-1.0f32, 1.0] {
                for (a, y, w) in [(56.0, -0.135, 0.018), (70.0, -0.215, 0.021)] {
                    let path = m.fall(
                        (deg(a * 0.6 * s), deg(74.0)),
                        (deg(a * s), y),
                        [0.020, 0.024, 0.014],
                        true,
                    );
                    m.tress(&path, bulk(w, 0.0085), false);
                }
            }
            bangs(
                m,
                &[
                    (-24.0, 72.0, -40.0, 0.8, 21.0, false),
                    (-14.0, 70.0, -23.0, 2.4, 20.0, false),
                    (-4.0, 70.0, -8.0, 1.3, 18.0, false),
                    (4.0, 70.0, 6.0, 2.6, 17.0, false),
                    (12.0, 70.0, 20.0, 1.5, 20.0, true),
                    (24.0, 72.0, 39.0, 0.7, 21.0, false),
                ],
                [0.021, 0.022, 0.006],
                0.0075,
            );
        }
        "pony" => {
            combed(m, (PI, deg(46.0)), 0.012);
            let k = m.head.on(PI, deg(46.0), 0.012);
            tail(
                m,
                &[
                    k,
                    k + v3(0.0, 0.030, -0.040),
                    k + v3(0.0, 0.000, -0.088),
                    k + v3(0.0, -0.095, -0.106),
                    k + v3(0.0, -0.205, -0.090),
                    k + v3(0.0, -0.300, -0.062),
                ],
                9,
                0.040,
                0.006,
            );
            for s in [-1.0f32, 1.0] {
                let path = m.fall(
                    (deg(44.0 * s), deg(56.0)),
                    (deg(66.0 * s), -0.095),
                    [0.010, 0.018, 0.010],
                    true,
                );
                m.tress(&path, bulk(0.0135, 0.0065), false);
            }
            bangs(
                m,
                &[
                    (20.0, 68.0, -52.0, -0.6, 21.0, false),
                    (20.0, 66.0, -34.0, 1.6, 23.0, false),
                    (20.0, 66.0, -15.0, 2.4, 22.0, false),
                    (22.0, 64.0, 5.0, 2.0, 19.0, true),
                    (26.0, 66.0, 30.0, 1.7, 19.0, false),
                    (30.0, 68.0, 50.0, -0.4, 19.0, false),
                ],
                [0.014, 0.021, 0.006],
                0.007,
            );
        }
        "bun" => {
            combed(m, (PI, deg(58.0)), 0.011);
            let d = (m.head.on(PI, deg(58.0), 0.0) - m.head.c).normalize();
            let k = m.head.on(PI, deg(58.0), 0.034);
            m.ball(k, v3(0.036, 0.034, 0.036));
            let u = Vec3::X;
            let w = d.cross(u);
            // 돌돌 감아 올린 타래
            for turn in 0..3 {
                let path: Vec<Vec3> = (0..=12)
                    .map(|i| {
                        let a = i as f32 / 12.0 * TAU + turn as f32 * 2.1;
                        let r = 0.040 - 0.012 * turn as f32;
                        let up = -0.014 + 0.017 * turn as f32 + 0.004 * (a * 1.0).sin();
                        k + (u * a.cos() + w * a.sin()) * r + d * up
                    })
                    .collect();
                m.lock(&path, 26, false, |_| (0.0150, 0.0135));
            }
            for s in [-1.0f32, 1.0] {
                bangs(
                    m,
                    &[
                        (6.0 * s, 64.0, 34.0 * s, 2.2, 18.0, s < 0.0),
                        (8.0 * s, 68.0, 50.0 * s, -0.6, 19.0, false),
                        (14.0 * s, 70.0, 66.0 * s, -5.6, 14.0, false),
                    ],
                    [0.013, 0.026, 0.008],
                    0.0065,
                );
            }
            bangs(
                m,
                &[(0.0, 62.0, 4.0, 3.4, 10.0, false)],
                [0.013, 0.018, 0.006],
                0.005,
            );
        }
        "twin" | "braid" | "odango" => {
            // 가운데 가르마에서 양쪽으로 빗어 묶는다
            let el = match name {
                "twin" => deg(20.0),
                "braid" => deg(-26.0),
                _ => deg(56.0),
            };
            let az = if name == "braid" {
                deg(118.0)
            } else {
                deg(104.0)
            };
            m.base(
                |a| natural(a, 0.090, 0.012, -0.080) + if name == "odango" { 0.006 } else { 0.0 },
                |a, _| 0.007 - 0.004 * (-(a.abs().min(PI - a.abs()) / 0.10).powi(2)).exp(),
            );
            for s in [-1.0f32, 1.0] {
                let knot = m.head.on(az * s, el, 0.004);
                for i in 0..13 {
                    let a = (i as f32 + 0.4) / 13.0 * PI * s;
                    let top = i % 2 == 0;
                    let from = if top {
                        // 이마에서 정수리를 넘어 목덜미까지 이어진 가르마에서 갈라진다
                        let el = deg(48.0 + 160.0 * i as f32 / 12.0);
                        let side = if el > FRAC_PI_2 { -0.05 } else { 0.05 };
                        m.head.on(side * s, el, 0.005)
                    } else {
                        let low = natural(a, 0.092, 0.012, -0.084);
                        m.head.on(a, m.head.el(low), 0.001)
                    };
                    let path: Vec<Vec3> = (0..=5)
                        .map(|k| {
                            let t = k as f32 / 5.0;
                            let p = from + (knot - from) * t;
                            let d = (p - m.head.c).normalize();
                            let r = m.head.r;
                            let e = v3(d.x / r.x, d.y / r.y, d.z / r.z).length();
                            m.head.c + d * (1.0 / e + 0.007 + 0.006 * (PI * t).sin())
                        })
                        .collect();
                    m.lock(&path, 10, false, |t| (0.0185 * (1.0 - 0.5 * t), 0.0052));
                }
                let k = m.head.on(az * s, el, 0.014);
                match name {
                    "twin" => tail(
                        m,
                        &[
                            k,
                            k + v3(0.038 * s, 0.016, -0.004),
                            k + v3(0.058 * s, -0.050, -0.006),
                            k + v3(0.056 * s, -0.150, -0.002),
                            k + v3(0.044 * s, -0.250, 0.010),
                            k + v3(0.030 * s, -0.330, 0.020),
                        ],
                        7,
                        0.033,
                        0.007,
                    ),
                    "braid" => {
                        let path = [
                            k,
                            v3(0.112 * s, m.head.eye - 0.115, -0.020),
                            v3(0.104 * s, m.head.eye - 0.165, 0.052),
                            v3(0.096 * s, m.head.eye - 0.235, 0.098),
                            v3(0.090 * s, m.head.eye - 0.315, 0.110),
                        ];
                        // 세 갈래가 번갈아 넘어간다
                        for n in 0..15 {
                            let t = n as f32 / 15.0 * 4.0;
                            let (p, q) = (along(&path, t), along(&path, (t + 0.42).min(4.0)));
                            let out = if n % 2 == 0 { 1.0 } else { -1.0 };
                            let dir = (q - p).normalize();
                            let side = dir.cross(Vec3::Z).normalize() * (0.0095 * out);
                            let fat = 0.0175 * (1.0 - 0.28 * n as f32 / 15.0);
                            m.tress(
                                &[
                                    p + side * 1.35,
                                    (p + q) * 0.5 + side * 0.9 + Vec3::Z * 0.004,
                                    q - side * 0.6,
                                ],
                                Bulk {
                                    w: fat,
                                    h: fat * 0.72,
                                    root: 0.75,
                                },
                                n == 4,
                            );
                        }
                        let end = path[4];
                        for n in 0..4 {
                            let a = n as f32 * 1.6;
                            m.tress(
                                &[
                                    end + v3(0.0, 0.012, 0.0),
                                    end - v3(0.0, 0.010, 0.0),
                                    end + v3(0.010 * a.cos(), -0.034, 0.008 * a.sin()),
                                ],
                                bulk(0.0095, 0.008),
                                false,
                            );
                        }
                    }
                    _ => {
                        let d = (k - m.head.c).normalize();
                        let c = k + d * 0.027;
                        m.ball(c, v3(0.030, 0.030, 0.030));
                        let u = d.cross(Vec3::Z).normalize();
                        let w = d.cross(u);
                        for turn in 0..3 {
                            let path: Vec<Vec3> = (0..=10)
                                .map(|i| {
                                    let a = (i as f32 / 10.0 * TAU + turn as f32 * 2.0) * s;
                                    let r = 0.032 - 0.010 * turn as f32;
                                    c + (u * a.cos() + w * a.sin()) * r
                                        + d * (-0.012 + 0.015 * turn as f32)
                                })
                                .collect();
                            m.lock(&path, 22, false, |_| (0.0125, 0.0115));
                        }
                    }
                }
            }
            let list: &[Bang] = match name {
                // 둥글게 내린 앞머리
                "twin" => &[
                    (-26.0, 68.0, -52.0, -2.2, 17.0, false),
                    (-20.0, 68.0, -34.0, 1.4, 22.0, false),
                    (-8.0, 68.0, -14.0, 2.3, 23.0, true),
                    (6.0, 68.0, 7.0, 2.4, 22.0, false),
                    (18.0, 68.0, 27.0, 1.8, 22.0, false),
                    (24.0, 68.0, 46.0, -0.8, 20.0, false),
                ],
                // 한쪽으로 넘긴 앞머리
                "braid" => &[
                    (-16.0, 68.0, 50.0, 0.4, 21.0, false),
                    (-16.0, 66.0, 32.0, 1.9, 23.0, false),
                    (-14.0, 66.0, 12.0, 2.9, 22.0, false),
                    (-16.0, 64.0, -8.0, 2.6, 18.0, false),
                    (-22.0, 66.0, -36.0, 1.8, 19.0, false),
                    (-28.0, 68.0, -56.0, -2.4, 17.0, false),
                ],
                // 이마가 보이는 성긴 앞머리와 긴 옆머리
                _ => &[
                    (-20.0, 68.0, -62.0, -7.4, 16.0, false),
                    (-14.0, 66.0, -40.0, 1.2, 17.0, false),
                    (-6.0, 66.0, -17.0, 2.8, 16.0, false),
                    (2.0, 66.0, 3.0, 1.9, 14.0, false),
                    (8.0, 66.0, 21.0, 2.9, 16.0, false),
                    (16.0, 66.0, 41.0, 1.0, 17.0, true),
                    (22.0, 68.0, 62.0, -7.4, 16.0, false),
                ],
            };
            bangs(m, list, [0.013, 0.020, 0.006], 0.007);
        }
        // 숏컷: 귀를 스치는 짧은 층, 정수리는 도톰하고 목덜미는 붙는다
        _ => {
            layered(
                m,
                &Layers {
                    hem: [-0.040, 0.004, -0.030, -0.094],
                    crown: 0.021,
                    side: 0.003,
                    rows: &[(15, 0.0, 0.001), (12, 0.046, 0.005), (9, 0.096, 0.009)],
                    kick: 0.003,
                    wide: 0.0285,
                    turn: -0.3,
                    dye: (1, 2),
                },
            );
            bangs(
                m,
                &[
                    (-26.0, 76.0, 58.0, -1.8, 21.0, false),
                    (-26.0, 74.0, 40.0, 0.8, 25.0, false),
                    (-24.0, 72.0, 21.0, 2.0, 25.0, true),
                    (-26.0, 70.0, 2.0, 2.6, 23.0, false),
                    (-28.0, 70.0, -18.0, 2.0, 20.0, false),
                    (-32.0, 72.0, -40.0, 1.2, 20.0, false),
                    (-36.0, 74.0, -58.0, -2.4, 19.0, false),
                ],
                [0.019, 0.026, 0.006],
                0.0078,
            );
        }
    }
}

/// 모든 머리 모양과, 귀, 뒤통수에서 목으로 이어지는 살
pub(super) fn grow(groups: &Groups, marks: &Marks, out: &mut Groups) {
    let Some((_, hi)) = head_box(groups) else {
        return;
    };
    let mut skull = MeshData::default();
    let mut flesh = None;
    for (l, mesh) in groups {
        if l.bone == Some(Bone::Head) && l.tint == Some(Tint::Skin) && l.feature == Feature::None {
            skull.append(mesh, Mat4::IDENTITY);
            flesh = Some(*l);
        }
    }
    let Some(flesh) = flesh else { return };
    let head = Head::of(&skull, marks.eye.y, hi.y);
    let head = &head;
    let neck = hi.y - 0.276;
    let weigh = &|q: Vec3| {
        // 귀밑 아래는 흔들리는 뼈를 따른다
        let t = smooth(marks.eye.y - 0.03, neck - 0.14, q.y) * 0.85;
        let t = t.max(smooth(-0.17, -0.25, q.z) * 0.7);
        SkinWeights::from_pairs(&[
            (Bone::Head.index() as u8, 1.0 - t),
            (Bone::Hair.index() as u8, t),
        ])
    };
    let made: Vec<(&str, MeshData, MeshData)> = std::thread::scope(|s| {
        NAMES
            .map(|name| {
                s.spawn(move || {
                    let mut m = Mane::new(head, lowest(name));
                    shape(name, &mut m);
                    let g = m.done();
                    (name, g.mesh(&g.plain, weigh), g.mesh(&g.dyed, weigh))
                })
            })
            .into_iter()
            .map(|w| w.join().expect("머리 빚기"))
            .collect()
    });
    let skin = skull.mean_color();
    let whole = |s: Sheet| s.mesh(skin, |_| SkinWeights::rigid(Bone::Head.index() as u8));
    let (ear, nape) = (whole(ears(marks)), whole(nape(marks)));
    for (name, plain, dyed) in made {
        let feature = style(name);
        let look = hair_look(feature);
        out.push((look, plain));
        if dyed.vertex_count() > 0 {
            let tint = Some(Tint::Streak);
            out.push((Look { tint, ..look }, dyed));
        }
        let tie = ties(name, head);
        if tie.vertex_count() > 0 {
            let skin = tie.positions().iter().map(|p| weigh(*p)).collect();
            let tie = tie.with_skin(skin).expect("정점 수");
            let l = Look {
                color: [0.227, 0.036, 0.024],
                tint: None,
                material: Material::Plain,
                ..look
            };
            out.push((l, tie));
        }
        let l = Look { feature, ..flesh };
        out.push((l, ear.clone()));
        let outline = false;
        out.push((Look { outline, ..l }, nape.clone()));
    }
}

/// 두 귀: 귓바퀴와 귓불, 안쪽의 오목한 곳
fn ears(m: &Marks) -> Sheet {
    let at = v3(0.1235, m.eye.y - 0.008, -0.020);
    let one = |p: Vec3| {
        // 귀의 좌표: 앞뒤(뒤 +), 위아래, 바깥
        let d = p - at;
        let (s, c) = 0.42f32.sin_cos();
        let (back, out) = (-d.z * c + d.x * s, d.x * c + d.z * s);
        let q = v3(back - d.y * 0.16, d.y, out);
        let shell = egg(q, v3(0.004, 0.003, 0.002), v3(0.0155, 0.0255, 0.0075));
        let lobe = egg(q, v3(-0.003, -0.019, 0.001), v3(0.0085, 0.0095, 0.006));
        let bowl = egg(q, v3(0.001, 0.003, 0.0100), v3(0.0090, 0.0175, 0.0060));
        join(
            join(shell, lobe, 0.008).max(-bowl),
            egg(q, v3(-0.0085, -0.002, 0.004), v3(0.0035, 0.0055, 0.004)),
            0.002,
        )
    };
    let left = sculpt(
        at - v3(0.030, 0.040, 0.034),
        at + v3(0.030, 0.040, 0.034),
        0.0022,
        one,
    );
    let mut both = left.clone();
    let flip = |v: &Vec3| v3(-v.x, v.y, v.z);
    both.add(&Sheet {
        p: left.p.iter().map(flip).collect(),
        q: left.q.iter().map(flip).collect(),
        n: left.n.iter().map(flip).collect(),
        idx: left
            .idx
            .chunks(3)
            .flat_map(|t| [t[0], t[2], t[1]])
            .collect(),
    });
    both
}

/// 귀 뒤에서 목덜미로 이어지는 살 (머리통이 여기서 턱지지 않게)
fn nape(m: &Marks) -> Sheet {
    let y = m.eye.y;
    let field = |p: Vec3| {
        let back = egg(p, v3(0.0, y + 0.006, -0.046), v3(0.1175, 0.068, 0.088));
        let neck = stick(
            p,
            v3(0.0, y - 0.05, -0.022),
            v3(0.0, y - 0.13, -0.010),
            0.046,
            0.034,
        );
        join(back, neck, 0.022)
    };
    sculpt(
        v3(-0.14, y - 0.12, -0.15),
        v3(0.14, y + 0.03, 0.07),
        0.007,
        field,
    )
    .cut(|p, _, _| (y + 0.014 - p.y).min(p.y - y + 0.105))
}

#[cfg(test)]
mod tests {
    use super::super::HAIR_STYLES;
    use super::*;

    /// 단발을 뺀 모든 머리 모양을 빚는다 (이름이 틀리면 다른 머리가 나온다)
    #[test]
    fn every_style_but_the_bob_is_sculpted() {
        assert_eq!(NAMES.len() + 1, HAIR_STYLES.len());
        for name in NAMES {
            assert!(HAIR_STYLES.contains(&name), "{name}");
        }
    }
}
