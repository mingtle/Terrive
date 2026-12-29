//! 길과 마당, 방을 채우는 것들의 모양: 차, 벤치, 신호등, 길 가장자리 돌, 운동장, 실내 벽.
//!
//! 건물(`architecture`)처럼 코드로 만들고 재질마다 한 메시로 합친다. 지도(`WorldMap`)에 없는 것은
//! 부딪히지 않으므로 가늘거나 납작한 것만 둔다.

use std::f32::consts::{FRAC_PI_2, TAU};

use terrive_core::Rng;
use terrive_math::{Mat4, Vec3};
use terrive_render::{Material, MeshData, Renderer, Rgb};
use terrive_shared::city::{CAR_LENGTH, CAR_WIDTH, SIDEWALK, StreetItem, StreetItemKind};
use terrive_shared::map::{Building, BuildingKind, Rect, WorldMap};
use terrive_shared::play::{FIELD, GOAL_WIDTH};

use crate::architecture::{Builder, Wall};
use crate::components::{Facing, NightLight, Part};

/// 차 색: 흰색, 은색, 검정, 짙은 회색, 남색, 짙은 빨강, 베이지, 짙은 초록
const CAR_PAINT: [Rgb; 8] = [
    [0.86, 0.86, 0.85],
    [0.55, 0.57, 0.60],
    [0.05, 0.05, 0.06],
    [0.20, 0.21, 0.23],
    [0.07, 0.13, 0.32],
    [0.48, 0.05, 0.06],
    [0.70, 0.62, 0.48],
    [0.08, 0.24, 0.16],
];
const GLASS: Rgb = [0.03, 0.036, 0.045];
const RUBBER: Rgb = [0.03, 0.03, 0.032];
const TRIM: Rgb = [0.05, 0.05, 0.055];
const CHROME: Rgb = [0.70, 0.70, 0.72];
const IRON: Rgb = [0.10, 0.11, 0.115];
const GALVANIZED: Rgb = [0.42, 0.43, 0.45];
const PLANK: Rgb = [0.95, 0.80, 0.64];
const GRANITE: Rgb = [0.92, 0.90, 0.86];
const LINE: Rgb = [0.95, 0.95, 0.93];
const YELLOW: Rgb = [0.92, 0.70, 0.16];

/// 길가와 마당의 것들 (한 번 만들어 여러 곳에 놓는다)
pub struct Props {
    /// 색마다: 가까이서 볼 차와 멀리서 볼 차
    cars: Vec<(Vec<Part>, Vec<Part>)>,
    bench: Vec<Part>,
    bin: Vec<Part>,
    pub city_lamp: Vec<Part>,
    /// 신호등, 소화전, 맨홀, 빗물받이
    pub signal: Vec<Part>,
    pub hydrant: Vec<Part>,
    pub manhole: Vec<Part>,
    pub drain: Vec<Part>,
    /// 가로수 둘레의 흙과 테두리
    pub pit: Vec<Part>,
    /// 마을 돌길 가장자리 돌 (지도 좌표)
    pub edging: Vec<Part>,
    /// 건물 둘레에 깐 돌 (지도 좌표)
    pub aprons: Vec<Part>,
    pub field: Vec<Part>,
    pub office: Room,
    pub home: Room,
}

/// 방: 바닥과 네 벽. 벽은 카메라가 그 바깥에 있으면 그리지 않는다
pub struct Room {
    pub floor: Vec<Part>,
    pub walls: Vec<(Vec<Part>, Facing)>,
}

impl Props {
    pub fn upload(r: &mut Renderer, map: &WorldMap) -> Self {
        let mut up = |b: Builder| b.finish(r);
        let zone = |id| {
            let z = map.zones.iter().find(|z| z.id == id);
            z.map_or((8.0, 6.0), |z| (z.half_x, z.half_z))
        };
        Self {
            cars: (0..CAR_PAINT.len())
                .map(|c| (up(car(c, true)), up(car(c, false))))
                .collect(),
            bench: up(bench()),
            bin: up(bin()),
            city_lamp: up(city_lamp()),
            signal: up(signal()),
            hydrant: up(hydrant()),
            manhole: up(manhole()),
            drain: up(drain()),
            pit: up(pit()),
            edging: up(edging(map)),
            aprons: up(aprons(map)),
            field: up(field()),
            office: raise_room(zone(terrive_shared::map::OFFICE), false, &mut up),
            home: raise_room(zone(terrive_shared::map::HOME), true, &mut up),
        }
    }

    /// 길가 물건의 가까운 모습과 먼 모습
    pub fn item(&self, item: &StreetItem) -> (&Vec<Part>, Option<&Vec<Part>>) {
        match item.kind {
            StreetItemKind::Car(c) => {
                let (near, far) = &self.cars[c as usize % self.cars.len()];
                (near, Some(far))
            }
            StreetItemKind::Bench => (&self.bench, None),
            StreetItemKind::Bin => (&self.bin, None),
        }
    }
}

fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 꺾은선의 값
fn along(points: &[(f32, f32)], x: f32) -> f32 {
    for p in points.windows(2) {
        if x <= p[1].0 {
            let t = ((x - p[0].0) / (p[1].0 - p[0].0)).clamp(0.0, 1.0);
            // 이음새가 각지지 않게 살짝 굽힌다
            return mix(p[0].1, p[1].1, t * t * (3.0 - 2.0 * t) * 0.5 + t * 0.5);
        }
    }
    points.last().map_or(0.0, |p| p.1)
}

/// 단면을 길이 방향으로 이은 매끈한 껍질. 면마다 색을 정한다 (칸 i, 둘레 j)
fn loft(rings: &[Vec<Vec3>], paint: impl Fn(usize, usize) -> Option<Rgb>) -> MeshData {
    let mut p = Vec::new();
    let mut idx = Vec::new();
    let mut colors = Vec::new();
    for (i, pair) in rings.windows(2).enumerate() {
        for j in 0..pair[0].len() - 1 {
            let Some(c) = paint(i, j) else { continue };
            let q = [pair[0][j], pair[1][j], pair[1][j + 1], pair[0][j + 1]];
            let at = p.len() as u32;
            p.extend(q);
            colors.extend([c; 4]);
            idx.extend([0, 1, 2, 0, 2, 3].map(|k| at + k));
        }
    }
    let n = vec![Vec3::Y; p.len()];
    let mut m = MeshData::from_triangles(p, Some(n), idx).expect("차 껍질");
    // 같은 자리의 법선을 모아 매끈하게
    m.map_positions(|q| q);
    m.with_colors(colors).expect("정점 색")
}

/// 색이 든 메시를 재질마다 나눠 붙이지 않고 그대로 붙인다
fn put(b: &mut Builder, m: Material, shape: &MeshData, at: Mat4) {
    b.painted(m, shape, at);
}

const WHEEL_X: f32 = 1.36;
const WHEEL_R: f32 = 0.335;

