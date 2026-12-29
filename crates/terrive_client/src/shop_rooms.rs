//! 가게와 빌딩 1층의 실내: 벽과 진열창, 건물마다 다른 색과 진열대 위의 물건.
//!
//! 진열대 자리는 공유 지도(`terrive_shared::shops::Plan`)가 정하고 (몸이 부딪힌다), 여기서는 모양만
//! 만든다. 건물이 많고 저마다 달라서, 문에 다가갈 때 짓고 떠나면 메모리를 돌려준다 (`follow`).

use std::f32::consts::TAU;
use std::thread::JoinHandle;

use terrive_core::Rng;
use terrive_core::ecs::{Entity, World};
use terrive_math::Vec3;
use terrive_render::{Material, MeshId, Renderer, Rgb};
use terrive_shared::components::{InZone, Transform};
use terrive_shared::map::{FurnitureKind, OUTDOOR, SharedMap, ZoneId, horizontal_distance};
use terrive_shared::shops::{
    Fixture, MAILBOX_DEPTH, PEDESTAL, PILLAR, Plan, SHELF_DEPTH, STACKS_DEPTH, STAND, Theme,
    is_shop, plan_in,
};

use crate::architecture::{Builder, Wall};
use crate::components::{Facing, LocalPlayer, Model};
use crate::props::doorway;

const TRIM: Rgb = [0.92, 0.90, 0.85];
const OAK: Rgb = [1.35, 1.0, 0.68];
const DARK: Rgb = [0.05, 0.06, 0.07];

fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// 가게의 색: (벽지, 아래 널, 바닥, 포인트)
fn palette(plan: Plan) -> (Rgb, Rgb, Rgb, Rgb) {
    let wood = [1.75, 1.42, 1.08];
    let pale = [2.1, 1.9, 1.6];
    let (paper, panel, floor, point) = match plan.theme {
        Theme::Living => (
            [0.96, 0.92, 0.82],
            [0.70, 0.78, 0.70],
            wood,
            [0.30, 0.48, 0.38],
        ),
        Theme::Cafe => (
            [0.86, 0.80, 0.70],
            [0.36, 0.25, 0.18],
            wood,
            [0.42, 0.26, 0.16],
        ),
        Theme::Bakery => (
            [1.0, 0.92, 0.78],
            [0.90, 0.72, 0.50],
            pale,
            [0.80, 0.46, 0.20],
        ),
        Theme::Snack => (
            [1.0, 0.93, 0.80],
            [0.84, 0.30, 0.20],
            pale,
            [0.82, 0.22, 0.14],
        ),
        Theme::Mart => (
            [0.95, 0.97, 0.98],
            [0.80, 0.86, 0.90],
            pale,
            [0.16, 0.50, 0.40],
        ),
        Theme::Flower => (
            [0.98, 0.94, 0.92],
            [0.66, 0.78, 0.62],
            pale,
            [0.84, 0.42, 0.52],
        ),
        Theme::Fruit => (
            [0.98, 0.96, 0.82],
            [0.56, 0.74, 0.40],
            wood,
            [0.88, 0.40, 0.16],
        ),
        Theme::Clothes => (
            [0.92, 0.90, 0.90],
            [0.64, 0.58, 0.62],
            wood,
            [0.36, 0.30, 0.44],
        ),
        Theme::Books => (
            [0.90, 0.86, 0.76],
            [0.30, 0.38, 0.34],
            wood,
            [0.18, 0.32, 0.28],
        ),
        Theme::Stationery => (
            [0.94, 0.95, 0.90],
            [0.52, 0.68, 0.82],
            pale,
            [0.20, 0.42, 0.66],
        ),
        Theme::Pharmacy => (
            [0.97, 0.98, 0.98],
            [0.72, 0.88, 0.84],
            pale,
            [0.12, 0.56, 0.44],
        ),
        Theme::Lobby => (
            [0.90, 0.90, 0.90],
            [0.34, 0.36, 0.40],
            pale,
            [0.18, 0.30, 0.46],
        ),
        Theme::Residence => (
            [0.95, 0.91, 0.84],
            [0.62, 0.50, 0.40],
            pale,
            [0.46, 0.34, 0.24],
        ),
        Theme::Library => (
            [0.92, 0.88, 0.78],
            [0.32, 0.24, 0.18],
            wood,
            [0.42, 0.20, 0.16],
        ),
        Theme::Gallery => (
            [0.98, 0.98, 0.97],
            [0.94, 0.94, 0.93],
            pale,
            [0.30, 0.30, 0.32],
        ),
        Theme::FoodHall => (
            [0.96, 0.92, 0.84],
            [0.30, 0.46, 0.42],
            pale,
            [0.90, 0.50, 0.18],
        ),
    };
    // 같은 가게라도 건물마다 다른 색 조합
    let mix = |a: Rgb, b: Rgb, t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
    let other = if floor == wood { pale } else { wood };
    match plan.tint() {
        0 => (paper, panel, floor, point),
        1 => (
            mix(paper, [0.86, 0.92, 0.96], 0.6),
            mix(panel, [1.0; 3], 0.45),
            other,
            point.map(|c| c * 0.72),
        ),
        _ => (
            mix(paper, [0.96, 0.86, 0.72], 0.6),
            mix(panel, [0.40, 0.28, 0.20], 0.55),
            floor,
            mix(point, [0.90, 0.64, 0.30], 0.4),
        ),
    }
}

type Walls = Vec<(Builder, Facing)>;

/// 지어 둔 방 하나
struct Raised {
    zone: ZoneId,
    entities: Vec<Entity>,
    meshes: Vec<MeshId>,
}

type Shape = (Builder, Walls);

