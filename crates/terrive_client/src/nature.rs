//! 땅과 자연의 디테일: 풀 포기, 덤불, 디딤돌, 뒷마당 울타리.
//!
//! 모두 화면에만 있는 장식이라 클라이언트가 고정된 시드로 만든다 (울타리 충돌은 공용 지도에 있다).
//! 길·건물·연못·운동장·가판대·가로등은 피해서 놓는다.

use std::f32::consts::{FRAC_PI_2, TAU};

use terrive_core::Rng;
use terrive_core::ecs::World;
use terrive_math::{Mat4, Vec3};
use terrive_shared::WORLD_HALF;
use terrive_shared::city::{LAKE_CENTER, LAKE_RADIUS, SHORE_ROAD_Z, SIDEWALK};
use terrive_shared::components::{InZone, Transform};
use terrive_shared::map::{BuildingKind, FISHING_STALL, OUTDOOR, Rect, SEED_STALL, WorldMap};
use terrive_shared::play::{FIELD, POND_CENTER, POND_RADIUS};

use crate::components::{Model, Part};
use crate::models::{Asset, Models};

const SEED: u64 = 0x6e61_7475_7265;

/// 풀 무더기 수와 무더기마다 포기 수
const GRASS_CLUMPS: usize = 4200;
const TUFTS_PER_CLUMP: (usize, usize) = (3, 8);
/// 들판 여기저기 덤불 무리
const WILD_BUSHES: usize = 500;

/// 장식을 놓을 수 없는 곳
struct Ground {
    blocked: Vec<Rect>,
    roads: Vec<Rect>,
}

impl Ground {
    fn new(map: &WorldMap) -> Self {
        let mut blocked: Vec<Rect> = map
            .buildings
            .iter()
            .map(|b| b.footprint.grow(0.4))
            .collect();
        blocked.push(FIELD.grow(0.6));
        blocked.push(Rect::centered(FISHING_STALL.x, FISHING_STALL.z, 3.0, 2.4));
        blocked.push(Rect::centered(SEED_STALL.x, SEED_STALL.z, 3.0, 2.4));
        blocked.extend(map.lamps.iter().map(|p| Rect::centered(p.x, p.z, 0.8, 0.8)));
        blocked.extend(map.fences.iter().map(|f| f.collider().grow(0.15)));
        // 해변 길 남쪽은 모래밭과 바다
        blocked.push(Rect::new(
            -WORLD_HALF,
            SHORE_ROAD_Z - 6.0,
            WORLD_HALF,
            WORLD_HALF,
        ));
        Self {
            blocked,
            // 차도와 보도
            roads: map
                .roads
                .iter()
                .copied()
                .chain(map.streets.iter().map(|s| s.grow(SIDEWALK)))
                // 건물 둘레 돌바닥과 문 앞길
                .chain(map.buildings.iter().flat_map(crate::props::paved))
                .collect(),
        }
    }

    /// 이 점에 풀이나 덤불이 자랄 수 있는지. `margin`만큼 길에서 떨어져야 한다.
    fn open(&self, x: f32, z: f32, margin: f32) -> bool {
        let edge = WORLD_HALF - 1.0;
        if x.abs() > edge || z.abs() > edge {
            return false;
        }
        let dx = x - POND_CENTER.x;
        let dz = z - POND_CENTER.z;
        if dx * dx + dz * dz < (POND_RADIUS + 1.4).powi(2) {
            return false;
        }
        let dx = x - LAKE_CENTER.x;
        let dz = z - LAKE_CENTER.z;
        if dx * dx + dz * dz < (LAKE_RADIUS + 4.0).powi(2) {
            return false;
        }
        !self.roads.iter().any(|r| r.grow(margin).contains(x, z))
            && !self.blocked.iter().any(|r| r.contains(x, z))
    }
}

/// 모델 조각을 크기·방향을 바꿔 놓는다
fn placed(asset: &Asset, scale: f32) -> Option<Vec<Part>> {
    let mut parts = asset.parts()?;
    if (scale - 1.0).abs() > 1e-3 {
        let s = Mat4::from_scale(Vec3::splat(scale));
        for p in &mut parts {
            p.local = s * p.local;
        }
    }
    Some(parts)
}

fn spawn(world: &mut World, position: Vec3, yaw: f32, parts: Vec<Part>) {
    let range = crate::components::ViewRange(crate::components::view_range(&parts));
    world.spawn_with((
        Transform::at(position).with_yaw(yaw),
        Model { parts },
        InZone(OUTDOOR),
        range,
    ));
}

