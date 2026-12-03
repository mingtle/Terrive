//! 도시: 가운데 마을을 둘러싼 약 1km 네모 땅. 바둑판 길 위에 동네(구역)마다 다른 건물이 선다.
//!
//! - 마을 광장: 가운데 (원래 마을, ±64m)
//! - 도심: 북쪽, 높은 빌딩
//! - 상가 거리: 마을 바로 둘레, 가게와 낮은 사무실
//! - 주택가: 나머지, 뒷마당이 있는 집
//! - 호수 공원: 서쪽, 큰 호수와 숲
//! - 해변: 남쪽 끝, 모래밭과 바다
//!
//! 시드로 정해지는 값만 쓰므로 서버와 클라이언트가 똑같은 도시를 만든다.

use terrive_math::Vec3;

#[cfg(test)]
use crate::WORLD_HALF;
use crate::map::{Building, BuildingKind, Rect};

/// 바둑판 길이 지나는 자리 (x와 z 같이 쓴다). 0은 마을 밖에서만 이어진다.
pub const GRID: [f32; 11] = [
    -448.0, -352.0, -256.0, -160.0, -64.0, 0.0, 64.0, 160.0, 256.0, 352.0, 448.0,
];
/// 마을(원래 지도)이 차지하는 반 너비: 이 안은 도시 길이 지나지 않는다
pub const VILLAGE_HALF: f32 = 64.0;
/// 큰길(가운데 십자, 마을 둘레)과 보통 길의 차도 폭
const AVENUE_WIDTH: f32 = 12.0;
const STREET_WIDTH: f32 = 9.0;
/// 차도 양옆 보도 폭
pub const SIDEWALK: f32 = 3.0;
/// 해변 길 (z), 모래밭과 바다가 시작하는 곳
pub const SHORE_ROAD_Z: f32 = 395.0;
pub const BEACH_Z: f32 = 404.0;
pub const SEA_Z: f32 = 432.0;
/// 호수 공원 (서쪽): 이 안은 길이 지나지 않는다
pub const PARK: Rect = Rect::new(-448.0, -256.0, -256.0, 256.0);
pub const LAKE_CENTER: Vec3 = Vec3::new(-352.0, 0.0, 10.0);
pub const LAKE_RADIUS: f32 = 52.0;

/// 동네 이름 (화면 위 지역 이름, 지도)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum District {
    Village,
    Downtown,
    Market,
    Residential,
    Park,
    Beach,
}

impl District {
    pub fn name(self) -> &'static str {
        match self {
            District::Village => "마을 광장",
            District::Downtown => "도심",
            District::Market => "상가 거리",
            District::Residential => "주택가",
            District::Park => "호수 공원",
            District::Beach => "해변",
        }
    }
}