/// 세워 둔 차: 앞이 +x. 색 번호의 짝홀로 세단과 뒤가 높은 차
fn car(color: usize, fine: bool) -> Builder {
    let mut b = Builder::default();
    let paint = CAR_PAINT[color];
    let tall = color % 2 == 1;
    let (half, wide) = (CAR_LENGTH / 2.0, CAR_WIDTH / 2.0);
    let n = if fine { 56 } else { 16 };
    let at = |i: usize| -half + CAR_LENGTH * i as f32 / n as f32;
    // 윗선: 보닛에서 앞창 밑으로, 허리선, 트렁크
    let top = [
        (-2.2, 0.72),
        (-2.1, 0.90),
        (-1.3, 0.97),
        (0.9, 0.95),
        (1.9, 0.80),
        (2.12, 0.68),
        (2.2, 0.56),
    ];
    let wide_at = |x: f32| {
        let t = (x.abs() / half).clamp(0.0, 1.0);
        wide * (1.0 - 0.20 * t.powi(6) - 0.05 * t.powi(2))
    };
    let body: Vec<Vec<Vec3>> = (0..=n)
        .map(|i| {
            let x = at(i);
            let (w, y) = (wide_at(x), along(&top, x));
            // 바퀴 자리는 둥글게 파인다
            let arch = [-WHEEL_X, WHEEL_X]
                .into_iter()
                .map(|c| {
                    let r: f32 = 0.42;
                    let d = r * r - (x - c) * (x - c);
                    if d > 0.0 { WHEEL_R + d.sqrt() } else { 0.0 }
                })
                .fold(0.0f32, f32::max);
            let low = mix(0.24, 0.40, (x.abs() / half).powi(8));
            let foot = low.max(arch);
            let line = foot.max(0.62);
            let side = |s: f32| {
                [
                    v3(x, foot, w * 0.95 * s),
                    v3(x, foot + 0.02, w * s),
                    v3(x, line, w * 1.0 * s),
                    v3(x, mix(line, y, 0.55), w * 0.97 * s),
                    v3(x, y - 0.03, w * 0.90 * s),
                    v3(x, y, w * 0.78 * s),
                ]
            };
            let mut ring: Vec<Vec3> = side(-1.0).to_vec();
            ring.push(v3(x, y + 0.025, 0.0));
            ring.extend(side(1.0).into_iter().rev());
            ring
        })
        .collect();
    put(
        &mut b,
        Material::Metal,
        &loft(&body, |_, _| Some(paint)),
        Mat4::IDENTITY,
    );
    // 앞뒤 막음
    for (ring, dir) in [(&body[0], -1.0f32), (&body[n], 1.0)] {
        for j in 0..ring.len() / 2 {
            let k = ring.len() - 1 - j;
            let q = [ring[j], ring[k], ring[k - 1], ring[j + 1]];
            let q = if dir > 0.0 {
                [q[1], q[0], q[3], q[2]]
            } else {
                q
            };
            b.quad(Material::Metal, q, paint);
        }
    }
    // 유리 지붕과 기둥
    let (front, back) = (1.05, if tall { -1.95 } else { -1.55 });
    let roof = if tall {
        vec![
            (back, 1.0),
            (-1.75, 1.36),
            (-1.2, 1.46),
            (0.2, 1.45),
            (0.42, 1.38),
            (front, 0.96),
        ]
    } else {
        vec![
            (back, 0.97),
            (-0.85, 1.34),
            (-0.4, 1.43),
            (0.15, 1.43),
            (0.40, 1.36),
            (front, 0.95),
        ]
    };
    let m = if fine { 40 } else { 8 };
    let gx = |i: usize| mix(back, front, i as f32 / m as f32);
    let cabin: Vec<Vec<Vec3>> = (0..=m)
        .map(|i| {
            let x = gx(i);
            let y = along(&roof, x);
            let belt = (along(&top, x) - 0.02).min(y);
            let t = ((y - belt) / 0.46).clamp(0.0, 1.0);
            let (lo, hi) = (wide_at(x) * 0.86, mix(wide_at(x) * 0.86, 0.62, t));
            let mut ring = Vec::new();
            for s in [-1.0f32, 1.0] {
                let mut side = vec![
                    v3(x, belt, lo * s),
                    v3(x, belt + 0.03 * t, lo * 0.995 * s),
                    v3(x, mix(belt, y, 0.82), mix(lo, hi, 0.80) * s),
                    v3(x, mix(belt, y, 0.95), hi * 0.97 * s),
                    v3(x, y, hi * 0.84 * s),
                ];
                if s > 0.0 {
                    side.reverse();
                    ring.push(v3(x, y + 0.02, 0.0));
                }
                ring.extend(side);
            }
            ring
        })
        .collect();
    let rear = if tall { -1.62 } else { -0.80 };
    let glazed = |i: usize, j: usize| {
        let x = (gx(i) + gx(i + 1)) / 2.0;
        let last = cabin[0].len() - 2;
        let edge = j.min(last - j);
        let clear = match edge {
            // 옆 유리: 앞·가운데·뒤 기둥을 남긴다
            1 => {
                x < 0.70
                    && x > back + 0.36
                    && (x + 0.28).abs() > 0.05
                    && !(tall && (x + 1.18).abs() < 0.05)
            }
            // 앞창과 뒤창
            3..=5 => x > 0.40 || x < rear,
            _ => false,
        };
        Some(if clear { GLASS } else { paint })
    };
    put(
        &mut b,
        Material::Metal,
        &loft(&cabin, glazed),
        Mat4::IDENTITY,
    );
    // 바퀴
    b.block(
        v3(0.0, 0.56, 0.0),
        v3(3.9, 0.52, 1.28),
        Material::Plain,
        TRIM,
    );
    let round = crate::street_furniture::cylinder(if fine { 24 } else { 10 });
    let axis = Mat4::from_rotation_x(FRAC_PI_2);
    for x in [-WHEEL_X, WHEEL_X] {
        for s in [-1.0f32, 1.0] {
            let c = v3(x, WHEEL_R, s * (wide - 0.12));
            let disc = |r: f32, w: f32, push: f32| {
                Mat4::from_translation(c + Vec3::Z * (s * push))
                    * axis
                    * Mat4::from_scale(v3(r * 2.0, w, r * 2.0))
            };
            let off = NightLight::None;
            b.mesh(
                Material::Plain,
                off,
                &round,
                Mat4::from_translation(Vec3::Y * 0.09) * disc(0.41, 0.06, -0.10),
                TRIM,
            );
            b.mesh(
                Material::Plain,
                off,
                &round,
                disc(WHEEL_R, 0.22, 0.0),
                RUBBER,
            );
            b.mesh(
                Material::Metal,
                off,
                &round,
                disc(0.225, 0.225, 0.0),
                [0.16, 0.16, 0.17],
            );
            if !fine {
                continue;
            }
            // 바퀴살 다섯
            for k in 0..5 {
                let a = TAU * k as f32 / 5.0 + 0.3;
                let d = v3(a.cos(), a.sin(), 0.0);
                let o = c + Vec3::Z * (s * 0.112);
                b.beam(o + d * 0.04, o + d * 0.215, 0.05, Material::Metal, CHROME);
            }
            b.mesh(Material::Metal, off, &round, disc(0.05, 0.25, 0.0), CHROME);
            b.mesh(
                Material::Metal,
                off,
                &crate::models::tailor::torus(0.215, 0.016, 0.0, TAU),
                Mat4::from_translation(c + Vec3::Z * (s * 0.11)) * axis,
                CHROME,
            );
        }
    }
    if !fine {
        return b;
    }
    // 앞뒤 얼굴: 전조등, 흡기구, 번호판, 범퍼 밑단, 후미등
    let nose = |z: f32, y: f32, out: f32| v3(half + out - 0.02 - 0.10 * (z / wide).powi(4), y, z);
    for s in [-1.0f32, 1.0] {
        let z = s * 0.62;
        let lamp = |at: Vec3, size: Vec3, c: Rgb, b: &mut Builder| {
            b.ball(at, size, Material::Metal, c);
        };
        lamp(
            nose(z, 0.655, -0.10),
            v3(0.30, 0.13, 0.42),
            [0.95, 0.95, 0.92],
            &mut b,
        );
        lamp(
            nose(z, 0.655, -0.085),
            v3(0.30, 0.07, 0.16),
            [0.50, 0.56, 0.62],
            &mut b,
        );
        let tail = v3(-half + 0.09, 0.79, s * 0.60);
        lamp(tail, v3(0.24, 0.13, 0.44), [0.62, 0.03, 0.03], &mut b);
        // 옆거울
        b.beam(
            v3(0.72, 0.99, s * 0.80),
            v3(0.70, 1.03, s * 0.89),
            0.04,
            Material::Plain,
            TRIM,
        );
        b.ball(
            v3(0.70, 1.05, s * 0.92),
            v3(0.14, 0.13, 0.2),
            Material::Metal,
            paint,
        );
        // 문 이음, 손잡이, 아래 널
        let side = Wall::new(v3(0.0, 0.0, s * (wide - 0.012)), Vec3::Z * s);
        for x in [0.62f32, -0.28, -1.0] {
            let u = x * s;
            b.slab(
                &side,
                (u - 0.006, u + 0.006),
                (0.42, 0.86),
                (-0.02, 0.004),
                Material::Plain,
                TRIM,
            );
        }
        for x in [-0.12f32, -0.86] {
            let u = x * s;
            b.slab(
                &side,
                (u - 0.08, u + 0.08),
                (0.785, 0.81),
                (-0.03, 0.022),
                Material::Metal,
                CHROME,
            );
        }
        b.slab(
            &side,
            (-0.90, 0.90),
            (0.23, 0.33),
            (-0.05, 0.008),
            Material::Plain,
            TRIM,
        );
    }
    b.block(
        v3(half - 0.05, 0.50, 0.0),
        v3(0.09, 0.10, 0.9),
        Material::Plain,
        TRIM,
    );
    b.block(
        v3(half - 0.045, 0.61, 0.0),
        v3(0.09, 0.05, 0.7),
        Material::Plain,
        TRIM,
    );
    b.block(
        v3(half - 0.10, 0.36, 0.0),
        v3(0.12, 0.12, 1.46),
        Material::Plain,
        TRIM,
    );
    b.block(
        v3(-half + 0.10, 0.42, 0.0),
        v3(0.12, 0.16, 1.46),
        Material::Plain,
        TRIM,
    );
    b.block(
        v3(half - 0.0, 0.50, 0.0),
        v3(0.02, 0.10, 0.46),
        Material::Plain,
        LINE,
    );
    b.block(
        v3(-half - 0.005, 0.66, 0.0),
        v3(0.02, 0.10, 0.46),
        Material::Plain,
        LINE,
    );
    b.block(
        v3(0.0, 0.27, 0.0),
        v3(3.6, 0.12, 1.5),
        Material::Plain,
        TRIM,
    );
    b
}