/// 지도에 맞춰 자연 장식을 놓는다. 모델이 없으면 아무것도 놓지 않는다.
pub fn spawn_all(world: &mut World, map: &WorldMap) {
    let Some(models) = world.try_resource::<Models>().cloned() else {
        return;
    };
    let ground = Ground::new(map);
    let mut rng = Rng::new(SEED);
    let mut items: Vec<(Vec3, f32, Vec<Part>)> = Vec::new();

    grass(&ground, &models, &mut rng, &mut items);
    wall_bushes(map, &ground, &models, &mut rng, &mut items);
    wild_bushes(&ground, &models, &mut rng, &mut items);
    stepping_stones(map, &models, &mut rng, &mut items);
    fences(map, &models, &mut items);

    world.insert_resource(Meadow::new(&ground, map));

    for (position, yaw, parts) in items {
        spawn(world, position, yaw, parts);
    }
}

/// 풀밭 색: 짙은 풀, 밝은 풀, 마른 풀 (군데군데 섞인다)
const BLADE_GREENS: [[f32; 3]; 3] = [[0.16, 0.30, 0.06], [0.24, 0.38, 0.08], [0.34, 0.38, 0.13]];
const WILDFLOWERS: [[f32; 3]; 4] = [
    [0.95, 0.95, 0.90],
    [0.98, 0.80, 0.18],
    [0.85, 0.45, 0.65],
    [0.55, 0.50, 0.95],
];

fn blade_part(mesh: terrive_render::MeshId, color: [f32; 3], scale: f32) -> Part {
    Part {
        mesh,
        local: Mat4::from_scale(Vec3::new(1.0, scale, 1.0)),
        color,
        outline: false,
        night: Default::default(),
        surface: terrive_render::Surface::Foliage,
        material: terrive_render::Material::Blades,
    }
}

/// 촘촘한 풀밭: 잔디를 2m 조각으로 덮고 (길가·건물 둘레는 비움), 들꽃이 무리 지어 핀다.
/// 도시 전체에 수십만 조각이 들어가므로 엔티티로 만들지 않고, 칸마다 자랄 수 있는지만 기억해
/// 매 프레임 카메라 둘레(풀잎이 보이는 거리)만 그린다. 칸마다 모양은 칸 번호로 정해져 늘 같다.
pub struct Meadow {
    /// 칸마다 풀이 자라는지 (n × n)
    open: Vec<bool>,
    n: i32,
    /// 풀잎이 보이는 거리 배율 (화질 설정)
    pub reach: f32,
}

/// 칸 번호로 정하는 0..1 값
fn cell_hash(i: i32, j: i32, k: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x8da6_b343)
        ^ (j as u32).wrapping_mul(0xd816_3841)
        ^ k.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0
}