/// 지금 지어 둔 방들 (최근에 쓴 것이 뒤)
#[derive(Default)]
pub struct Rooms {
    ready: Vec<Raised>,
    /// 다른 스레드에서 모양을 만드는 중인 방 (책이 많은 방은 수십 ms가 걸린다)
    making: Option<(ZoneId, JoinHandle<Shape>)>,
}

/// 이만큼까지 지어 둔다: 드나들 때마다 다시 짓지 않게
const KEEP: usize = 3;
/// 문에 이만큼 다가가면 미리 짓는다
const APPROACH: f32 = 5.0;

/// 내가 들어와 있거나 곧 들어갈 방을 짓고, 오래된 방은 허문다
pub fn follow(world: &mut World, renderer: &mut Renderer) {
    let Some((zone, me)) = world
        .query2::<LocalPlayer, Transform>()
        .map(|(e, _, t)| {
            let zone = world.get::<InZone>(e).copied().unwrap_or_default().0;
            (zone, t.position)
        })
        .next()
    else {
        return;
    };
    let map = world.resource::<SharedMap>().clone();
    let wanted = if is_shop(zone) {
        Some(zone)
    } else if zone == OUTDOOR {
        let near = |s: &&terrive_shared::shops::Shop| {
            s.outside
                .is_some_and(|p| horizontal_distance(p, me) < APPROACH)
        };
        map.shops.iter().find(near).map(|s| s.zone)
    } else {
        None
    };
    let Some(wanted) = wanted else {
        return;
    };
    let mut rooms = world.remove_resource::<Rooms>().unwrap_or_default();
    prepare(world, renderer, &map, &mut rooms, wanted, wanted == zone);
    world.insert_resource(rooms);
}

/// `inside`면 이미 들어와 있으므로 다 될 때까지 기다린다
fn prepare(
    world: &mut World,
    renderer: &mut Renderer,
    map: &SharedMap,
    rooms: &mut Rooms,
    wanted: ZoneId,
    inside: bool,
) {
    if let Some(i) = rooms.ready.iter().position(|r| r.zone == wanted) {
        rooms.ready[i..].rotate_left(1);
        return;
    }
    let Some(plan) = plan_in(&map.buildings, wanted) else {
        return;
    };
    let started = rooms.making.take().filter(|(zone, _)| *zone == wanted);
    let (_, work) = started.unwrap_or_else(|| (wanted, std::thread::spawn(move || room(plan))));
    if !inside && !work.is_finished() {
        rooms.making = Some((wanted, work));
        return;
    }
    let shape = work.join().unwrap_or_else(|_| room(plan));
    while rooms.ready.len() >= KEEP {
        let old = rooms.ready.remove(0);
        for e in old.entities {
            world.despawn(e);
        }
        for m in old.meshes {
            renderer.release_mesh(m);
        }
    }
    let raised = build(world, renderer, map, (wanted, plan), shape);
    rooms.ready.push(raised);
}

fn build(
    world: &mut World,
    renderer: &mut Renderer,
    map: &SharedMap,
    (zone, plan): (ZoneId, Plan),
    (floor, walls): Shape,
) -> Raised {
    let mut entities = Vec::new();
    let mut meshes = Vec::new();
    let mut up = |b: Builder| {
        let parts = b.finish(renderer);
        meshes.extend(parts.iter().map(|p| p.mesh));
        Model { parts }
    };
    let here = InZone(zone);
    entities.push(world.spawn_with((Transform::default(), up(floor), here)));
    for (b, facing) in walls {
        entities.push(world.spawn_with((Transform::default(), up(b), here, facing)));
    }
    let basic = *world.resource::<crate::Meshes>();
    let furniture: Vec<_> = {
        let models = world.try_resource::<crate::models::Models>();
        map.furniture
            .iter()
            .filter(|f| f.zone == zone)
            // 먹을 것을 파는 곳이 아니면 계산대도 방과 함께 짓는다
            .filter(|f| f.kind != FurnitureKind::Counter || !plain_counter(plan.theme))
            .map(|f| (*f, crate::scenery::furniture_parts(f, &basic, models)))
            .collect()
    };
    for (f, parts) in furniture {
        let at = Transform::at(f.position).with_yaw(f.yaw);
        entities.push(world.spawn_with((at, Model { parts }, here)));
    }
    Raised {
        zone,
        entities,
        meshes,
    }
}