/// 벤치: 앞(앉는 쪽)이 +z. 굽은 무쇠 다리와 팔걸이, 나무 살
fn bench() -> Builder {
    let mut b = Builder::default();
    for x in [-0.78f32, 0.0, 0.78] {
        let path = [
            v3(x, 0.0, 0.26),
            v3(x, 0.40, 0.20),
            v3(x, 0.42, -0.14),
            v3(x, 0.62, -0.23),
            v3(x, 0.92, -0.32),
        ];
        for p in path.windows(2) {
            b.beam(p[0], p[1], 0.055, Material::Metal, IRON);
        }
        b.beam(
            v3(x, 0.42, -0.12),
            v3(x, 0.0, -0.30),
            0.055,
            Material::Metal,
            IRON,
        );
        if x != 0.0 {
            for p in [v3(x, 0.40, 0.20), v3(x, 0.66, 0.20), v3(x, 0.66, -0.24)].windows(2) {
                b.beam(p[0], p[1], 0.05, Material::Metal, IRON);
            }
        }
    }
    for k in 0..5 {
        let z = 0.21 - k as f32 * 0.088;
        b.block(
            v3(0.0, 0.455, z),
            v3(1.8, 0.035, 0.072),
            Material::Wood,
            PLANK,
        );
    }
    for k in 0..4 {
        let t = k as f32 / 3.0;
        let at = v3(0.0, mix(0.58, 0.90, t), mix(-0.185, -0.285, t));
        let turn = Mat4::from_translation(at) * Mat4::from_rotation_x(-0.3);
        let slat = MeshData::cube();
        b.mesh(
            Material::Wood,
            NightLight::None,
            &slat,
            turn * Mat4::from_scale(v3(1.8, 0.082, 0.03)),
            PLANK,
        );
    }
    b
}

fn bin() -> Builder {
    let mut b = Builder::default();
    let green = [0.13, 0.24, 0.19];
    b.tube(Vec3::Y * 0.06, 0.20, 0.80, Material::Metal, TRIM);
    // 세로 살
    for k in 0..16 {
        let a = TAU * k as f32 / 16.0;
        let d = v3(a.cos(), 0.0, a.sin()) * 0.24;
        b.beam(
            d + Vec3::Y * 0.06,
            d * 1.06 + Vec3::Y * 0.80,
            0.045,
            Material::Metal,
            green,
        );
    }
    b.tube(Vec3::Y * 0.0, 0.24, 0.07, Material::Metal, green);
    b.tube(Vec3::Y * 0.78, 0.275, 0.07, Material::Metal, green);
    b.ball(
        Vec3::Y * 0.90,
        v3(0.54, 0.22, 0.54),
        Material::Metal,
        green.map(|c| c * 0.8),
    );
    b
}

/// 도시 가로등: 7m 기둥에서 팔이 +x(차도 쪽)로 뻗고, 납작한 등이 아래를 비춘다. 아래에 작은 보도 등
fn city_lamp() -> Builder {
    let mut b = Builder::default();
    b.tube(Vec3::ZERO, 0.17, 0.10, Material::Metal, GALVANIZED);
    b.tube(Vec3::Y * 0.1, 0.125, 0.75, Material::Metal, GALVANIZED);
    b.tube(Vec3::Y * 0.85, 0.075, 5.6, Material::Metal, GALVANIZED);
    for y in [0.85f32, 2.2, 6.3] {
        b.tube(
            Vec3::Y * y,
            0.105,
            0.07,
            Material::Metal,
            GALVANIZED.map(|c| c * 0.7),
        );
    }
    let arm = [
        v3(0.0, 6.4, 0.0),
        v3(0.18, 6.8, 0.0),
        v3(0.6, 6.98, 0.0),
        v3(1.35, 7.02, 0.0),
    ];
    for p in arm.windows(2) {
        b.beam(p[0], p[1], 0.075, Material::Metal, GALVANIZED);
    }
    b.block(
        v3(1.68, 7.0, 0.0),
        v3(0.80, 0.09, 0.30),
        Material::Metal,
        GALVANIZED,
    );
    b.light(v3(1.70, 6.95, 0.0), v3(0.62, 0.05, 0.24));
    // 보도 쪽 등과 현수막 대
    b.beam(
        v3(0.0, 4.2, 0.0),
        v3(-0.75, 4.35, 0.0),
        0.05,
        Material::Metal,
        GALVANIZED,
    );
    b.ball(
        v3(-0.75, 4.24, 0.0),
        v3(0.34, 0.16, 0.34),
        Material::Metal,
        GALVANIZED,
    );
    b.light(v3(-0.75, 4.18, 0.0), v3(0.22, 0.16, 0.22));
    b
}