impl Meadow {
    fn new(ground: &Ground, map: &WorldMap) -> Self {
        use crate::vegetation::PATCH;
        let n = (WORLD_HALF * 2.0 / PATCH) as i32;
        let mut open = vec![true; (n * n) as usize];
        let h = PATCH * 0.5;
        let center = |i: i32| -WORLD_HALF + (i as f32 + 0.5) * PATCH;
        let index = |v: f32| (v + WORLD_HALF) / PATCH - 0.5;
        let block = |open: &mut Vec<bool>, r: Rect| {
            let r = r.grow(h);
            let i0 = index(r.min_x).ceil().max(0.0) as i32;
            let i1 = index(r.max_x).floor().min((n - 1) as f32) as i32;
            let j0 = index(r.min_z).ceil().max(0.0) as i32;
            let j1 = index(r.max_z).floor().min((n - 1) as f32) as i32;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    open[(j * n + i) as usize] = false;
                }
            }
        };
        for r in &ground.blocked {
            block(&mut open, *r);
        }
        for r in &ground.roads {
            block(&mut open, r.grow(0.15));
        }
        // 연못·호수: 둘레를 감싸는 네모로 막은 뒤 바깥 귀퉁이는 다시 연다
        for (c, radius) in [
            (POND_CENTER, POND_RADIUS + 1.4),
            (LAKE_CENTER, LAKE_RADIUS + 4.0),
        ] {
            block(
                &mut open,
                Rect::centered(c.x, c.z, radius * 2.0, radius * 2.0),
            );
            let reach = radius + h * 1.5;
            let i0 = index(c.x - reach).ceil().max(0.0) as i32;
            let i1 = index(c.x + reach).floor().min((n - 1) as f32) as i32;
            let j0 = index(c.z - reach).ceil().max(0.0) as i32;
            let j1 = index(c.z + reach).floor().min((n - 1) as f32) as i32;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let (x, z) = (center(i), center(j));
                    let d = ((x - c.x).powi(2) + (z - c.z).powi(2)).sqrt();
                    if d > reach {
                        // 다른 것에 막힌 칸일 수 있으니 땅을 다시 확인
                        open[(j * n + i) as usize] = ground.open(x, z, 0.15);
                    }
                }
            }
        }
        // 세상 가장자리
        for k in 0..n {
            for (i, j) in [(k, 0), (k, n - 1), (0, k), (n - 1, k)] {
                open[(j * n + i) as usize] = false;
            }
        }
        let _ = map;
        Self {
            open,
            n,
            reach: 1.0,
        }
    }

    /// 이 자리에 풀이 자라는지
    #[cfg(test)]
    pub fn grows(&self, x: f32, z: f32) -> bool {
        use crate::vegetation::PATCH;
        let i = ((x + WORLD_HALF) / PATCH) as i32;
        let j = ((z + WORLD_HALF) / PATCH) as i32;
        (0..self.n).contains(&i) && (0..self.n).contains(&j) && self.open[(j * self.n + i) as usize]
    }

    /// 카메라 둘레의 풀 조각과 들꽃
    pub fn draws(&self, eye: Vec3, meshes: &crate::Meshes, out: &mut Vec<terrive_render::Draw>) {
        use crate::vegetation::PATCH;
        let reach = terrive_render::BLADE_DISTANCE * self.reach.clamp(0.4, 1.0) + 4.0;
        let ci = ((eye.x + WORLD_HALF) / PATCH) as i32;
        let cj = ((eye.z + WORLD_HALF) / PATCH) as i32;
        let r = (reach / PATCH).ceil() as i32 + 1;
        for j in (cj - r).max(0)..=(cj + r).min(self.n - 1) {
            for i in (ci - r).max(0)..=(ci + r).min(self.n - 1) {
                if !self.open[(j * self.n + i) as usize] {
                    continue;
                }
                let x = -WORLD_HALF + (i as f32 + 0.5) * PATCH + (cell_hash(i, j, 1) - 0.5) * 0.6;
                let z = -WORLD_HALF + (j as f32 + 0.5) * PATCH + (cell_hash(i, j, 2) - 0.5) * 0.6;
                let (dx, dz) = (x - eye.x, z - eye.z);
                if dx * dx + dz * dz > reach * reach {
                    continue;
                }
                // 큰 얼룩 무늬로 풀 색과 키가 자리마다 다르다
                let k = ((x * 0.05).sin() * (z * 0.043).cos() * 0.5
                    + 0.5
                    + (cell_hash(i, j, 3) - 0.5) * 0.3)
                    .clamp(0.0, 0.999);
                let color = BLADE_GREENS[(k * BLADE_GREENS.len() as f32) as usize];
                let pick = (cell_hash(i, j, 4) * 997.0) as usize;
                // 멀수록 성긴 조각 (멀리서는 풀잎 하나하나가 보이지 않는다)
                let d2 = dx * dx + dz * dz;
                let set = if d2 < 20.0 * 20.0 {
                    &meshes.grass_patches
                } else if d2 < 36.0 * 36.0 {
                    &meshes.grass_patches_lod[0]
                } else {
                    &meshes.grass_patches_lod[1]
                };
                let mesh = set[pick % set.len()];
                let yaw = (pick % 4) as f32 * FRAC_PI_2;
                let scale = 0.8 + cell_hash(i, j, 5) * 0.45;
                out.push(blade_draw(mesh, Vec3::new(x, 0.0, z), yaw, scale, color));
                // 들꽃
                if ((x * 0.11 + 1.3).sin() * (z * 0.09).sin()) > 0.55 && cell_hash(i, j, 6) < 0.5 {
                    let color =
                        WILDFLOWERS[(cell_hash(i, j, 7) * 97.0) as usize % WILDFLOWERS.len()];
                    let mesh = meshes.flower_patches
                        [(cell_hash(i, j, 8) * 97.0) as usize % meshes.flower_patches.len()];
                    let at = Vec3::new(
                        x + cell_hash(i, j, 9) - 0.5,
                        0.0,
                        z + cell_hash(i, j, 10) - 0.5,
                    );
                    out.push(blade_draw(mesh, at, cell_hash(i, j, 11) * TAU, 1.0, color));
                }
            }
        }
    }
}