/// 방 하나: (바닥과 붙박이, 벽)
fn room(plan: Plan) -> (Builder, Walls) {
    let theme = plan.theme;
    let (paper, panel, floor, point) = palette(plan);
    let (hx, hz) = plan.half();
    let high = if theme.hall() { 3.7 } else { 3.0 };
    let mut b = Builder::default();
    let mat = |b: &mut Builder, x: f32, z: (f32, f32), y: f32, m: Material, c: Rgb| {
        let q = [v3(-x, y, z.1), v3(x, y, z.1), v3(x, y, z.0), v3(-x, y, z.0)];
        b.quad(m, q, c);
    };
    let stone = theme.hall() && theme != Theme::Library;
    if stone {
        tiles(&mut b, (hx, hz), plan.tint());
    } else {
        mat(&mut b, hx, (-hz, hz), 0.01, Material::Wood, floor);
    }
    // 문에서 안으로 이끄는 깔개. 계산대가 치우쳐 있으면 짧게
    let (counter, ..) = plan.counter();
    let end = if counter.x == 0.0 {
        counter.z + 0.7
    } else {
        hz - 3.0
    };
    mat(&mut b, 1.05, (end, hz - 0.2), 0.022, Material::Plain, point);
    let soft = point.map(|c| 0.55 + c * 0.45);
    mat(
        &mut b,
        0.95,
        (end + 0.1, hz - 0.3),
        0.026,
        Material::Plain,
        soft,
    );

    let mut rng = Rng::new(0x5348_4f50 + theme as u64 + ((plan.seed() as u64) << 16));
    let stock = goods_of(theme);
    for f in plan.fixtures() {
        match f {
            Fixture::Shelf { at, yaw, long } => {
                shelf(&mut b, (at, yaw, long, SHELF_DEPTH), stock, point, &mut rng);
            }
            Fixture::Stand { at } => stand(&mut b, at, stock, point, &mut rng),
            Fixture::Stacks { at, long } => {
                // 등을 맞댄 책장 둘
                let deep = STACKS_DEPTH / 2.0;
                for (z, yaw) in [(deep / 2.0, 0.0), (-deep / 2.0, std::f32::consts::PI)] {
                    let at = at + Vec3::Z * z;
                    shelf(&mut b, (at, yaw, long, deep), stock, point, &mut rng);
                }
            }
            Fixture::Pillar { at } => pillar(&mut b, at, high, paper),
            Fixture::Statue { at, form } => statue(&mut b, at, form),
            Fixture::Mailboxes { at, yaw, long } => mailboxes(&mut b, at, yaw, long),
            // 벽에 붙는 것은 벽과 함께 짓는다
            Fixture::Lift { .. } => {}
        }
    }
    till(&mut b, plan, point);

    let sides = [
        (Wall::new(v3(0.0, 0.0, -hz), Vec3::Z), hx, 0),
        (Wall::new(v3(-hx, 0.0, 0.0), Vec3::X), hz, 1),
        (Wall::new(v3(hx, 0.0, 0.0), -Vec3::X), hz, 2),
        (Wall::new(v3(0.0, 0.0, hz), -Vec3::Z), hx, 3),
    ];
    let walls = sides.map(|(wall, half, side)| {
        let mut b = Builder::default();
        raise(&mut b, &wall, half, high, side == 3, (paper, panel));
        if side == 0 {
            if theme == Theme::Gallery {
                paintings(&mut b, &wall, &[-6.4, 6.4], &mut rng);
            } else {
                board(&mut b, &wall, counter.x, point, &mut rng);
            }
            for f in plan.fixtures() {
                if let Fixture::Lift { x } = f {
                    lift(&mut b, &wall, x, &mut rng);
                }
            }
        } else if side < 3 && theme == Theme::Gallery {
            let at: &[f32] = [&[-4.0, 0.0, 4.0][..], &[-4.6, -1.6, 1.4, 4.4]][side - 1];
            paintings(&mut b, &wall, at, &mut rng);
        } else if side < 3 {
            // 허리 위 색 띠
            let v = (high - 0.65, high - 0.45);
            b.slab(&wall, (-half, half), v, (0.0, 0.02), Material::Plain, point);
        }
        let at = wall.at(0.0, 0.0, 0.0);
        let out = wall.at(0.0, 0.0, 1.0) - at;
        (b, Facing { at, out })
    });
    (b, walls.into_iter().collect())
}

/// 벽 한 면. 앞벽에는 문과 양옆의 진열창
fn raise(
    b: &mut Builder,
    wall: &Wall,
    half: f32,
    high: f32,
    front: bool,
    (paper, panel): (Rgb, Rgb),
) {
    const GAP: f32 = 1.2;
    const RAIL: f32 = 0.8;
    let all = (-half, half);
    let mut holes = Vec::new();
    let panes = [(-half + 0.5, -GAP - 0.6), (GAP + 0.6, half - 0.5)];
    if front {
        holes.push(((-GAP, GAP), (0.0, 2.35)));
        holes.extend(panes.map(|u| (u, (0.95, 2.5))));
    }
    b.wall(
        wall,
        all,
        (RAIL, high),
        &holes,
        0.14,
        Material::Inner,
        paper,
    );
    b.wall(wall, all, (0.0, RAIL), &holes, 0.14, Material::Inner, panel);
    let runs = if front {
        vec![(-half, -GAP - 0.1), (GAP + 0.1, half)]
    } else {
        vec![all]
    };
    for u in runs {
        b.slab(wall, u, (0.0, 0.14), (0.0, 0.03), Material::Plain, TRIM);
        let v = (RAIL - 0.03, RAIL + 0.03);
        b.slab(wall, u, v, (0.0, 0.035), Material::Plain, TRIM);
    }
    let v = (high - 0.12, high);
    b.slab(wall, all, v, (0.0, 0.07), Material::Plain, TRIM);
    if !front {
        return;
    }
    for u in panes {
        let v = (0.95, 2.5);
        let p = |a: f32, c: f32| wall.at(a, c, -0.13);
        let pane = [p(u.0, v.0), p(u.1, v.0), p(u.1, v.1), p(u.0, v.1)];
        b.quad(Material::Plain, pane, [0.80, 0.92, 1.0]);
        b.frame(wall, u, v, (-0.13, -0.05), 0.06, (2, 0), TRIM);
        let sill = (u.0 - 0.1, u.1 + 0.1);
        let at = (v.0 - 0.06, v.0);
        b.slab(wall, sill, at, (0.0, 0.18), Material::Wood, OAK);
    }
    doorway(b, wall, GAP, true);
}

