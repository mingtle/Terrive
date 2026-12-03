//! 풍경: 공용 지도(terrive_shared::map)에 모양과 색을 입힌다.
//! 바깥 마을(나무, 길, 건물)과 건물 실내(바닥, 벽, 가구)를 만든다. 모든 엔티티에 구역 표시가 붙는다.

use std::f32::consts::FRAC_PI_4;

use terrive_core::ecs::World;
use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshId, Rgb};
use terrive_shared::components::{InZone, Transform};
use terrive_shared::map::{
    Building, BuildingKind, Furniture, FurnitureKind, HOME, INTERIOR_WALL_HEIGHT, OFFICE, OUTDOOR,
    WorldMap, ZoneId, ZoneKind,
};
use terrive_shared::worldgen::{Prop, PropKind};

use crate::Meshes;
use crate::components::{Model, Part};

const GRASS: Rgb = [0.36, 0.66, 0.24];
const ROAD: Rgb = [0.86, 0.80, 0.66];
const LEAF_GREENS: [Rgb; 4] = [
    [0.22, 0.58, 0.20],
    [0.35, 0.70, 0.22],
    [0.18, 0.50, 0.30],
    [0.55, 0.75, 0.20],
];
const BLOSSOMS: [Rgb; 2] = [[1.00, 0.62, 0.75], [1.00, 0.80, 0.55]];
const FLOWERS: [Rgb; 4] = [
    [1.00, 0.85, 0.20],
    [1.00, 0.45, 0.55],
    [0.70, 0.55, 1.00],
    [1.00, 1.00, 0.95],
];
const TRUNK: Rgb = [0.45, 0.28, 0.16];
const ROCK: Rgb = [0.58, 0.58, 0.66];

const WALLS: [Rgb; 5] = [
    [0.93, 0.92, 0.86],
    [1.00, 0.86, 0.70],
    [0.72, 0.90, 0.80],
    [0.98, 0.80, 0.82],
    [0.80, 0.84, 1.00],
];
const ROOFS: [Rgb; 5] = [
    [0.35, 0.42, 0.55],
    [0.85, 0.40, 0.30],
    [0.25, 0.55, 0.55],
    [0.95, 0.60, 0.25],
    [0.45, 0.40, 0.75],
];
const WINDOW: Rgb = [0.55, 0.80, 1.00];
const DOOR: Rgb = [0.50, 0.32, 0.20];
const MAT: Rgb = [0.75, 0.25, 0.25];

const FLOOR: Rgb = [0.88, 0.74, 0.55];
const CARPET: Rgb = [0.55, 0.68, 0.85];
const INNER_WALL: Rgb = [0.97, 0.95, 0.90];
const DESK: Rgb = [0.95, 0.88, 0.75];
const DESK_LEG: Rgb = [0.40, 0.40, 0.45];
const MONITOR: Rgb = [0.16, 0.17, 0.22];
const SCREEN: Rgb = [0.55, 0.85, 1.00];
const CHAIRS: [Rgb; 3] = [[0.30, 0.55, 0.90], [0.95, 0.55, 0.35], [0.40, 0.75, 0.50]];
const POT: Rgb = [0.80, 0.45, 0.30];
const SOFA: Rgb = [0.55, 0.45, 0.80];
const COUNTER: Rgb = [0.60, 0.42, 0.30];
const HOME_FLOOR: Rgb = [0.80, 0.62, 0.44];
const HOME_WALL: Rgb = [1.00, 0.93, 0.84];
const WOOD: Rgb = [0.62, 0.42, 0.26];
const RUG: Rgb = [0.92, 0.55, 0.50];
const LAMP_SHADE: Rgb = [1.00, 0.92, 0.62];
const BOOKS: [Rgb; 4] = [
    [0.85, 0.35, 0.35],
    [0.35, 0.55, 0.85],
    [0.95, 0.80, 0.35],
    [0.45, 0.70, 0.45],
];
const BEDDING: Rgb = [0.65, 0.80, 0.98];
const PILLOW: Rgb = [1.0, 1.0, 1.0];

fn part(mesh: MeshId, pos: Vec3, scale: Vec3, color: Rgb, outline: bool) -> Part {
    Part {
        mesh,
        local: Mat4::from_trs(pos, 0.0, scale),
        color,
        outline,
    }
}