/// 횡단보도 신호등 (기둥이 원점, 등이 +z를 본다)
fn signal() -> Builder {
    let mut b = Builder::default();
    b.tube(Vec3::ZERO, 0.13, 0.08, Material::Metal, IRON);
    b.tube(Vec3::Y * 0.08, 0.06, 3.5, Material::Metal, IRON);
    let on = |b: &mut Builder, at: Vec3, size: f32, c: Rgb| {
        let ball = Mat4::from_translation(at) * Mat4::from_scale(v3(size, size, 0.05));
        b.mesh(
            Material::Plain,
            NightLight::None,
            &MeshData::sphere(10, 8),
            ball,
            c,
        );
    };
    let (red, amber, green) = ([0.95, 0.10, 0.07], [0.30, 0.20, 0.03], [0.03, 0.16, 0.07]);
    b.block(
        v3(0.0, 3.35, 0.12),
        v3(0.30, 0.86, 0.18),
        Material::Plain,
        IRON,
    );
    for (k, c) in [red, amber, green].into_iter().enumerate() {
        let y = 3.62 - k as f32 * 0.27;
        on(&mut b, v3(0.0, y, 0.212), 0.2, c);
        b.block(
            v3(0.0, y + 0.12, 0.27),
            v3(0.24, 0.02, 0.13),
            Material::Plain,
            IRON,
        );
    }
    b.block(
        v3(0.14, 2.45, 0.0),
        v3(0.18, 0.44, 0.22),
        Material::Plain,
        IRON,
    );
    on(&mut b, v3(0.14, 2.55, 0.115), 0.14, red);
    on(&mut b, v3(0.14, 2.35, 0.115), 0.14, [0.03, 0.18, 0.08]);
    b.block(
        v3(0.0, 1.05, 0.08),
        v3(0.12, 0.2, 0.08),
        Material::Metal,
        YELLOW,
    );
    b
}

fn hydrant() -> Builder {
    let mut b = Builder::default();
    let red = [0.62, 0.06, 0.04];
    b.tube(Vec3::ZERO, 0.15, 0.06, Material::Metal, red);
    b.tube(Vec3::Y * 0.06, 0.095, 0.46, Material::Metal, red);
    b.tube(Vec3::Y * 0.42, 0.13, 0.05, Material::Metal, red);
    b.ball(Vec3::Y * 0.52, v3(0.21, 0.22, 0.21), Material::Metal, red);
    b.tube(Vec3::Y * 0.60, 0.035, 0.07, Material::Metal, CHROME);
    for s in [-1.0f32, 1.0] {
        b.beam(
            v3(0.0, 0.34, 0.0),
            v3(0.16 * s, 0.34, 0.0),
            0.10,
            Material::Metal,
            red,
        );
        b.beam(
            v3(0.16 * s, 0.34, 0.0),
            v3(0.19 * s, 0.34, 0.0),
            0.12,
            Material::Metal,
            CHROME,
        );
    }
    b
}

fn manhole() -> Builder {
    let mut b = Builder::default();
    let c = [0.16, 0.16, 0.17];
    b.tube(
        Vec3::Y * 0.030,
        0.40,
        0.022,
        Material::Metal,
        c.map(|k| k * 1.5),
    );
    b.tube(Vec3::Y * 0.032, 0.35, 0.024, Material::Metal, c);
    for i in -3i32..=3 {
        let x = i as f32 * 0.09;
        let half = (0.31f32.powi(2) - x * x).sqrt();
        b.block(
            v3(x, 0.058, 0.0),
            v3(0.03, 0.008, half * 2.0),
            Material::Metal,
            c.map(|k| k * 1.6),
        );
    }
    b
}

/// 빗물받이: 길이 방향이 x
fn drain() -> Builder {
    let mut b = Builder::default();
    b.block(
        Vec3::Y * 0.045,
        v3(0.9, 0.02, 0.36),
        Material::Plain,
        [0.02, 0.02, 0.022],
    );
    for i in 0..10 {
        let x = -0.41 + i as f32 * 0.091;
        b.block(
            v3(x, 0.056, 0.0),
            v3(0.045, 0.02, 0.36),
            Material::Metal,
            GALVANIZED,
        );
    }
    for z in [-0.19f32, 0.19] {
        b.block(
            v3(0.0, 0.056, z),
            v3(0.96, 0.024, 0.04),
            Material::Metal,
            GALVANIZED,
        );
    }
    b
}

/// 가로수 둘레: 화강석 테두리 안에 흙과 낮은 풀
fn pit() -> Builder {
    let mut b = Builder::default();
    let k = 0.72;
    let top = [
        v3(-k, 0.062, k),
        v3(k, 0.062, k),
        v3(k, 0.062, -k),
        v3(-k, 0.062, -k),
    ];
    b.quad(Material::Dirt, top, [0.75, 0.62, 0.50]);
    for s in [-1.0f32, 1.0] {
        b.block(
            v3(0.0, 0.06, s * k),
            v3(k * 2.0 + 0.14, 0.12, 0.14),
            Material::Concrete,
            GRANITE,
        );
        b.block(
            v3(s * k, 0.06, 0.0),
            v3(0.14, 0.12, k * 2.0 - 0.14),
            Material::Concrete,
            GRANITE,
        );
    }
    let mut rng = Rng::new(0x7069_7421);
    for i in 0..9 {
        let a = TAU * i as f32 / 9.0;
        let at = v3(a.cos() * 0.52, 0.04, a.sin() * 0.52);
        b.greenery(
            at,
            Vec3::X,
            0.1,
            rng.range(0.16, 0.26),
            i % 4 == 0,
            &mut rng,
        );
    }
    b
}

/// 길 네모의 가장자리를 따라 다른 길과 겹치지 않는 구간들: (시작, 끝)
fn open_runs(lo: f32, hi: f32, mut cuts: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut from = lo;
    for (a, b) in cuts {
        if a > from {
            out.push((from, a.min(hi)));
        }
        from = from.max(b);
    }
    if hi > from {
        out.push((from, hi));
    }
    out.retain(|r| r.1 - r.0 > 0.3);
    out
}

/// 마을 돌길 가장자리: 크기가 조금씩 다른 돌을 한 줄로 심는다
fn edging(map: &WorldMap) -> Builder {
    let mut b = Builder::default();
    let mut rng = Rng::new(0x6564_6765);
    let streets: Vec<Rect> = map.streets.iter().map(|s| s.grow(SIDEWALK)).collect();
    for (i, r) in map.roads.iter().enumerate() {
        let long_x = r.width() > r.depth();
        for side in [-1.0f32, 1.0] {
            let edge = match (long_x, side > 0.0) {
                (true, true) => r.max_z,
                (true, false) => r.min_z,
                (false, true) => r.max_x,
                (false, false) => r.min_x,
            };
            let (lo, hi) = if long_x {
                (r.min_x, r.max_x)
            } else {
                (r.min_z, r.max_z)
            };
            let others = map
                .roads
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, o)| o);
            let cuts = others
                .chain(&streets)
                .filter_map(|o| {
                    let (a, z) = if long_x {
                        ((o.min_z, o.max_z), (o.min_x, o.max_x))
                    } else {
                        ((o.min_x, o.max_x), (o.min_z, o.max_z))
                    };
                    (edge > a.0 - 0.05 && edge < a.1 + 0.05).then_some(z)
                })
                .collect();
            for (from, to) in open_runs(lo, hi, cuts) {
                let mut t = from;
                while t < to - 0.12 {
                    let len = rng.range(0.30, 0.52).min(to - t);
                    let (w, h) = (rng.range(0.17, 0.23), rng.range(0.085, 0.13));
                    let shade = rng.range(0.78, 1.05);
                    let mid = t + len / 2.0;
                    let off = edge + side * rng.range(0.02, 0.06);
                    let (at, size) = if long_x {
                        (v3(mid, h / 2.0, off), v3(len - 0.025, h, w))
                    } else {
                        (v3(off, h / 2.0, mid), v3(w, h, len - 0.025))
                    };
                    b.block(
                        at,
                        size,
                        Material::Concrete,
                        [0.98 * shade, 0.93 * shade, 0.84 * shade],
                    );
                    t += len;
                }
            }
        }
    }
    b
}

/// 집 문 앞길의 길이
pub const PATH: f32 = 2.4;