/// 점원 뒤 벽의 차림표: 칠판에 분필 글씨처럼
fn board(b: &mut Builder, wall: &Wall, center: f32, point: Rgb, rng: &mut Rng) {
    for x in [-1.35f32, 0.0, 1.35].map(|x| x + center) {
        let (u, v) = ((x - 0.58, x + 0.58), (2.12, 2.80));
        b.slab(wall, u, v, (0.0, 0.03), Material::Wood, OAK);
        let inner = ((u.0 + 0.05, u.1 - 0.05), (v.0 + 0.05, v.1 - 0.05));
        b.slab(wall, inner.0, inner.1, (0.03, 0.035), Material::Plain, DARK);
        let title = ((x - 0.24, x + 0.24), (2.64, 2.68));
        let bright = point.map(|c| 0.4 + c * 0.6);
        b.slab(
            wall,
            title.0,
            title.1,
            (0.035, 0.038),
            Material::Plain,
            bright,
        );
        for i in 0..4 {
            let y = 2.55 - i as f32 * 0.09;
            let end = x - 0.42 + rng.range(0.3, 0.5);
            let chalk = [0.82, 0.82, 0.78];
            for u in [(x - 0.42, end), (x + 0.28, x + 0.42)] {
                b.slab(
                    wall,
                    u,
                    (y, y + 0.022),
                    (0.035, 0.038),
                    Material::Plain,
                    chalk,
                );
            }
        }
    }
}

/// 먹을 것을 파는 가게만 커피 기계가 놓인 계산대 모델을 쓴다. 나머지는 여기서 만든다
pub fn plain_counter(theme: Theme) -> bool {
    !theme.seated() && theme != Theme::FoodHall && theme != Theme::Lobby
}

/// 계산대 위의 계산기와 작은 종
fn till(b: &mut Builder, plan: Plan, point: Rgb) {
    let (at, w, d) = plan.counter();
    if plain_counter(plan.theme) {
        b.block(
            at + Vec3::Y * 0.05,
            v3(w - 0.1, 0.10, d - 0.12),
            Material::Plain,
            DARK,
        );
        b.block(at + Vec3::Y * 0.55, v3(w, 0.92, d), Material::Plain, point);
        for i in 0..4 {
            let x = (i as f32 - 1.5) * w / 4.0;
            let c = at + v3(x, 0.55, d / 2.0 + 0.008);
            b.block(c, v3(w / 4.0 - 0.10, 0.74, 0.016), Material::Plain, TRIM);
        }
        b.block(
            at + Vec3::Y * 1.035,
            v3(w + 0.1, 0.05, d + 0.1),
            Material::Wood,
            OAK,
        );
    }
    let top = at + Vec3::Y * 1.06;
    let at = top + v3(1.05, 0.0, 0.0);
    b.block(
        at + Vec3::Y * 0.05,
        v3(0.36, 0.10, 0.34),
        Material::Plain,
        DARK,
    );
    b.beam(
        at + v3(0.0, 0.08, 0.05),
        at + v3(0.0, 0.24, 0.05),
        0.04,
        Material::Metal,
        [0.4, 0.4, 0.42],
    );
    b.block(
        at + v3(0.0, 0.29, 0.05),
        v3(0.32, 0.22, 0.03),
        Material::Plain,
        DARK,
    );
    let screen = [0.55, 0.80, 0.92];
    b.block(
        at + v3(0.0, 0.29, 0.03),
        v3(0.28, 0.18, 0.01),
        Material::Plain,
        screen,
    );
    let bell = top + v3(-1.1, 0.0, 0.12);
    b.tube(bell, 0.07, 0.015, Material::Plain, point);
    b.ball(
        bell + Vec3::Y * 0.03,
        Vec3::splat(0.09),
        Material::Metal,
        [0.9, 0.72, 0.3],
    );
}

/// 진열하는 물건의 종류
fn goods_of(theme: Theme) -> Theme {
    match theme {
        Theme::Lobby => Theme::Cafe,
        Theme::Residence => Theme::Living,
        Theme::Library => Theme::Books,
        Theme::Gallery => Theme::Stationery,
        Theme::FoodHall => Theme::Snack,
        t => t,
    }
}

/// 넓은 1층의 돌바닥: 두 가지 색 큰 타일
fn tiles(b: &mut Builder, (hx, hz): (f32, f32), tint: usize) {
    let (light, dark) = [
        ([0.72, 0.71, 0.68], [0.60, 0.59, 0.56]),
        ([0.66, 0.69, 0.71], [0.54, 0.57, 0.60]),
        ([0.74, 0.68, 0.60], [0.62, 0.55, 0.47]),
    ][tint % 3];
    let n = (hx * 2.0).round() as i32;
    let m = (hz * 2.0).round() as i32;
    for i in 0..n {
        for j in 0..m {
            let (x, z) = (-hx + i as f32, -hz + j as f32);
            let c = if (i / 2 + j / 2) % 2 == 0 {
                light
            } else {
                dark
            };
            let (y, g) = (0.01, 0.008);
            let q = [
                v3(x + g, y, z + 1.0 - g),
                v3(x + 1.0 - g, y, z + 1.0 - g),
                v3(x + 1.0 - g, y, z + g),
                v3(x + g, y, z + g),
            ];
            b.quad(Material::Plain, q, c);
        }
    }
    let y = 0.004;
    let q = [
        v3(-hx, y, hz),
        v3(hx, y, hz),
        v3(hx, y, -hz),
        v3(-hx, y, -hz),
    ];
    b.quad(Material::Plain, q, dark.map(|c| c * 0.7));
}

fn pillar(b: &mut Builder, at: Vec3, high: f32, color: Rgb) {
    let w = PILLAR;
    let mut ring = |y: (f32, f32), w: f32, c: Rgb| {
        let mid = at + Vec3::Y * ((y.0 + y.1) / 2.0);
        b.block(mid, v3(w, y.1 - y.0, w), Material::Plain, c);
    };
    ring((0.0, 0.22), w, [0.36, 0.36, 0.38]);
    ring((0.22, high - 0.2), w - 0.14, color);
    ring((high - 0.2, high), w - 0.02, TRIM);
}