fn blade_draw(
    mesh: terrive_render::MeshId,
    at: Vec3,
    yaw: f32,
    scale: f32,
    color: [f32; 3],
) -> terrive_render::Draw {
    let p = blade_part(mesh, color, scale);
    terrive_render::Draw {
        mesh,
        transform: Mat4::from_translation(at) * Mat4::from_rotation_y(yaw) * p.local,
        color,
        outline: false,
        glow: 0.0,
        surface: p.surface,
        material: p.material,
        skin: None,
    }
}

/// 풀 포기: 무더기로 모여 난다 (길가에 바짝 붙어 나기도 한다)
fn grass(ground: &Ground, models: &Models, rng: &mut Rng, out: &mut Vec<(Vec3, f32, Vec<Part>)>) {
    for _ in 0..GRASS_CLUMPS {
        let cx = rng.range(-WORLD_HALF, WORLD_HALF);
        let cz = rng.range(-WORLD_HALF, WORLD_HALF);
        let n = TUFTS_PER_CLUMP.0
            + (rng.next_u64() as usize % (TUFTS_PER_CLUMP.1 - TUFTS_PER_CLUMP.0 + 1));
        for _ in 0..n {
            let x = cx + rng.range(-1.1, 1.1);
            let z = cz + rng.range(-1.1, 1.1);
            let scale = rng.range(0.6, 1.0);
            let yaw = rng.range(0.0, TAU);
            if !ground.open(x, z, 0.1) {
                continue;
            }
            if let Some(parts) = placed(&models.grass_tuft, scale) {
                out.push((Vec3::new(x, 0.0, z), yaw, parts));
            }
        }
    }
}

fn bush_parts(models: &Models, rng: &mut Rng, flower_chance: f32, scale: f32) -> Option<Vec<Part>> {
    let asset = if rng.next_f32() < flower_chance {
        &models.bush_flowers
    } else {
        &models.bush
    };
    placed(asset, scale)
}

/// 건물 벽을 따라 덤불 (문과 진열창 앞은 비운다)
fn wall_bushes(
    map: &WorldMap,
    ground: &Ground,
    models: &Models,
    rng: &mut Rng,
    out: &mut Vec<(Vec3, f32, Vec<Part>)>,
) {
    const OUT: f32 = 0.85;
    for b in &map.buildings {
        let f = b.footprint;
        let door_z = b.door_z();
        // (벽 시작점, 벽 방향, 길이, 바깥 방향)
        let walls = [
            (
                Vec3::new(f.min_x, 0.0, f.max_z),
                Vec3::X,
                f.width(),
                Vec3::Z,
            ),
            (
                Vec3::new(f.min_x, 0.0, f.min_z),
                Vec3::X,
                f.width(),
                -Vec3::Z,
            ),
            (
                Vec3::new(f.min_x, 0.0, f.min_z),
                Vec3::Z,
                f.depth(),
                -Vec3::X,
            ),
            (
                Vec3::new(f.max_x, 0.0, f.min_z),
                Vec3::Z,
                f.depth(),
                Vec3::X,
            ),
        ];
        if b.kind == BuildingKind::Tower {
            continue;
        }
        let clear = match b.kind {
            BuildingKind::Office | BuildingKind::Tower => 3.2,
            BuildingKind::Shop => f32::INFINITY,
            BuildingKind::House => 1.9,
        };
        for (start, along, length, outward) in walls {
            let door_wall = outward.z != 0.0 && (start.z - door_z).abs() < 0.01;
            let mut t = rng.range(0.4, 1.0);
            while t < length - 0.4 {
                let p = start + along * t + outward * (OUT + rng.range(-0.1, 0.15));
                t += rng.range(1.3, 2.4);
                if door_wall && (p.x - b.door_x).abs() < clear {
                    continue;
                }
                if rng.next_f32() < 0.25 || !ground.open(p.x, p.z, 0.25) {
                    continue;
                }
                let scale = rng.range(0.7, 1.05);
                let yaw = rng.range(0.0, TAU);
                if let Some(parts) = bush_parts(models, rng, 0.35, scale) {
                    out.push((p, yaw, parts));
                }
            }
        }
    }
}