/// 건물 둘레의 포장된 네모와 문 앞길 (풀이 자라지 않는다)
pub fn paved(b: &Building) -> [Rect; 2] {
    let around = b.footprint.grow(match b.kind {
        BuildingKind::Tower => 3.0,
        BuildingKind::Shop => 0.9,
        BuildingKind::Office => 2.2,
        BuildingKind::House => 0.35,
    });
    let (z, end) = (b.door_z(), b.door_z() + b.door_side.signum() * PATH);
    let path = Rect::new(b.door_x - 0.7, z.min(end), b.door_x + 0.7, z.max(end));
    [around, path]
}

/// 빌딩과 가게 둘레에 깐 돌과 테두리: 건물이 풀밭에 덩그러니 서 있지 않게
fn aprons(map: &WorldMap) -> Builder {
    let mut b = Builder::default();
    for (i, h) in map.buildings.iter().enumerate() {
        let [r, path] = paved(h);
        // 이웃한 것끼리 깜빡이지 않게 높이를 조금씩 다르게
        let y = 0.034 + (i % 5) as f32 * 0.0012;
        let (m, c) = match h.kind {
            BuildingKind::House => (Material::Concrete, [0.80, 0.76, 0.70]),
            _ => (Material::Paving, PAVING),
        };
        let q = [
            v3(r.min_x, y, r.max_z),
            v3(r.max_x, y, r.max_z),
            v3(r.max_x, y, r.min_z),
            v3(r.min_x, y, r.min_z),
        ];
        b.quad(m, q, c);
        if h.kind == BuildingKind::House {
            // 문 앞길: 앞마당을 지나 보도까지
            let (a, z, x) = (path.min_z, path.max_z, h.door_x);
            let q = [
                v3(x - 0.7, y, z),
                v3(x + 0.7, y, z),
                v3(x + 0.7, y, a),
                v3(x - 0.7, y, a),
            ];
            b.quad(Material::Paving, q, PAVING);
            for e in [-0.76f32, 0.76] {
                b.block(
                    v3(x + e, 0.04, (a + z) / 2.0),
                    v3(0.12, 0.08, PATH),
                    Material::Concrete,
                    GRANITE,
                );
            }
            continue;
        }
        let (w, d, c) = (r.width(), r.depth(), r.center());
        for s in [-1.0f32, 1.0] {
            b.block(
                v3(c.x, 0.025, c.z + s * d / 2.0),
                v3(w + 0.14, 0.05, 0.14),
                Material::Concrete,
                GRANITE,
            );
            b.block(
                v3(c.x + s * w / 2.0, 0.025, c.z),
                v3(0.14, 0.05, d),
                Material::Concrete,
                GRANITE,
            );
        }
    }
    b
}

/// 보도블록에 곱하는 색: 따뜻한 회색
pub const PAVING: Rgb = [3.0, 2.95, 2.75];

/// 운동장: 결이 보이게 깎은 잔디, 흰 선, 그물 친 골대, 모서리 깃발 (가운데가 원점)
fn field() -> Builder {
    let mut b = Builder::default();
    let (w, d) = (FIELD.width(), FIELD.depth());
    let (hw, hd) = (w / 2.0, d / 2.0);
    let flat = |b: &mut Builder, x: (f32, f32), z: (f32, f32), y: f32, m: Material, c: Rgb| {
        b.quad(
            m,
            [
                v3(x.0, y, z.1),
                v3(x.1, y, z.1),
                v3(x.1, y, z.0),
                v3(x.0, y, z.0),
            ],
            c,
        );
    };
    let n = 10;
    for i in 0..n {
        let x = -hw + w * i as f32 / n as f32;
        let c = if i % 2 == 0 {
            [0.60, 0.86, 0.46]
        } else {
            [0.76, 1.02, 0.56]
        };
        flat(
            &mut b,
            (x, x + w / n as f32),
            (-hd, hd),
            0.015,
            Material::Grass,
            c,
        );
    }
    let line = 0.06;
    let white = |b: &mut Builder, x: (f32, f32), z: (f32, f32)| {
        flat(
            b,
            (x.0 - line, x.1 + line),
            (z.0 - line, z.1 + line),
            0.024,
            Material::Plain,
            LINE,
        );
    };
    let inset = 0.12;
    let (x1, z1) = (hw - inset, hd - inset);
    for s in [-1.0f32, 1.0] {
        white(&mut b, (-x1, x1), (z1 * s, z1 * s));
        white(&mut b, (x1 * s, x1 * s), (-z1, z1));
        // 골 앞 네모
        let deep = 3.0;
        let (a, c) = (x1 * s, (x1 - deep) * s);
        white(&mut b, (c, c), (-3.4, 3.4));
        for t in [-3.4f32, 3.4] {
            white(&mut b, (a.min(c), a.max(c)), (t, t));
        }
    }
    white(&mut b, (0.0, 0.0), (-z1, z1));
    // 가운데 동그라미와 점
    for i in 0..40 {
        let p = |a: f32, r: f32| v3(a.cos() * r, 0.025, a.sin() * r);
        let (a, c) = (TAU * i as f32 / 40.0, TAU * (i + 1) as f32 / 40.0);
        b.quad(
            Material::Plain,
            [p(a, 1.86), p(c, 1.86), p(c, 1.98), p(a, 1.98)]
                .map(|q| q)
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .try_into()
                .expect("넷"),
            LINE,
        );
        b.tri(
            Material::Plain,
            [v3(0.0, 0.025, 0.0), p(c, 0.13), p(a, 0.13)],
            LINE,
        );
    }
    let g = GOAL_WIDTH / 2.0;
    let post = [0.94, 0.94, 0.94];
    for s in [-1.0f32, 1.0] {
        let x = s * (hw + 0.3);
        let back = x + s * 0.95;
        for z in [-g, g] {
            b.tube(v3(x, 0.0, z), 0.055, 1.55, Material::Metal, post);
            b.beam(
                v3(x, 1.52, z),
                v3(x + s * 0.35, 1.50, z),
                0.05,
                Material::Metal,
                post,
            );
            b.beam(
                v3(x + s * 0.35, 1.50, z),
                v3(back, 0.04, z),
                0.05,
                Material::Metal,
                post,
            );
            b.beam(
                v3(back, 0.04, z),
                v3(x, 0.04, z),
                0.05,
                Material::Metal,
                post,
            );
        }
        b.beam(
            v3(x, 1.52, -g - 0.05),
            v3(x, 1.52, g + 0.05),
            0.11,
            Material::Metal,
            post,
        );
        b.beam(
            v3(back, 0.04, -g),
            v3(back, 0.04, g),
            0.05,
            Material::Metal,
            post,
        );
        // 그물
        let net = [0.80, 0.82, 0.84];
        let top = |z: f32| v3(x + s * 0.35, 1.50, z);
        for i in 0..=20 {
            let z = -g + GOAL_WIDTH * i as f32 / 20.0;
            b.beam(top(z), v3(back, 0.04, z), 0.012, Material::Plain, net);
            b.beam(v3(x, 1.52, z), top(z), 0.012, Material::Plain, net);
        }
        for i in 0..8 {
            let t = i as f32 / 8.0;
            let p = |z: f32| v3(mix(x + s * 0.35, back, t), mix(1.50, 0.04, t), z);
            b.beam(p(-g), p(g), 0.012, Material::Plain, net);
            for z in [-g, g] {
                let y = mix(1.50, 0.04, t);
                b.beam(
                    v3(x, y, z),
                    v3(mix(x + s * 0.35, back, t), y, z),
                    0.012,
                    Material::Plain,
                    net,
                );
            }
        }
        for z in [-hd, hd] {
            let foot = v3(s * hw, 0.0, z);
            b.tube(foot, 0.022, 1.35, Material::Plain, YELLOW);
            let f = |x: f32, y: f32| foot + v3(-s * x, y, 0.0);
            let flag = [f(0.02, 1.33), f(0.34, 1.21), f(0.02, 1.09)];
            b.tri(Material::Plain, flag, [0.90, 0.24, 0.18]);
            b.tri(
                Material::Plain,
                [flag[2], flag[1], flag[0]],
                [0.90, 0.24, 0.18],
            );
        }
    }
    b
}