/// 받침대 위의 조각. 다섯 가지 모양
fn statue(b: &mut Builder, at: Vec3, form: u8) {
    let w = PEDESTAL;
    let plain = Material::Plain;
    b.block(
        at + Vec3::Y * 0.04,
        v3(w, 0.08, w),
        plain,
        [0.60, 0.60, 0.60],
    );
    b.block(
        at + Vec3::Y * 0.42,
        v3(w - 0.16, 0.76, w - 0.16),
        plain,
        [0.96, 0.96, 0.95],
    );
    b.block(
        at + v3(0.0, 0.5, w / 2.0 - 0.07),
        v3(0.26, 0.12, 0.02),
        Material::Metal,
        [0.8, 0.66, 0.36],
    );
    let top = at + Vec3::Y * 0.80;
    match form {
        0 => {
            // 쌓은 조약돌
            let mut y = 0.0;
            for (i, r) in [0.27f32, 0.22, 0.17, 0.12].into_iter().enumerate() {
                let c = [[0.50, 0.52, 0.55], [0.74, 0.70, 0.64]][i % 2];
                let lean = (i as f32 * 1.9).sin() * 0.04;
                b.ball(
                    top + v3(lean, y + r * 0.62, 0.0),
                    v3(r * 2.0, r * 1.24, r * 1.9),
                    plain,
                    c,
                );
                y += r * 1.2;
            }
        }
        1 => {
            // 비틀어 올라가는 막대들
            for i in 0..11 {
                let a = i as f32 * 0.29;
                let side = v3(a.cos(), 0.0, a.sin()) * 0.29;
                let y = Vec3::Y * (0.05 + i as f32 * 0.09);
                let k = i as f32 / 10.0;
                let c = [0.86 - k * 0.5, 0.42 + k * 0.1, 0.26 + k * 0.5];
                b.beam(top + y - side, top + y + side, 0.055, plain, c);
            }
        }
        2 => {
            // 세워 둔 고리
            let n = 20;
            let point = |i: i32| {
                let a = TAU * i as f32 / n as f32;
                top + v3(a.cos() * 0.34, 0.42 + a.sin() * 0.34, a.cos() * 0.10)
            };
            for i in 0..n {
                b.beam(
                    point(i),
                    point(i + 1),
                    0.085,
                    Material::Metal,
                    [0.86, 0.68, 0.34],
                );
            }
        }
        3 => {
            // 맞물린 상자들
            let boxes = [
                (v3(0.0, 0.18, 0.0), 0.36, [0.90, 0.32, 0.24]),
                (v3(0.10, 0.46, 0.06), 0.28, [0.95, 0.78, 0.30]),
                (v3(-0.07, 0.70, -0.03), 0.22, [0.24, 0.48, 0.74]),
                (v3(0.02, 0.88, 0.03), 0.14, [0.94, 0.94, 0.92]),
            ];
            for (p, w, c) in boxes {
                b.block(top + p, Vec3::splat(w), plain, c);
            }
        }
        _ => {
            // 새싹
            b.beam(
                top,
                top + v3(0.03, 0.55, 0.0),
                0.06,
                plain,
                [0.34, 0.56, 0.40],
            );
            for s in [-1.0f32, 1.0] {
                let leaf = top + v3(0.03 + s * 0.19, 0.62, 0.0);
                b.ball(leaf, v3(0.38, 0.13, 0.22), plain, [0.44, 0.70, 0.48]);
            }
            b.ball(
                top + Vec3::Y * 0.02,
                v3(0.5, 0.16, 0.5),
                plain,
                [0.48, 0.38, 0.30],
            );
        }
    }
}

/// 아파트 우편함: 작은 문들과 이름표
fn mailboxes(b: &mut Builder, at: Vec3, yaw: f32, long: f32) {
    let out = v3(yaw.sin(), 0.0, yaw.cos());
    let wall = Wall::new(at - out * (MAILBOX_DEPTH / 2.0 - 0.01), out);
    let (half, deep) = (long / 2.0, MAILBOX_DEPTH - 0.03);
    let steel = [0.62, 0.64, 0.66];
    b.slab(
        &wall,
        (-half, half),
        (0.0, 0.5),
        (0.0, deep),
        Material::Wood,
        OAK,
    );
    b.slab(
        &wall,
        (-half, half),
        (0.5, 1.86),
        (0.0, deep),
        Material::Metal,
        steel.map(|c| c * 0.7),
    );
    let n = (long / 0.42) as i32;
    let w = long / n as f32;
    for i in 0..n {
        for row in 0..5 {
            let u = -half + i as f32 * w;
            let v = 0.53 + row as f32 * 0.265;
            let (span, tall) = ((u + 0.02, u + w - 0.02), (v, v + 0.245));
            b.slab(
                &wall,
                span,
                tall,
                (deep, deep + 0.012),
                Material::Metal,
                steel,
            );
            let mid = u + w / 2.0;
            let front = (deep + 0.012, deep + 0.016);
            b.slab(
                &wall,
                (mid - 0.11, mid + 0.11),
                (v + 0.17, v + 0.19),
                front,
                Material::Plain,
                DARK,
            );
            b.slab(
                &wall,
                (mid - 0.06, mid + 0.06),
                (v + 0.05, v + 0.09),
                front,
                Material::Plain,
                TRIM,
            );
        }
    }
}