/// 들판의 덤불 무리 (두세 개씩)
fn wild_bushes(
    ground: &Ground,
    models: &Models,
    rng: &mut Rng,
    out: &mut Vec<(Vec3, f32, Vec<Part>)>,
) {
    for _ in 0..WILD_BUSHES {
        let cx = rng.range(-WORLD_HALF, WORLD_HALF);
        let cz = rng.range(-WORLD_HALF, WORLD_HALF);
        let n = 1 + (rng.next_u64() % 3) as usize;
        for _ in 0..n {
            let x = cx + rng.range(-1.0, 1.0);
            let z = cz + rng.range(-1.0, 1.0);
            let scale = rng.range(0.8, 1.35);
            let yaw = rng.range(0.0, TAU);
            if !ground.open(x, z, 1.0) {
                continue;
            }
            if let Some(parts) = bush_parts(models, rng, 0.3, scale) {
                out.push((Vec3::new(x, 0.0, z), yaw, parts));
            }
        }
    }
}

/// 집·가게 문 앞에서 길까지 디딤돌
fn stepping_stones(
    map: &WorldMap,
    models: &Models,
    rng: &mut Rng,
    out: &mut Vec<(Vec3, f32, Vec<Part>)>,
) {
    for b in map
        .buildings
        .iter()
        .filter(|b| !matches!(b.kind, BuildingKind::Office | BuildingKind::Tower))
    {
        let s = b.door_side;
        let mut z = b.door_z() + s * (crate::props::PATH + 0.5);
        for i in 0..12 {
            if map.roads.iter().any(|r| r.contains(b.door_x, z))
                || map
                    .streets
                    .iter()
                    .any(|r| r.grow(SIDEWALK).contains(b.door_x, z))
            {
                break;
            }
            let x = b.door_x + if i % 2 == 0 { -0.22 } else { 0.22 } + rng.range(-0.06, 0.06);
            let yaw = rng.range(-0.5, 0.5);
            let scale = rng.range(0.85, 1.1);
            if let Some(parts) = placed(&models.stepping_stone, scale) {
                out.push((Vec3::new(x, 0.03, z), yaw, parts));
            }
            z += s * 0.75;
        }
    }
}

/// 뒷마당 울타리: 한 줄을 2m 남짓한 칸으로 나눠 놓는다
fn fences(map: &WorldMap, models: &Models, out: &mut Vec<(Vec3, f32, Vec<Part>)>) {
    for f in &map.fences {
        let length = f.length();
        let n = (length / 2.0).ceil().max(1.0);
        let step = length / n;
        let dir = (f.to - f.from) * (1.0 / length);
        let yaw = if dir.x.abs() > dir.z.abs() {
            0.0
        } else {
            FRAC_PI_2
        };
        for i in 0..n as usize {
            let center = f.from + dir * (step * (i as f32 + 0.5));
            let Some(mut parts) = models.fence.parts() else {
                return;
            };
            let stretch = Mat4::from_scale(Vec3::new(step / 2.0, 1.0, 1.0));
            for p in &mut parts {
                p.local = stretch * p.local;
            }
            out.push((center, yaw, parts));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_grows_on_roads_buildings_or_the_pond() {
        let map = WorldMap::build();
        let ground = Ground::new(&map);
        for r in &map.roads {
            let c = r.center();
            assert!(!ground.open(c.x, c.z, 0.0));
        }
        for b in &map.buildings {
            let c = b.footprint.center();
            assert!(!ground.open(c.x, c.z, 0.0));
        }
        assert!(!ground.open(POND_CENTER.x, POND_CENTER.z, 0.0));
        let f = FIELD.center();
        assert!(!ground.open(f.x, f.z, 0.0));
        // 들판 어딘가에는 자랄 수 있다
        assert!(ground.open(30.0, -30.0, 1.0));
        // 풀밭: 길·차도·호수·바다에는 없고 들판에는 있다
        let meadow = Meadow::new(&ground, &map);
        assert!(meadow.grows(30.0, -30.0));
        for s in &map.streets {
            let c = s.center();
            assert!(!meadow.grows(c.x, c.z));
        }
        let lake = terrive_shared::city::LAKE_CENTER;
        assert!(!meadow.grows(lake.x, lake.z));
        assert!(!meadow.grows(0.0, 420.0));
    }
}