/// 방의 벽 높이
const ROOM_H: f32 = 3.0;

/// 방의 바닥과 네 벽을 만든다. 남쪽 벽 가운데에 문
fn raise_room((hx, hz): (f32, f32), home: bool, up: &mut impl FnMut(Builder) -> Vec<Part>) -> Room {
    let mut b = Builder::default();
    let mut raised = Vec::new();
    let mut rng = Rng::new(if home { 0x686f_6d65 } else { 0x6f66_6663 });
    let q = |x: f32, z: f32, y: f32| [v3(-x, y, z), v3(x, y, z), v3(x, y, -z), v3(-x, y, -z)];
    let floor = if home {
        [1.75, 1.45, 1.15]
    } else {
        [2.1, 1.85, 1.55]
    };
    b.quad(Material::Wood, q(hx, hz, 0.01), floor);
    let (paper, panel, trim) = if home {
        ([1.0, 0.90, 0.76], [0.96, 0.95, 0.90], [0.93, 0.91, 0.86])
    } else {
        ([0.93, 0.95, 0.97], [0.62, 0.74, 0.80], [0.90, 0.90, 0.90])
    };
    let walls = [
        (Wall::new(v3(0.0, 0.0, -hz), Vec3::Z), hx, 0),
        (Wall::new(v3(-hx, 0.0, 0.0), Vec3::X), hz, 1),
        (Wall::new(v3(hx, 0.0, 0.0), -Vec3::X), hz, 2),
        (Wall::new(v3(0.0, 0.0, hz), -Vec3::Z), hx, 3),
    ];
    let rail = 0.95;
    for (wall, half, side) in walls {
        let mut b = Builder::default();
        let door = side == 3;
        let gap = if door { 1.3 } else { 0.0 };
        // 창 자리
        let spots: Vec<f32> = match (home, side) {
            (true, 0) => vec![-half * 0.52, half * 0.02],
            (true, 1 | 2) => vec![-half * 0.36, half * 0.36],
            (false, 0) => vec![-half * 0.72, -half * 0.42, half * 0.42, half * 0.72],
            (false, 1 | 2) => vec![-half * 0.58, 0.0, half * 0.58],
            _ => Vec::new(),
        };
        let (wide, low, high) = if home {
            (0.75, 1.10, 2.35)
        } else {
            (1.15, 1.05, 2.45)
        };
        let mut holes: Vec<_> = spots
            .iter()
            .map(|x| ((x - wide, x + wide), (low, high)))
            .collect();
        if door {
            holes.push(((-gap, gap), (0.0, 2.35)));
        }
        let all = (-half, half);
        b.wall(
            &wall,
            all,
            (rail, ROOM_H),
            &holes,
            0.14,
            Material::Inner,
            paper,
        );
        b.wall(
            &wall,
            all,
            (0.0, rail),
            &holes,
            0.14,
            Material::Inner,
            panel,
        );
        // 걸레받이, 허리 몰딩, 천장 몰딩
        let runs = if door {
            vec![(-half, -gap - 0.1), (gap + 0.1, half)]
        } else {
            vec![all]
        };
        for u in &runs {
            b.slab(&wall, *u, (0.0, 0.15), (0.0, 0.03), Material::Plain, trim);
            b.slab(
                &wall,
                *u,
                (rail - 0.04, rail + 0.03),
                (0.0, 0.04),
                Material::Plain,
                trim,
            );
            // 아래 널의 네모 테두리
            let n = ((u.1 - u.0) / 0.95).round().max(1.0);
            for i in 0..n as i32 {
                let c = u.0 + (u.1 - u.0) * (i as f32 + 0.5) / n;
                let k = (u.1 - u.0) / n / 2.0 - 0.1;
                b.frame(
                    &wall,
                    (c - k, c + k),
                    (0.25, rail - 0.12),
                    (0.0, 0.018),
                    0.035,
                    (0, 0),
                    trim,
                );
            }
        }
        b.slab(
            &wall,
            all,
            (ROOM_H - 0.12, ROOM_H),
            (0.0, 0.07),
            Material::Plain,
            trim,
        );
        for x in &spots {
            let (u, v) = ((x - wide, x + wide), (low, high));
            // 유리 너머는 얇은 속커튼에 비친 바깥빛
            let p = |a: f32, c: f32| wall.at(a, c, -0.13);
            let pane = [p(u.0, v.0), p(u.1, v.0), p(u.1, v.1), p(u.0, v.1)];
            b.quad(Material::Plain, pane, [0.80, 0.92, 1.0]);
            b.frame(&wall, u, v, (-0.13, -0.06), 0.06, (1, 1), trim);
            b.frame(
                &wall,
                (u.0 - 0.09, u.1 + 0.09),
                (v.0 - 0.09, v.1 + 0.09),
                (0.0, 0.035),
                0.09,
                (0, 0),
                trim,
            );
            b.slab(
                &wall,
                (u.0 - 0.14, u.1 + 0.14),
                (v.0 - 0.07, v.0),
                (0.0, 0.16),
                Material::Plain,
                trim,
            );
            if home {
                curtains(&mut b, &wall, u, v.1 + 0.16, [0.86, 0.52, 0.46]);
                b.tube(
                    wall.at(x - 0.35, low, 0.09),
                    0.06,
                    0.1,
                    Material::Plain,
                    [0.62, 0.30, 0.20],
                );
                b.greenery(
                    wall.at(x - 0.35, low + 0.09, 0.09),
                    wall.r(),
                    0.05,
                    0.16,
                    true,
                    &mut rng,
                );
            } else {
                // 반쯤 걷은 블라인드
                for i in 0..7 {
                    let y = high - 0.05 - i as f32 * 0.075;
                    b.slab(
                        &wall,
                        (u.0 + 0.05, u.1 - 0.05),
                        (y - 0.022, y + 0.022),
                        (-0.055, -0.03),
                        Material::Plain,
                        [0.88, 0.89, 0.88],
                    );
                }
            }
        }
        if door {
            doorway(&mut b, &wall, gap, home);
        }
        decorate(&mut b, &wall, half, side, home, &mut rng);
        let facing = Facing {
            at: wall.at(0.0, 0.0, 0.0),
            out: wall.at(0.0, 0.0, 1.0) - wall.at(0.0, 0.0, 0.0),
        };
        raised.push((up(b), facing));
    }
    if home {
        // 텃밭 화분: 나무 틀
        for slot in 0..terrive_shared::garden::PLOTS {
            planter(&mut b, terrive_shared::garden::planter(slot));
        }
    } else {
        // 책상 구역 카펫: 네모 무늬가 엇갈린 타일
        for cx in [-6.25f32, 6.25] {
            carpet(&mut b, v3(cx, 0.0, -0.5), 3.25, 4.25);
        }
        // 회의 자리 둥근 깔개
        for (r, y, c) in [
            (2.9f32, 0.016, [0.30, 0.40, 0.50]),
            (2.65, 0.019, [0.84, 0.84, 0.80]),
        ] {
            for i in 0..36 {
                let p = |k: i32| {
                    let a = TAU * k as f32 / 36.0;
                    v3(a.cos() * r, y, a.sin() * r * 0.72 - 6.1 + 0.1).max_z(-hz + 0.05)
                };
                b.tri(Material::Plain, [v3(0.0, y, -6.0), p(i + 1), p(i)], c);
            }
        }
    }
    // 출입문 깔개
    let mat = |b: &mut Builder, k: f32, y: f32, c: Rgb| {
        let z = hz - 0.8;
        b.quad(
            Material::Plain,
            [
                v3(-1.1 * k, y, z + 0.6 * k),
                v3(1.1 * k, y, z + 0.6 * k),
                v3(1.1 * k, y, z - 0.6 * k),
                v3(-1.1 * k, y, z - 0.6 * k),
            ],
            c,
        );
    };
    mat(&mut b, 1.0, 0.024, [0.42, 0.13, 0.12]);
    mat(&mut b, 0.86, 0.028, [0.70, 0.30, 0.26]);
    Room {
        floor: up(b),
        walls: raised,
    }
}