fn spawn_model(world: &mut World, zone: u16, transform: Transform, parts: Vec<Part>) {
    world.spawn_with((transform, Model { parts }, InZone(zone)));
}

/// 집에 놓인 가구들을 엔티티로 만든다 (Decor 표시가 붙는다)
pub fn spawn_decor(
    world: &mut World,
    zone: ZoneId,
    pieces: &[terrive_shared::home::DecorPiece],
    meshes: &Meshes,
) -> Vec<terrive_core::ecs::Entity> {
    let mut out = Vec::new();
    for p in pieces {
        let Some(shape) = terrive_shared::items::item(p.item).and_then(|d| d.furniture) else {
            continue;
        };
        let f = Furniture {
            zone,
            kind: shape.kind,
            position: p.position(),
            yaw: p.yaw,
            width: shape.width,
            depth: shape.depth,
        };
        let transform = Transform::at(f.position).with_yaw(f.yaw);
        out.push(world.spawn_with((
            transform,
            Model {
                parts: furniture_parts(&f, meshes),
            },
            InZone(zone),
            crate::components::Decor(p.id),
        )));
    }
    out
}

pub fn spawn(world: &mut World, map: &WorldMap, meshes: &Meshes) {
    // 바깥: 잔디, 길, 나무, 건물
    spawn_model(
        world,
        OUTDOOR,
        Transform::default(),
        vec![part(meshes.plane, Vec3::ZERO, Vec3::ONE, GRASS, false)],
    );
    for (i, r) in map.roads.iter().enumerate() {
        // 겹치는 길이 깜빡이지 않도록 높이를 조금씩 다르게
        let y = 0.02 + i as f32 * 0.005;
        spawn_model(
            world,
            OUTDOOR,
            Transform::at(r.center()),
            vec![part(
                meshes.quad,
                Vec3::Y * y,
                Vec3::new(r.width(), 1.0, r.depth()),
                ROAD,
                false,
            )],
        );
    }
    for prop in &map.props {
        let transform = Transform::at(prop.position).with_yaw(prop.yaw);
        spawn_model(world, OUTDOOR, transform, prop_parts(prop, meshes));
    }
    for b in &map.buildings {
        spawn_model(
            world,
            OUTDOOR,
            Transform::at(b.footprint.center()),
            building_parts(b, meshes),
        );
    }

    // 실내: 바닥, 낮은 벽, 가구. 집(HOME 틀)은 사람마다 따로지만 방 모양은 하나만 만든다.
    for zone in map.zones.iter().filter(|z| z.kind == ZoneKind::Indoor) {
        spawn_model(
            world,
            zone.id,
            Transform::default(),
            room_parts(zone.id, zone.half_x, zone.half_z, meshes),
        );
    }
    for f in &map.furniture {
        let transform = Transform::at(f.position).with_yaw(f.yaw);
        spawn_model(world, f.zone, transform, furniture_parts(f, meshes));
    }
}

fn prop_parts(prop: &Prop, meshes: &Meshes) -> Vec<Part> {
    let s = prop.size;
    match &prop.kind {
        PropKind::RoundTree { leaf, blossom } => {
            let leaf = if *blossom {
                BLOSSOMS[*leaf as usize % BLOSSOMS.len()]
            } else {
                LEAF_GREENS[*leaf as usize % LEAF_GREENS.len()]
            };
            let trunk_h = 1.6 * s;
            let crown = 2.4 * s;
            vec![
                part(
                    meshes.cube,
                    Vec3::Y * (trunk_h * 0.5),
                    Vec3::new(0.35 * s, trunk_h, 0.35 * s),
                    TRUNK,
                    true,
                ),
                part(
                    meshes.sphere,
                    Vec3::Y * (trunk_h + crown * 0.35),
                    Vec3::splat(crown),
                    leaf,
                    true,
                ),
                part(
                    meshes.sphere,
                    Vec3::new(crown * 0.35, trunk_h + crown * 0.15, 0.0),
                    Vec3::splat(crown * 0.65),
                    leaf,
                    true,
                ),
            ]
        }
        PropKind::Pine { leaf } => {
            let green = LEAF_GREENS[*leaf as usize % LEAF_GREENS.len()];
            let mut parts = vec![part(
                meshes.cube,
                Vec3::Y * (0.5 * s),
                Vec3::new(0.3 * s, s, 0.3 * s),
                TRUNK,
                true,
            )];
            for (i, (w, h)) in [(2.2, 1.8), (1.7, 1.5), (1.1, 1.3)].into_iter().enumerate() {
                parts.push(part(
                    meshes.cone,
                    Vec3::Y * (s * (0.8 + i as f32 * 0.95)),
                    Vec3::new(w * s, h * s, w * s),
                    green,
                    true,
                ));
            }
            parts
        }
        PropKind::Rock => vec![part(
            meshes.sphere,
            Vec3::Y * (0.15 * s),
            Vec3::new(1.3 * s, 0.8 * s, s),
            ROCK,
            true,
        )],
        PropKind::Flowers { color, offsets } => {
            let color = FLOWERS[*color as usize % FLOWERS.len()];
            offsets
                .iter()
                .map(|o| part(meshes.sphere, *o, Vec3::splat(0.22), color, false))
                .collect()
        }
    }
}