/// 승강기 문: 문틀, 두 짝 문, 층 표시, 단추
fn lift(b: &mut Builder, wall: &Wall, x: f32, rng: &mut Rng) {
    let (w, h) = (0.62, 2.2);
    let steel = [0.70, 0.71, 0.73];
    let frame = [0.32, 0.33, 0.36];
    let metal = Material::Metal;
    for s in [-1.0f32, 1.0] {
        let u = (x + s * w, x + s * (w + 0.14));
        b.slab(
            wall,
            (u.0.min(u.1), u.0.max(u.1)),
            (0.0, h + 0.14),
            (0.0, 0.10),
            metal,
            frame,
        );
        let leaf = (x + s * 0.006, x + s * w);
        b.slab(
            wall,
            (leaf.0.min(leaf.1), leaf.0.max(leaf.1)),
            (0.02, h),
            (0.0, 0.04),
            metal,
            steel,
        );
    }
    b.slab(
        wall,
        (x - w, x + w),
        (h, h + 0.14),
        (0.0, 0.10),
        metal,
        frame,
    );
    b.slab(
        wall,
        (x - 0.2, x + 0.2),
        (h + 0.22, h + 0.40),
        (0.0, 0.04),
        Material::Plain,
        DARK,
    );
    let bars = 1 + rng.index(3);
    for i in 0..bars {
        let u = x - 0.09 + i as f32 * 0.07;
        let lit = [0.98, 0.62, 0.26];
        b.slab(
            wall,
            (u, u + 0.04),
            (h + 0.26, h + 0.36),
            (0.04, 0.045),
            Material::Plain,
            lit,
        );
    }
    let u = x + w + 0.32;
    b.slab(
        wall,
        (u - 0.06, u + 0.06),
        (1.0, 1.26),
        (0.0, 0.02),
        metal,
        steel,
    );
    for y in [1.07f32, 1.19] {
        let glow = [0.98, 0.90, 0.70];
        b.slab(
            wall,
            (u - 0.022, u + 0.022),
            (y - 0.022, y + 0.022),
            (0.02, 0.03),
            Material::Plain,
            glow,
        );
    }
}

/// 그림들: 액자 안의 색면과 언덕, 해. 모두 코드로 그린다
fn paintings(b: &mut Builder, wall: &Wall, at: &[f32], rng: &mut Rng) {
    let schemes: [[Rgb; 4]; 4] = [
        [
            [0.96, 0.80, 0.56],
            [0.90, 0.46, 0.32],
            [0.46, 0.28, 0.42],
            [1.0, 0.94, 0.72],
        ],
        [
            [0.68, 0.84, 0.92],
            [0.36, 0.60, 0.62],
            [0.18, 0.34, 0.44],
            [0.98, 0.96, 0.88],
        ],
        [
            [0.92, 0.90, 0.82],
            [0.60, 0.70, 0.42],
            [0.32, 0.46, 0.32],
            [0.92, 0.58, 0.30],
        ],
        [
            [0.16, 0.18, 0.34],
            [0.30, 0.34, 0.58],
            [0.10, 0.10, 0.20],
            [0.98, 0.90, 0.62],
        ],
    ];
    let plain = Material::Plain;
    for &x in at {
        let (w, h) = (rng.range(0.65, 1.05), rng.range(0.5, 0.75));
        let mid = 1.85;
        let [sky, far, near, sun] = *rng.pick(&schemes);
        let frame = *rng.pick(&[DARK, [0.72, 0.54, 0.28], TRIM]);
        let (u, v) = ((x - w, x + w), (mid - h, mid + h));
        b.slab(wall, u, v, (0.0, 0.05), plain, frame);
        let k = 0.07;
        b.slab(
            wall,
            (u.0 + k, u.1 - k),
            (v.0 + k, v.1 - k),
            (0.05, 0.054),
            plain,
            sky,
        );
        let (left, right) = (u.0 + k, u.1 - k);
        let strips = 36;
        // 뒤 언덕, 앞 언덕: 가는 띠를 이어 곡선으로
        let phase = rng.range(0.0, TAU);
        for (layer, c, base) in [(0.058, far, 0.52), (0.062, near, 0.28)] {
            let turn = phase + layer * 60.0;
            for i in 0..strips {
                let t = i as f32 / strips as f32;
                let y = base + 0.13 * (t * 5.0 + turn).sin() + 0.05 * (t * 11.0 + turn).cos();
                let span = (
                    left + (right - left) * t,
                    left + (right - left) * (t + 1.0 / strips as f32),
                );
                let top = v.0 + k + (v.1 - v.0 - 2.0 * k) * y;
                b.slab(wall, span, (v.0 + k, top), (0.05, layer), plain, c);
            }
        }
        let r = h * 0.26;
        let c = wall.at(x + w * rng.range(-0.5, 0.5), mid + h * 0.42, 0.05);
        let positive = |v: Vec3| v3(v.x.abs(), v.y.abs(), v.z.abs());
        let flat = positive(wall.at(0.0, 0.0, 0.03) - wall.at(0.0, 0.0, 0.0));
        let across = positive(wall.r()) * (r * 2.0);
        b.ball(
            c,
            v3(across.x + flat.x, r * 2.0, across.z + flat.z),
            plain,
            sun,
        );
        // 이름표
        let tag = (x + w + 0.12, x + w + 0.30);
        b.slab(
            wall,
            tag,
            (mid - 0.35, mid - 0.24),
            (0.0, 0.012),
            plain,
            TRIM,
        );
    }
}