/// 양옆으로 걷은 커튼과 봉
fn curtains(b: &mut Builder, wall: &Wall, u: (f32, f32), top: f32, c: Rgb) {
    let foot = 0.32;
    b.beam(
        wall.at(u.0 - 0.38, top, 0.1),
        wall.at(u.1 + 0.38, top, 0.1),
        0.035,
        Material::Wood,
        [0.55, 0.36, 0.22],
    );
    for s in [-1.0f32, 1.0] {
        let edge = if s < 0.0 { u.0 } else { u.1 };
        let (from, to) = (edge - s * 0.12, edge + s * 0.34);
        let n = 14;
        // 주름: 물결 모양 천
        let p = |i: i32, y: f32| {
            let t = i as f32 / n as f32;
            let w = 0.09 + 0.028 * (t * TAU * 3.5).sin();
            wall.at(mix(from, to, t), y, w)
        };
        for i in 0..n {
            let q = [
                p(i, foot),
                p(i + 1, foot),
                p(i + 1, top - 0.02),
                p(i, top - 0.02),
            ];
            let q = if s > 0.0 { q } else { [q[1], q[0], q[3], q[2]] };
            let shade = 0.86 + 0.14 * ((i as f32 / n as f32) * TAU * 3.5).cos();
            b.quad(Material::Plain, q, c.map(|k| k * shade));
        }
    }
}

/// 문틀과 활짝 닫힌 두 짝 문
pub(crate) fn doorway(b: &mut Builder, wall: &Wall, gap: f32, home: bool) {
    let trim = [0.93, 0.91, 0.86];
    let c = if home {
        [1.5, 0.95, 0.60]
    } else {
        [0.36, 0.40, 0.45]
    };
    b.frame(
        wall,
        (-gap - 0.1, gap + 0.1),
        (0.0, 2.45),
        (-0.1, 0.05),
        0.1,
        (0, 0),
        trim,
    );
    for s in [-1.0f32, 1.0] {
        let u = if s < 0.0 { (-gap, -0.01) } else { (0.01, gap) };
        let m = if home {
            Material::Wood
        } else {
            Material::Metal
        };
        b.slab(wall, u, (0.02, 2.35), (-0.13, -0.08), m, c);
        let mid = (u.0 + u.1) / 2.0;
        for v in [(0.25, 0.95), (1.15, 2.1)] {
            if v.0 > 1.0 {
                b.slab(
                    wall,
                    (mid - 0.4, mid + 0.4),
                    v,
                    (-0.08, -0.075),
                    Material::Plain,
                    [0.80, 0.92, 1.0],
                );
            }
            b.frame(
                wall,
                (mid - 0.44, mid + 0.44),
                (v.0 - 0.04, v.1 + 0.04),
                (-0.08, -0.05),
                0.05,
                (0, 0),
                c.map(|k| k * 0.8),
            );
        }
        b.slab(
            wall,
            (s * 0.12 - 0.02, s * 0.12 + 0.02),
            (0.95, 1.25),
            (-0.08, -0.02),
            Material::Metal,
            [0.80, 0.66, 0.34],
        );
    }
}

/// 벽에 거는 것: 액자와 선반(집), 화이트보드·시계·알림판(회사)
fn decorate(b: &mut Builder, wall: &Wall, half: f32, side: usize, home: bool, rng: &mut Rng) {
    let wood = [0.62, 0.42, 0.27];
    let picture = |b: &mut Builder, u: f32, v: f32, w: f32, h: f32, c: [Rgb; 3]| {
        b.slab(
            wall,
            (u - w, u + w),
            (v - h, v + h),
            (0.0, 0.03),
            Material::Wood,
            wood,
        );
        b.slab(
            wall,
            (u - w + 0.05, u + w - 0.05),
            (v - h + 0.05, v + h - 0.05),
            (0.03, 0.034),
            Material::Plain,
            [0.94, 0.92, 0.87],
        );
        // 풍경 그림: 하늘, 언덕, 들
        let inner = (u - w + 0.1, u + w - 0.1);
        let (lo, hi) = (v - h + 0.1, v + h - 0.1);
        let cut = |t: f32| mix(lo, hi, t);
        for (k, s) in [(0, (0.45, 1.0)), (1, (0.22, 0.45)), (2, (0.0, 0.22))] {
            b.slab(
                wall,
                inner,
                (cut(s.0), cut(s.1)),
                (0.034, 0.037),
                Material::Plain,
                c[k],
            );
        }
    };
    let land = [[0.55, 0.78, 0.92], [0.30, 0.52, 0.36], [0.72, 0.68, 0.36]];
    let dusk = [[0.95, 0.62, 0.42], [0.45, 0.30, 0.45], [0.20, 0.26, 0.42]];
    match (home, side) {
        (true, 0) => {
            picture(b, half * 0.42, 1.85, 0.34, 0.27, land);
            picture(b, half * 0.42 + 0.62, 1.95, 0.2, 0.26, dusk);
            // 선반과 작은 책, 화분
            let u = half * 0.80;
            b.slab(
                wall,
                (u - 0.62, u + 0.62),
                (1.62, 1.66),
                (0.0, 0.2),
                Material::Wood,
                wood,
            );
            for s in [-0.45f32, 0.45] {
                b.beam(
                    wall.at(u + s, 1.45, 0.01),
                    wall.at(u + s, 1.61, 0.15),
                    0.03,
                    Material::Metal,
                    IRON,
                );
            }
            for i in 0..6 {
                let x = u - 0.5 + i as f32 * 0.062;
                let tall = rng.range(0.18, 0.25);
                let hue = [[0.62, 0.20, 0.18], [0.18, 0.32, 0.52], [0.78, 0.62, 0.26]][i % 3];
                b.slab(
                    wall,
                    (x, x + 0.052),
                    (1.66, 1.66 + tall),
                    (0.03, 0.17),
                    Material::Plain,
                    hue,
                );
            }
            let pot = wall.at(u + 0.32, 1.66, 0.1);
            b.tube(pot, 0.06, 0.1, Material::Plain, [0.90, 0.88, 0.82]);
            b.greenery(pot + Vec3::Y * 0.08, wall.r(), 0.06, 0.18, false, rng);
        }
        (true, 2) => picture(b, 0.0, 1.85, 0.40, 0.30, dusk),
        (true, 3) => {
            picture(b, -half * 0.62, 1.80, 0.42, 0.32, land);
            // 옷걸이
            let u = half * 0.55;
            b.slab(
                wall,
                (u - 0.55, u + 0.55),
                (1.72, 1.82),
                (0.0, 0.03),
                Material::Wood,
                wood,
            );
            for i in 0..4 {
                let x = u - 0.4 + i as f32 * 0.27;
                b.beam(
                    wall.at(x, 1.76, 0.03),
                    wall.at(x, 1.80, 0.11),
                    0.03,
                    Material::Metal,
                    [0.80, 0.66, 0.34],
                );
            }
        }
        (false, 0) => {
            // 큰 화면과 화이트보드
            b.slab(
                wall,
                (-1.35, 1.35),
                (1.25, 2.55),
                (0.0, 0.05),
                Material::Plain,
                TRIM,
            );
            b.slab(
                wall,
                (-1.28, 1.28),
                (1.32, 2.48),
                (0.05, 0.054),
                Material::Plain,
                [0.10, 0.22, 0.34],
            );
            for i in 0..6 {
                let x = -1.0 + i as f32 * 0.26;
                let tall = [0.22, 0.36, 0.30, 0.52, 0.62, 0.78][i];
                b.slab(
                    wall,
                    (x, x + 0.17),
                    (1.45, 1.45 + tall),
                    (0.054, 0.057),
                    Material::Plain,
                    [0.35, 0.76, 0.85],
                );
            }
            for i in 0..4 {
                let y = 2.25 - i as f32 * 0.16;
                b.slab(
                    wall,
                    (0.62, rng.range(0.9, 1.18)),
                    (y, y + 0.05),
                    (0.054, 0.057),
                    Material::Plain,
                    [0.80, 0.88, 0.92],
                );
            }
        }
        (false, 1) => {
            for u in [-half * 0.29, half * 0.29] {
                b.slab(
                    wall,
                    (u - 0.62, u + 0.62),
                    (1.2, 2.1),
                    (0.0, 0.03),
                    Material::Wood,
                    wood,
                );
                b.slab(
                    wall,
                    (u - 0.57, u + 0.57),
                    (1.25, 2.05),
                    (0.03, 0.034),
                    Material::Plain,
                    [0.72, 0.54, 0.36],
                );
                for i in 0..9 {
                    let x = u - 0.45 + (i % 5) as f32 * 0.21 + rng.range(-0.03, 0.03);
                    let y = 1.38 + (i / 5) as f32 * 0.32 + rng.range(-0.03, 0.03);
                    let c = [
                        [0.98, 0.90, 0.50],
                        [0.94, 0.94, 0.92],
                        [0.62, 0.84, 0.92],
                        [0.95, 0.68, 0.66],
                    ][i % 4];
                    b.slab(
                        wall,
                        (x - 0.07, x + 0.07),
                        (y, y + 0.18),
                        (0.034, 0.038),
                        Material::Plain,
                        c,
                    );
                }
            }
        }
        (false, 2) => {
            // 벽시계와 포스터
            let disc = crate::street_furniture::cylinder(28);
            let at = wall.at(half * 0.29, 2.2, 0.03);
            let turn = Mat4::from_translation(at) * Mat4::from_rotation_z(FRAC_PI_2);
            b.mesh(
                Material::Metal,
                NightLight::None,
                &disc,
                turn * Mat4::from_scale(v3(0.56, 0.05, 0.56)),
                IRON,
            );
            b.mesh(
                Material::Plain,
                NightLight::None,
                &disc,
                turn * Mat4::from_scale(v3(0.49, 0.062, 0.49)),
                LINE,
            );
            let hub = wall.at(half * 0.29, 2.2, 0.066);
            b.beam(hub, hub + Vec3::Y * 0.18, 0.018, Material::Plain, TRIM);
            b.beam(
                hub,
                hub + wall.r() * 0.12 + Vec3::Y * 0.05,
                0.022,
                Material::Plain,
                TRIM,
            );
            picture(b, -half * 0.29, 1.75, 0.32, 0.42, land);
        }
        _ => {}
    }
}