/// 건물 겉모습. 좌표는 건물 바닥 중심 기준.
fn building_parts(b: &Building, meshes: &Meshes) -> Vec<Part> {
    let (w, d, h) = (b.footprint.width(), b.footprint.depth(), b.height);
    let wall = WALLS[b.color as usize % WALLS.len()];
    let roof = ROOFS[b.color as usize % ROOFS.len()];
    let center = b.footprint.center();
    let mut parts = vec![part(
        meshes.cube,
        Vec3::Y * (h / 2.0),
        Vec3::new(w, h, d),
        wall,
        true,
    )];

    // 지붕: 회사는 평평한 옥상, 집과 가게는 네모뿔 지붕
    match b.kind {
        BuildingKind::Office => {
            parts.push(part(
                meshes.cube,
                Vec3::Y * (h + 0.25),
                Vec3::new(w + 0.6, 0.5, d + 0.6),
                roof,
                true,
            ));
        }
        BuildingKind::House | BuildingKind::Shop => {
            // 4각 원뿔을 45° 돌리면 밑면이 정사각형 (반변 0.3536)
            let k = 1.0 / std::f32::consts::FRAC_1_SQRT_2;
            parts.push(Part {
                mesh: meshes.pyramid,
                local: Mat4::from_translation(Vec3::Y * h)
                    * Mat4::from_scale(Vec3::new((w + 1.0) * k, h * 0.6, (d + 1.0) * k))
                    * Mat4::from_rotation_y(FRAC_PI_4),
                color: roof,
                outline: true,
            });
        }
    }

    // 문과 창문 (문은 door_side 쪽 벽에)
    let s = b.door_side;
    let face = s * (d / 2.0);
    let door_x = b.door_x - center.x;
    parts.push(part(
        meshes.cube,
        Vec3::new(door_x, 1.1, face + s * 0.06),
        Vec3::new(1.5, 2.2, 0.12),
        DOOR,
        true,
    ));
    if b.interior.is_some() {
        // 들어갈 수 있는 문 앞에는 매트
        parts.push(part(
            meshes.quad,
            Vec3::new(door_x, 0.05, face + s * 0.9),
            Vec3::new(2.4, 1.0, 1.4),
            MAT,
            false,
        ));
    }
    let floors = (h / 3.2).floor().max(1.0) as i32;
    let columns = ((w - 2.0) / 2.6).floor().max(1.0) as i32;
    for f in 0..floors {
        let y = 1.6 + f as f32 * 3.2 + if f == 0 { 0.2 } else { 0.0 };
        for c in 0..columns {
            let x = -w / 2.0 + 1.3 + (c as f32 + 0.5) * (w - 2.6) / columns as f32;
            for side in [-1.0f32, 1.0] {
                // 1층 문 자리는 비운다
                if f == 0 && side == s && (x - door_x).abs() < 1.6 {
                    continue;
                }
                parts.push(part(
                    meshes.cube,
                    Vec3::new(x, y, side * (d / 2.0 + 0.04)),
                    Vec3::new(1.2, 1.2, 0.08),
                    WINDOW,
                    true,
                ));
            }
        }
    }
    parts
}