/// 벽 선반: 옆판과 널 네 장. `(자리, 방향, 길이, 깊이)`
fn shelf(
    b: &mut Builder,
    (at, yaw, long, depth): (Vec3, f32, f32, f32),
    theme: Theme,
    point: Rgb,
    rng: &mut Rng,
) {
    let out = v3(yaw.sin(), 0.0, yaw.cos());
    let wall = Wall::new(at - out * (depth / 2.0 - 0.01), out);
    let half = long / 2.0;
    let deep = depth - 0.02;
    let back = point.map(|c| c * 0.55 + 0.35);
    b.slab(
        &wall,
        (-half, half),
        (0.0, 1.95),
        (0.0, 0.03),
        Material::Plain,
        back,
    );
    let parts = (long / 1.45).round().max(1.0) as i32;
    for i in 0..=parts {
        let u = -half + 0.02 + (long - 0.04) * i as f32 / parts as f32;
        b.slab(
            &wall,
            (u - 0.02, u + 0.02),
            (0.0, 1.98),
            (0.0, deep),
            Material::Wood,
            OAK,
        );
    }
    b.slab(
        &wall,
        (-half, half),
        (0.0, 0.12),
        (0.0, deep),
        Material::Wood,
        OAK,
    );
    for (row, y) in [0.12f32, 0.60, 1.06, 1.50].into_iter().enumerate() {
        let lip = (y - 0.035, y);
        if row > 0 {
            b.slab(&wall, (-half, half), lip, (0.0, deep), Material::Wood, OAK);
        }
        for i in 0..parts {
            let bay = (long - 0.04) / parts as f32;
            let from = -half + 0.02 + bay * i as f32 + 0.07;
            goods(
                b,
                theme,
                row + i as usize,
                from,
                from + bay - 0.14,
                rng,
                |u, w| (wall.at(u, y, 0.06 + w * (deep - 0.12)), wall.r(), out),
            );
        }
    }
    b.slab(
        &wall,
        (-half, half),
        (1.94, 1.98),
        (0.0, deep),
        Material::Wood,
        OAK,
    );
}

/// 가운데 낮은 진열대: 비스듬한 상자 둘
fn stand(b: &mut Builder, at: Vec3, theme: Theme, point: Rgb, rng: &mut Rng) {
    let (w, d) = STAND;
    b.block(
        at + Vec3::Y * 0.33,
        v3(w - 0.1, 0.66, d - 0.1),
        Material::Plain,
        point,
    );
    b.block(at + Vec3::Y * 0.69, v3(w, 0.06, d), Material::Wood, OAK);
    for (row, z) in [(0usize, 0.36f32), (1, -0.02)] {
        goods(
            b,
            theme,
            row,
            -w / 2.0 + 0.08,
            w / 2.0 - 0.08,
            rng,
            |u, k| {
                let p = at + v3(u, 0.72, z - 0.34 * (1.0 - k));
                (p, Vec3::X, Vec3::Z)
            },
        );
    }
}