/// 이 자리가 어느 동네인지
pub fn district_at(x: f32, z: f32) -> District {
    if x.abs() < VILLAGE_HALF && z.abs() < VILLAGE_HALF {
        District::Village
    } else if z > SHORE_ROAD_Z {
        District::Beach
    } else if PARK.contains(x, z) {
        District::Park
    } else if z < -VILLAGE_HALF && x.abs() < 256.0 {
        District::Downtown
    } else if x.abs() < 160.0 && z.abs() < 160.0 {
        District::Market
    } else {
        District::Residential
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct City {
    /// 차도 (아스팔트). 보도는 차도를 SIDEWALK만큼 넓힌 곳.
    pub streets: Vec<Rect>,
    pub buildings: Vec<Building>,
    pub lamps: Vec<Vec3>,
    /// 가로수 (큰길 보도)
    pub street_trees: Vec<Vec3>,
}

/// 정해진 수로 0..1 값 (자리마다 같은 값)
fn hash(a: i32, b: i32, k: u32) -> f32 {
    let mut h = (a as u32).wrapping_mul(0x9E37_79B1)
        ^ (b as u32).wrapping_mul(0x85EB_CA77)
        ^ k.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0xff_ffff) as f32 / 16_777_215.0
}

fn width_of(line: f32) -> f32 {
    if line == 0.0 || line.abs() == VILLAGE_HALF {
        AVENUE_WIDTH
    } else {
        STREET_WIDTH
    }
}

/// 길 조각이 마을이나 공원 안을 지나는지 (그런 조각은 놓지 않는다)
fn skipped(segment: Rect) -> bool {
    let c = segment.center();
    let inside = |r: Rect| {
        c.x > r.min_x + 1.0 && c.x < r.max_x - 1.0 && c.z > r.min_z + 1.0 && c.z < r.max_z - 1.0
    };
    inside(Rect::new(
        -VILLAGE_HALF,
        -VILLAGE_HALF,
        VILLAGE_HALF,
        VILLAGE_HALF,
    )) || inside(PARK)
}

const SHOP_SIGNS: [&str; 10] = [
    "빵집",
    "꽃집",
    "서점",
    "카페",
    "편의점",
    "옷가게",
    "분식집",
    "문구점",
    "약국",
    "과일가게",
];

pub fn build() -> City {
    let mut city = City::default();
    // z 방향으로 이어지는 길(세로선 x = 상수)의 마디: 바둑판 + 해변 길
    let mut zs: Vec<f32> = GRID.to_vec();
    zs.pop(); // 448 대신 해변 길에서 끝난다
    zs.push(SHORE_ROAD_Z);
    let xs = GRID.to_vec();

    // 세로 길 (x 고정)
    for &x in &xs {
        let w = width_of(x);
        for pair in zs.windows(2) {
            let seg = Rect::new(x - w / 2.0, pair[0], x + w / 2.0, pair[1]);
            if !skipped(seg) {
                city.streets.push(seg);
            }
        }
    }
    // 가로 길 (z 고정)
    for &z in &zs {
        let w = if z == SHORE_ROAD_Z {
            AVENUE_WIDTH
        } else {
            width_of(z)
        };
        for pair in xs.windows(2) {
            let seg = Rect::new(pair[0], z - w / 2.0, pair[1], z + w / 2.0);
            if !skipped(seg) {
                city.streets.push(seg);
            }
        }
    }

    // 블록마다 건물
    for (i, pair_x) in xs.windows(2).enumerate() {
        for (j, pair_z) in zs.windows(2).enumerate() {
            let (x0, x1) = (pair_x[0], pair_x[1]);
            let (z0, z1) = (pair_z[0], pair_z[1]);
            let inner = Rect::new(
                x0 + width_of(x0) / 2.0 + SIDEWALK,
                z0 + width_of(z0) / 2.0 + SIDEWALK,
                x1 - width_of(x1) / 2.0 - SIDEWALK,
                z1 - if z1 == SHORE_ROAD_Z {
                    AVENUE_WIDTH
                } else {
                    width_of(z1)
                } / 2.0
                    - SIDEWALK,
            );
            let c = inner.center();
            match district_at(c.x, c.z) {
                District::Village | District::Park | District::Beach => {}
                District::Downtown => towers(&mut city, inner, i as i32, j as i32),
                District::Market => market(&mut city, inner, i as i32, j as i32),
                District::Residential => houses(&mut city, inner, i as i32, j as i32),
            }
        }
    }

    // 가로등: 길 한쪽 보도에 일정 간격으로 (길마다 번갈아)
    for (k, s) in city.streets.iter().enumerate() {
        let along_x = s.width() > s.depth();
        let len = if along_x { s.width() } else { s.depth() };
        let n = (len / 32.0).floor() as i32;
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        for t in 1..n.max(1) {
            let f = t as f32 / n as f32;
            let p = if along_x {
                Vec3::new(
                    s.min_x + len * f,
                    0.0,
                    if side > 0.0 { s.max_z } else { s.min_z } + side * 0.7,
                )
            } else {
                Vec3::new(
                    if side > 0.0 { s.max_x } else { s.min_x } + side * 0.7,
                    0.0,
                    s.min_z + len * f,
                )
            };
            city.lamps.push(p);
        }
    }
    // 가로수: 큰길(가운데 십자) 양쪽 보도, 14m마다
    for s in &city.streets {
        let along_x = s.width() > s.depth();
        let main = if along_x {
            s.center().z == 0.0
        } else {
            s.center().x == 0.0
        };
        if !main {
            continue;
        }
        let len = if along_x { s.width() } else { s.depth() };
        let n = (len / 14.0).floor() as i32;
        for t in 1..n {
            let f = (t as f32 + 0.5) / n as f32;
            for side in [-1.0f32, 1.0] {
                let p = if along_x {
                    let edge = if side > 0.0 { s.max_z } else { s.min_z };
                    Vec3::new(s.min_x + len * f, 0.0, edge + side * (SIDEWALK - 0.9))
                } else {
                    let edge = if side > 0.0 { s.max_x } else { s.min_x };
                    Vec3::new(edge + side * (SIDEWALK - 0.9), 0.0, s.min_z + len * f)
                };
                city.street_trees.push(p);
            }
        }
    }
    // 가로등과 가로수가 겹치지 않게
    let lamps = city.lamps.clone();
    city.street_trees.retain(|t| {
        !lamps
            .iter()
            .any(|l| (l.x - t.x).abs() < 2.5 && (l.z - t.z).abs() < 2.5)
    });
    // 길이 만나는 곳(교차로) 위의 가로등·가로수는 뺀다
    let streets = city.streets.clone();
    let on_street = |p: &Vec3| streets.iter().any(|s| s.grow(0.3).contains(p.x, p.z));
    city.lamps.retain(|p| !on_street(p));
    city.street_trees.retain(|p| !on_street(p));
    city
}

/// 도심 블록: 네 귀퉁이에 높은 빌딩 (가운데에 가까울수록 높다)
fn towers(city: &mut City, b: Rect, i: i32, j: i32) {
    let (hw, hd) = (b.width() / 2.0, b.depth() / 2.0);
    for (qx, qz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let k = (qx + qz * 2) as u32;
        let r = hash(i, j, k);
        let x0 = b.min_x + qx as f32 * hw;
        let z0 = b.min_z + qz as f32 * hd;
        let margin = 3.0 + r * 4.0;
        let fp = Rect::new(x0 + margin, z0 + margin, x0 + hw - margin, z0 + hd - margin);
        if fp.width() < 10.0 || fp.depth() < 10.0 {
            continue;
        }
        let c = fp.center();
        let central = 1.0
            - ((c.x.abs() / 260.0).min(1.0) * 0.6 + ((c.z + 200.0).abs() / 260.0).min(1.0) * 0.4);
        let height = 16.0 + central * 70.0 * (0.5 + 0.5 * hash(i, j, k + 10)) + r * 12.0;
        let door_side = if qz == 0 { -1.0 } else { 1.0 };
        city.buildings.push(Building {
            kind: BuildingKind::Tower,
            footprint: fp,
            height: (height / 3.6).round() * 3.6,
            door_side,
            door_x: c.x,
            color: (hash(i, j, k + 20) * 6.0) as u8,
            interior: None,
            sign: None,
        });
    }
}

/// 상가 블록: 길 쪽으로 가게가 줄지어 있고, 가운데에 낮은 사무실
fn market(city: &mut City, b: Rect, i: i32, j: i32) {
    let shop_w = 11.0;
    let shop_d = 8.0;
    let n = ((b.width() - 2.0) / (shop_w + 1.5)).floor() as i32;
    let step = (b.width() - 2.0) / n as f32;
    for row in [-1.0f32, 1.0] {
        for t in 0..n {
            let x = b.min_x + 1.0 + (t as f32 + 0.5) * step;
            let z = if row < 0.0 {
                b.min_z + 1.0 + shop_d / 2.0
            } else {
                b.max_z - 1.0 - shop_d / 2.0
            };
            let k = (t as u32) * 2 + (row > 0.0) as u32;
            let sign = SHOP_SIGNS
                [(hash(i, j, k + 40) * SHOP_SIGNS.len() as f32) as usize % SHOP_SIGNS.len()];
            city.buildings.push(Building {
                kind: BuildingKind::Shop,
                footprint: Rect::centered(x, z, shop_w, shop_d),
                height: 4.0 + (hash(i, j, k + 50) * 2.0).floor() * 0.5,
                door_side: row,
                door_x: x,
                color: (hash(i, j, k + 60) * 5.0) as u8,
                interior: None,
                sign: Some(sign),
            });
        }
    }
    // 가운데 사무실 (블록이 넉넉할 때)
    let mid = Rect::new(
        b.min_x + 8.0,
        b.min_z + shop_d + 9.0,
        b.max_x - 8.0,
        b.max_z - shop_d - 9.0,
    );
    if mid.width() > 14.0 && mid.depth() > 12.0 {
        let fp = Rect::centered(
            mid.center().x,
            mid.center().z,
            mid.width().min(40.0),
            mid.depth().min(26.0),
        );
        city.buildings.push(Building {
            kind: BuildingKind::Tower,
            footprint: fp,
            height: 10.8 + (hash(i, j, 90) * 4.0).floor() * 3.6,
            door_side: 1.0,
            door_x: fp.center().x,
            color: (hash(i, j, 91) * 6.0) as u8,
            interior: None,
            sign: None,
        });
    }
}

/// 주택 블록: 앞뒤 두 줄로 집이 서고, 집마다 뒷마당 (블록 가운데 쪽)
fn houses(city: &mut City, b: Rect, i: i32, j: i32) {
    let w = 9.0;
    let d = 7.0;
    let front = 3.0;
    let gap = 4.5;
    let n = ((b.width() - 2.0) / (w + gap)).floor() as i32;
    if n < 1 {
        return;
    }
    let step = (b.width() - 2.0) / n as f32;
    // 블록이 얕으면 (해변 길 앞) 한 줄만: 두 줄이면 뒷마당이 맞닿는다
    let rows: &[f32] = if b.depth() >= 2.0 * (front + d + crate::map::YARD_DEPTH) + 2.0 {
        &[-1.0, 1.0]
    } else {
        &[-1.0]
    };
    for &row in rows {
        for t in 0..n {
            let k = (t as u32) * 2 + (row > 0.0) as u32;
            // 군데군데 빈 땅 (나무와 풀밭)
            if hash(i, j, k + 100) < 0.12 {
                continue;
            }
            let x = b.min_x + 1.0 + (t as f32 + 0.5) * step;
            let z = if row < 0.0 {
                b.min_z + front + d / 2.0
            } else {
                b.max_z - front - d / 2.0
            };
            let ww = w - hash(i, j, k + 110).round();
            city.buildings.push(Building {
                kind: BuildingKind::House,
                footprint: Rect::centered(x, z, ww, d),
                height: 4.0 + (hash(i, j, k + 120) * 2.0).floor() * 0.5,
                door_side: row,
                door_x: x,
                color: (hash(i, j, k + 130) * 5.0) as u8,
                interior: None,
                sign: None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.min_x < b.max_x && b.min_x < a.max_x && a.min_z < b.max_z && b.min_z < a.max_z
    }

    #[test]
    fn city_is_big_and_orderly() {
        let city = build();
        assert!(city.streets.len() > 100, "길 {}", city.streets.len());
        assert!(city.buildings.len() > 300, "건물 {}", city.buildings.len());
        for b in &city.buildings {
            // 건물은 길·보도와 겹치지 않고, 마을·공원·해변 밖에 있다
            for s in &city.streets {
                assert!(!overlaps(b.footprint, s.grow(SIDEWALK)), "{b:?} / {s:?}");
            }
            let c = b.footprint.center();
            assert!(!matches!(
                district_at(c.x, c.z),
                District::Village | District::Park | District::Beach
            ));
            assert!(c.x.abs() < WORLD_HALF - 5.0 && c.z.abs() < WORLD_HALF - 5.0);
        }
        // 건물끼리 겹치지 않는다
        for (a, x) in city.buildings.iter().enumerate() {
            for y in &city.buildings[a + 1..] {
                assert!(!overlaps(x.footprint, y.footprint), "{x:?} / {y:?}");
            }
        }
        // 길은 마을과 공원을 지나지 않는다
        for s in &city.streets {
            let c = s.center();
            assert!(!PARK.grow(-8.0).contains(c.x, c.z), "{s:?}");
            assert!(!overlaps(*s, Rect::new(-57.0, -57.0, 57.0, 57.0)));
        }
    }

    #[test]
    fn districts() {
        assert_eq!(district_at(0.0, 0.0), District::Village);
        assert_eq!(district_at(0.0, -300.0), District::Downtown);
        assert_eq!(district_at(LAKE_CENTER.x, LAKE_CENTER.z), District::Park);
        assert_eq!(district_at(0.0, 420.0), District::Beach);
        assert_eq!(district_at(300.0, 300.0), District::Residential);
        assert_eq!(district_at(100.0, 100.0), District::Market);
    }
}