/// 실내 바닥과 위에서 들여다볼 수 있게 낮게 자른 벽. 남쪽 벽 가운데에 출입문 자리.
fn room_parts(zone: ZoneId, hx: f32, hz: f32, meshes: &Meshes) -> Vec<Part> {
    let t = 0.3;
    let wh = INTERIOR_WALL_HEIGHT;
    let gap = 1.3;
    let home = zone == HOME;
    let mut parts = vec![part(
        meshes.quad,
        Vec3::Y * 0.01,
        Vec3::new(hx * 2.0, 1.0, hz * 2.0),
        if home { HOME_FLOOR } else { FLOOR },
        false,
    )];
    if zone == OFFICE {
        // 책상 구역 카펫
        for x in [-6.25, 6.25] {
            parts.push(part(
                meshes.quad,
                Vec3::new(x, 0.02, -0.5),
                Vec3::new(6.5, 1.0, 8.5),
                CARPET,
                false,
            ));
        }
    }
    let wall_color = if home { HOME_WALL } else { INNER_WALL };
    let mut wall = |pos: Vec3, size: Vec3| {
        parts.push(part(meshes.cube, pos, size, wall_color, true));
    };
    wall(
        Vec3::new(0.0, wh / 2.0, -hz - t / 2.0),
        Vec3::new(hx * 2.0 + t * 2.0, wh, t),
    );
    wall(
        Vec3::new(-hx - t / 2.0, wh / 2.0, 0.0),
        Vec3::new(t, wh, hz * 2.0),
    );
    wall(
        Vec3::new(hx + t / 2.0, wh / 2.0, 0.0),
        Vec3::new(t, wh, hz * 2.0),
    );
    let seg = hx - gap;
    for side in [-1.0f32, 1.0] {
        wall(
            Vec3::new(side * (gap + seg / 2.0 + t / 2.0), wh / 2.0, hz + t / 2.0),
            Vec3::new(seg + t, wh, t),
        );
    }
    // 출입문 매트
    parts.push(part(
        meshes.quad,
        Vec3::new(0.0, 0.03, hz - 0.8),
        Vec3::new(2.4, 1.0, 1.4),
        MAT,
        false,
    ));
    parts
}