/// 텃밭 화분: 널을 쌓은 나무 틀
fn planter(b: &mut Builder, at: Vec3) {
    use terrive_shared::garden::{PLANTER_DEPTH, PLANTER_WIDTH};
    let (w, d, h) = (PLANTER_WIDTH, PLANTER_DEPTH, crate::garden::PLANTER_TOP);
    let c = [1.7, 1.15, 0.72];
    b.block(
        at + Vec3::Y * (h / 2.0 - 0.02),
        v3(w - 0.08, h - 0.04, d - 0.08),
        Material::Wood,
        c.map(|k| k * 0.5),
    );
    let n = 3;
    for i in 0..n {
        let y = h * (i as f32 + 0.5) / n as f32;
        let tall = h / n as f32 - 0.012;
        for s in [-1.0f32, 1.0] {
            b.block(
                at + v3(0.0, y, s * (d / 2.0 - 0.02)),
                v3(w, tall, 0.04),
                Material::Wood,
                c,
            );
            b.block(
                at + v3(s * (w / 2.0 - 0.02), y, 0.0),
                v3(0.04, tall, d - 0.08),
                Material::Wood,
                c,
            );
        }
    }
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let p = v3(x * (w / 2.0 - 0.02), h / 2.0 + 0.015, z * (d / 2.0 - 0.02));
        b.block(
            at + p,
            v3(0.075, h + 0.03, 0.075),
            Material::Wood,
            c.map(|k| k * 0.8),
        );
    }
}

/// 사무실 카펫 타일
fn carpet(b: &mut Builder, c: Vec3, hx: f32, hz: f32) {
    let edge = [0.26, 0.34, 0.44];
    let flat = |b: &mut Builder, x: (f32, f32), z: (f32, f32), y: f32, k: Rgb| {
        b.quad(
            Material::Plain,
            [
                v3(x.0, y, z.1),
                v3(x.1, y, z.1),
                v3(x.1, y, z.0),
                v3(x.0, y, z.0),
            ]
            .map(|p| p + c),
            k,
        );
    };
    flat(b, (-hx, hx), (-hz, hz), 0.016, edge);
    let k = 0.12;
    let (nx, nz) = (6, 8);
    let (tx, tz) = ((hx - k) * 2.0 / nx as f32, (hz - k) * 2.0 / nz as f32);
    for i in 0..nx {
        for j in 0..nz {
            let (x, z) = (-hx + k + i as f32 * tx, -hz + k + j as f32 * tz);
            let tone = [[0.50, 0.60, 0.70], [0.45, 0.55, 0.66], [0.55, 0.64, 0.72]]
                [(i * 2 + j * 3) as usize % 3];
            flat(b, (x, x + tx), (z, z + tz), 0.02, tone);
        }
    }
}

trait MaxZ {
    fn max_z(self, z: f32) -> Self;
}

impl MaxZ for Vec3 {
    /// 벽을 넘지 않게
    fn max_z(self, z: f32) -> Self {
        Vec3::new(self.x, self.y, self.z.max(z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 차가 부딪히는 상자를 채우고, 앞뒤 대칭이 아니며, 정점이 지나치지 않다
    #[test]
    fn cars_fill_their_boxes() {
        for c in 0..CAR_PAINT.len() {
            for fine in [true, false] {
                let (lo, hi, n) = car(c, fine).extent();
                assert!((hi.x - lo.x - CAR_LENGTH).abs() < 0.15, "{lo:?} {hi:?}");
                assert!(hi.z < CAR_WIDTH / 2.0 + 0.2 && lo.z > -CAR_WIDTH / 2.0 - 0.2);
                assert!(hi.y > 1.35 && hi.y < 1.6 && lo.y > -0.02, "{hi:?}");
                assert!(n < if fine { 14_000 } else { 2_500 }, "{n}");
            }
        }
    }

    /// 길 가장자리 돌은 길 위에 놓이지 않는다
    #[test]
    fn edging_keeps_the_roads_clear() {
        assert_eq!(
            open_runs(0.0, 10.0, vec![(4.0, 6.0)]),
            [(0.0, 4.0), (6.0, 10.0)]
        );
        assert_eq!(open_runs(0.0, 10.0, vec![(-1.0, 6.0), (2.0, 11.0)]), []);
        let map = WorldMap::shared();
        let (lo, hi, n) = edging(&map).extent();
        assert!(n > 1000 && lo.y >= 0.0 && hi.y < 0.2);
    }
}