/// 한 칸에 물건을 늘어놓는다. `place(옆, 앞뒤 0~1)` → (자리, 옆 방향, 앞 방향)
fn goods(
    b: &mut Builder,
    theme: Theme,
    kind: usize,
    from: f32,
    to: f32,
    rng: &mut Rng,
    place: impl Fn(f32, f32) -> (Vec3, Vec3, Vec3),
) {
    let plain = Material::Plain;
    let up = Vec3::Y;
    // 물건 하나의 너비마다 하나씩
    let step = match theme {
        Theme::Books => 0.052,
        Theme::Cafe | Theme::Snack | Theme::Mart | Theme::Pharmacy | Theme::Stationery => 0.16,
        Theme::Bakery | Theme::Fruit => 0.21,
        Theme::Clothes => 0.34,
        Theme::Flower => 0.30,
        // 빌딩은 `goods_of`가 가게 물건으로 바꿔 부른다
        _ => 0.34,
    };
    let n = ((to - from) / step).floor().max(1.0) as i32;
    let gay: [Rgb; 6] = [
        [0.84, 0.28, 0.24],
        [0.95, 0.72, 0.26],
        [0.32, 0.60, 0.42],
        [0.26, 0.46, 0.72],
        [0.92, 0.90, 0.84],
        [0.60, 0.38, 0.62],
    ];
    let cloth: [Rgb; 6] = [
        [0.72, 0.62, 0.50],
        [0.30, 0.36, 0.48],
        [0.88, 0.84, 0.78],
        [0.62, 0.34, 0.34],
        [0.42, 0.50, 0.42],
        [0.80, 0.66, 0.70],
    ];
    let row_color = *rng.pick(&gay);
    for i in 0..n {
        let u = from + (to - from) * (i as f32 + 0.5) / n as f32;
        let (p, side, front) = place(u, 0.55);
        let boxed = |b: &mut Builder, c: Vec3, w: f32, h: f32, d: f32, color: Rgb| {
            // 가게 벽은 네모 방향으로만 놓이므로 옆 방향이 x인지 z인지만 본다
            let size = if side.x.abs() > 0.5 {
                v3(w, h, d)
            } else {
                v3(d, h, w)
            };
            b.block(c + up * (h / 2.0), size, plain, color);
        };
        match theme {
            Theme::Books => {
                let h = rng.range(0.24, 0.33);
                let lift = if rng.range(0.0, 1.0) < 0.06 {
                    continue;
                } else {
                    0.0
                };
                let c = *rng.pick(&gay);
                let c = c.map(|v| v * 0.75);
                boxed(b, p + up * lift, step * 0.86, h, 0.2, c);
                boxed(
                    b,
                    p + front * 0.101 + up * h * 0.7,
                    step * 0.5,
                    0.02,
                    0.002,
                    TRIM,
                );
            }
            Theme::Cafe if kind.is_multiple_of(2) => {
                let c = if i % 2 == 0 { TRIM } else { row_color };
                b.tube(p, 0.05, 0.10, plain, c);
                b.tube(p + up * 0.085, 0.042, 0.018, plain, [0.16, 0.08, 0.04]);
                b.beam(
                    p + side * 0.05 + up * 0.03,
                    p + side * 0.08 + up * 0.07,
                    0.016,
                    plain,
                    c,
                );
            }
            Theme::Cafe => {
                boxed(b, p, 0.12, 0.24, 0.08, [0.30, 0.18, 0.11]);
                boxed(b, p + front * 0.041 + up * 0.08, 0.08, 0.08, 0.002, TRIM);
            }
            Theme::Bakery => {
                let crust = [0.80, 0.50, 0.22].map(|c| c * rng.range(0.85, 1.12));
                match kind % 3 {
                    0 => {
                        b.ball(p + up * 0.05, v3(0.16, 0.11, 0.16), plain, crust);
                        let glaze = [0.96, 0.80, 0.52];
                        b.ball(p + up * 0.085, v3(0.09, 0.05, 0.09), plain, glaze);
                    }
                    1 => {
                        let (a, c) = (p - front * 0.13, p + front * 0.13);
                        b.beam(a + up * 0.045, c + up * 0.045, 0.075, plain, crust);
                        for k in [-0.07f32, 0.0, 0.07] {
                            let q = p + front * k + up * 0.085;
                            b.ball(q, v3(0.06, 0.02, 0.04), plain, [0.98, 0.84, 0.58]);
                        }
                    }
                    _ => {
                        boxed(b, p, 0.15, 0.10, 0.22, crust);
                        b.ball(p + up * 0.10, v3(0.16, 0.07, 0.22), plain, crust);
                    }
                }
            }
            Theme::Snack if kind.is_multiple_of(2) => {
                b.tube(p, 0.065, 0.06, plain, TRIM);
                b.ball(
                    p + up * 0.06,
                    v3(0.11, 0.05, 0.11),
                    plain,
                    [0.86, 0.26, 0.10],
                );
            }
            Theme::Snack | Theme::Mart | Theme::Pharmacy | Theme::Stationery => {
                let (c, tall) = match theme {
                    Theme::Pharmacy => ([0.95, 0.96, 0.96], rng.range(0.10, 0.18)),
                    _ => (*rng.pick(&gay), rng.range(0.13, 0.24)),
                };
                let mark = match theme {
                    Theme::Pharmacy => [[0.14, 0.56, 0.44], [0.24, 0.50, 0.78]][i as usize % 2],
                    _ => TRIM,
                };
                if (i as usize + kind).is_multiple_of(3) {
                    b.tube(p, 0.045, tall, plain, c);
                    b.tube(p + up * tall, 0.02, 0.03, plain, mark);
                    b.tube(p + up * tall * 0.35, 0.0465, tall * 0.35, plain, mark);
                } else {
                    boxed(b, p, 0.115, tall, 0.12, c);
                    let band = p + front * 0.061 + up * tall * 0.45;
                    boxed(b, band, 0.115, tall * 0.25, 0.002, mark);
                }
            }
            Theme::Flower => {
                let pot = [[0.62, 0.32, 0.20], TRIM][(i as usize + kind) % 2];
                b.tube(p, 0.075, 0.12, plain, pot);
                b.greenery(p + up * 0.11, side, 0.08, 0.17, true, rng);
            }
            Theme::Fruit => {
                let c = [
                    [0.84, 0.16, 0.12],
                    [0.95, 0.55, 0.14],
                    [0.56, 0.72, 0.22],
                    [0.92, 0.80, 0.26],
                ][kind % 4];
                boxed(b, p, 0.19, 0.05, 0.28, [0.70, 0.52, 0.34]);
                for (k, h) in [(-0.4f32, 0.07), (0.8, 0.07), (0.2, 0.12)] {
                    for s in [-0.05f32, 0.05] {
                        let q = p + side * s + front * (k * 0.085) + up * h;
                        b.ball(q, Vec3::splat(rng.range(0.085, 0.098)), plain, c);
                    }
                }
            }
            Theme::Clothes => {
                let c = cloth[(i as usize * 2 + kind) % cloth.len()];
                for k in 0..3 {
                    let shade = 1.0 - 0.10 * k as f32;
                    let q = p + up * (k as f32 * 0.052) + side * rng.range(-0.008, 0.008);
                    boxed(b, q, 0.27, 0.046, 0.24, c.map(|v| v * shade));
                }
            }
            _ => match (i as usize + kind) % 4 {
                0 => {
                    // 꽃병
                    b.ball(p + up * 0.08, v3(0.13, 0.17, 0.13), plain, row_color);
                    b.tube(p + up * 0.13, 0.03, 0.09, plain, row_color);
                }
                1 => {
                    boxed(b, p, 0.24, 0.16, 0.22, [0.74, 0.58, 0.40]);
                    boxed(b, p + front * 0.111 + up * 0.09, 0.09, 0.03, 0.002, TRIM);
                }
                2 => {
                    // 작은 등
                    b.tube(p, 0.05, 0.02, plain, DARK);
                    b.tube(p, 0.01, 0.16, plain, DARK);
                    b.ball(p + up * 0.2, v3(0.16, 0.13, 0.16), plain, [1.0, 0.90, 0.66]);
                }
                _ => {
                    for k in 0..3 {
                        let a = TAU * k as f32 / 3.0;
                        let q = p + side * (a.cos() * 0.05) + front * (a.sin() * 0.05);
                        b.tube(q, 0.04, 0.09 + k as f32 * 0.02, plain, cloth[k + 1]);
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 어떤 가게든 실내가 지어지고, 붙박이가 방 밖으로 나가지 않으며 무겁지 않다
    #[test]
    fn every_plan_makes_a_room() {
        for t in Theme::ALL {
            for seed in [0, 7, 14, 27, 40, 71] {
                let plan = Plan::new(t, seed);
                let (floor, walls) = room(plan);
                let (hx, hz) = plan.half();
                let (lo, hi, count) = floor.extent();
                assert!(lo.x >= -hx - 0.01 && hi.x <= hx + 0.01, "{plan:?}");
                assert!(lo.z >= -hz - 0.01 && hi.z <= hz + 0.01, "{plan:?}");
                assert!(count > 1000 && count < 160_000, "{plan:?}: {count}");
                assert_eq!(walls.len(), 4);
            }
        }
    }
}