/// 가구 모양. 좌표는 가구 중심 기준 (가구의 yaw로 함께 돈다).
pub fn furniture_parts(f: &Furniture, meshes: &Meshes) -> Vec<Part> {
    let (w, d) = (f.width, f.depth);
    let c = |pos: Vec3, size: Vec3, color: Rgb| part(meshes.cube, pos, size, color, true);
    let pick = ((f.position.x * 7.0 + f.position.z * 3.0).abs() as usize) % CHAIRS.len();
    match f.kind {
        FurnitureKind::Desk => vec![
            c(Vec3::Y * 0.74, Vec3::new(w, 0.07, d), DESK),
            c(
                Vec3::new(-w / 2.0 + 0.05, 0.36, 0.0),
                Vec3::new(0.06, 0.72, d * 0.9),
                DESK_LEG,
            ),
            c(
                Vec3::new(w / 2.0 - 0.05, 0.36, 0.0),
                Vec3::new(0.06, 0.72, d * 0.9),
                DESK_LEG,
            ),
            // 모니터 (책상 북쪽 가장자리, 의자 쪽을 향함)
            c(
                Vec3::new(0.0, 1.08, -d * 0.25),
                Vec3::new(0.7, 0.42, 0.05),
                MONITOR,
            ),
            part(
                meshes.cube,
                Vec3::new(0.0, 1.08, -d * 0.25 + 0.03),
                Vec3::new(0.62, 0.34, 0.01),
                SCREEN,
                false,
            ),
            c(
                Vec3::new(0.0, 0.82, -d * 0.25),
                Vec3::new(0.08, 0.14, 0.08),
                MONITOR,
            ),
        ],
        FurnitureKind::Chair => {
            let color = CHAIRS[pick];
            vec![
                c(Vec3::Y * 0.45, Vec3::new(0.5, 0.1, 0.5), color),
                // 등받이는 의자 뒤쪽(-z)
                c(
                    Vec3::new(0.0, 0.78, -0.22),
                    Vec3::new(0.5, 0.55, 0.08),
                    color,
                ),
                c(Vec3::Y * 0.2, Vec3::new(0.08, 0.4, 0.08), DESK_LEG),
            ]
        }
        FurnitureKind::MeetingTable => vec![
            c(Vec3::Y * 0.74, Vec3::new(w, 0.08, d), DESK),
            c(Vec3::Y * 0.36, Vec3::new(0.5, 0.72, 0.5), DESK_LEG),
        ],
        FurnitureKind::Counter => vec![
            c(Vec3::Y * 0.5, Vec3::new(w, 1.0, d), COUNTER),
            c(Vec3::Y * 1.03, Vec3::new(w + 0.1, 0.06, d + 0.1), DESK),
        ],
        FurnitureKind::Sofa => vec![
            c(Vec3::Y * 0.22, Vec3::new(w, 0.44, d), SOFA),
            c(
                Vec3::new(0.0, 0.6, -d / 2.0 + 0.12),
                Vec3::new(w, 0.55, 0.24),
                SOFA,
            ),
            c(
                Vec3::new(-w / 2.0 + 0.12, 0.4, 0.0),
                Vec3::new(0.24, 0.4, d),
                SOFA,
            ),
            c(
                Vec3::new(w / 2.0 - 0.12, 0.4, 0.0),
                Vec3::new(0.24, 0.4, d),
                SOFA,
            ),
        ],
        FurnitureKind::Table => vec![
            c(Vec3::Y * 0.72, Vec3::new(w, 0.07, d), WOOD),
            c(
                Vec3::new(-w / 2.0 + 0.08, 0.35, -d / 2.0 + 0.08),
                Vec3::new(0.07, 0.7, 0.07),
                WOOD,
            ),
            c(
                Vec3::new(w / 2.0 - 0.08, 0.35, -d / 2.0 + 0.08),
                Vec3::new(0.07, 0.7, 0.07),
                WOOD,
            ),
            c(
                Vec3::new(-w / 2.0 + 0.08, 0.35, d / 2.0 - 0.08),
                Vec3::new(0.07, 0.7, 0.07),
                WOOD,
            ),
            c(
                Vec3::new(w / 2.0 - 0.08, 0.35, d / 2.0 - 0.08),
                Vec3::new(0.07, 0.7, 0.07),
                WOOD,
            ),
        ],
        FurnitureKind::Rug => vec![
            part(
                meshes.quad,
                Vec3::Y * 0.025,
                Vec3::new(w, 1.0, d),
                RUG,
                false,
            ),
            part(
                meshes.quad,
                Vec3::Y * 0.03,
                Vec3::new(w * 0.7, 1.0, d * 0.6),
                PILLOW,
                false,
            ),
        ],
        FurnitureKind::Lamp => vec![
            c(Vec3::Y * 0.04, Vec3::new(0.35, 0.08, 0.35), WOOD),
            c(Vec3::Y * 0.65, Vec3::new(0.05, 1.2, 0.05), DESK_LEG),
            part(
                meshes.cone,
                Vec3::Y * 1.35,
                Vec3::new(0.55, 0.4, 0.55),
                LAMP_SHADE,
                true,
            ),
        ],
        FurnitureKind::Bookshelf => {
            let mut v = vec![c(Vec3::Y * 0.9, Vec3::new(w, 1.8, d), WOOD)];
            for (row, y) in [0.35f32, 0.95, 1.5].into_iter().enumerate() {
                for i in 0..4 {
                    v.push(part(
                        meshes.cube,
                        Vec3::new(-w / 2.0 + 0.2 + i as f32 * 0.26, y, d / 2.0 + 0.01),
                        Vec3::new(0.2, 0.4, 0.05),
                        BOOKS[(i + row) % BOOKS.len()],
                        false,
                    ));
                }
            }
            v
        }
        FurnitureKind::Bed => vec![
            c(Vec3::Y * 0.2, Vec3::new(w, 0.4, d), WOOD),
            c(
                Vec3::new(0.0, 0.48, 0.1),
                Vec3::new(w - 0.1, 0.16, d - 0.4),
                BEDDING,
            ),
            c(
                Vec3::new(0.0, 0.5, -d / 2.0 + 0.3),
                Vec3::new(w * 0.7, 0.14, 0.35),
                PILLOW,
            ),
            c(
                Vec3::new(0.0, 0.65, -d / 2.0 + 0.04),
                Vec3::new(w, 0.9, 0.08),
                WOOD,
            ),
        ],
        FurnitureKind::Plant => vec![
            c(Vec3::Y * 0.25, Vec3::new(0.45, 0.5, 0.45), POT),
            part(
                meshes.sphere,
                Vec3::Y * 0.95,
                Vec3::splat(0.95),
                LEAF_GREENS[1],
                true,
            ),
        ],
    }
}
