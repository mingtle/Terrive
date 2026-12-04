//! 풍경: 공용 지도(terrive_shared::map)에 모양과 색을 입힌다.
//! 바깥 마을(나무, 길, 건물)과 건물 실내(바닥, 벽, 가구)를 만든다. 모든 엔티티에 구역 표시가 붙는다.

use std::f32::consts::{FRAC_PI_4, PI};

use terrive_core::ecs::World;
use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshId, Rgb, Surface};
use terrive_shared::components::{InZone, Transform};
use terrive_shared::map::{
    Building, BuildingKind, Furniture, FurnitureKind, HOME, INTERIOR_WALL_HEIGHT, OFFICE, OUTDOOR,
    WorldMap, ZoneId, ZoneKind,
};
use terrive_shared::map::{FISHING_STALL, SEED_STALL};
use terrive_shared::play::{FIELD, GOAL_WIDTH, POND_CENTER, POND_RADIUS};
use terrive_shared::worldgen::{Prop, PropKind};

use crate::Meshes;
use crate::components::{Model, NightLight, Part};
use crate::models::Models;

/// 사진 재질 위에 곱하는 색 (텍스처가 이미 제 색을 가진다)
const GRASS: Rgb = [0.78, 1.00, 0.55];
const ROAD: Rgb = [1.00, 0.97, 0.92];
const LEAF_GREENS: [Rgb; 4] = [
    [0.09, 0.22, 0.05],
    [0.14, 0.28, 0.06],
    [0.07, 0.19, 0.08],
    [0.20, 0.32, 0.07],
];
const FLOWERS: [Rgb; 4] = [
    [1.00, 0.85, 0.20],
    [1.00, 0.45, 0.55],
    [0.70, 0.55, 1.00],
    [1.00, 1.00, 0.95],
];
const TRUNK: Rgb = [0.85, 0.75, 0.65];
const ROCK: Rgb = [0.95, 0.95, 0.95];

// 실제 집처럼 차분한 색: 흰 회벽, 크림, 모래색, 옅은 회색, 옅은 세이지
const WALLS: [Rgb; 5] = [
    [0.95, 0.94, 0.90],
    [0.93, 0.87, 0.76],
    [0.84, 0.78, 0.68],
    [0.80, 0.81, 0.80],
    [0.80, 0.85, 0.78],
];
// 지붕: 짙은 회색, 테라코타, 짙은 갈색, 청회색, 짙은 녹색
const ROOFS: [Rgb; 5] = [
    [0.30, 0.31, 0.33],
    [0.72, 0.38, 0.26],
    [0.36, 0.27, 0.22],
    [0.34, 0.40, 0.46],
    [0.26, 0.36, 0.30],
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
const EYE_DARK: Rgb = [0.12, 0.12, 0.15];
const SOFA: Rgb = [0.55, 0.45, 0.80];
const COUNTER: Rgb = [0.60, 0.42, 0.30];
const HOME_FLOOR: Rgb = [0.80, 0.62, 0.44];
const HOME_WALL: Rgb = [1.00, 0.93, 0.84];
const WOOD: Rgb = [0.62, 0.42, 0.26];
const RUG: Rgb = [0.92, 0.55, 0.50];
const LAMP_POST: Rgb = [0.25, 0.27, 0.33];
const LAMP_LIGHT: Rgb = [1.00, 0.93, 0.70];
const LAMP_SHADE: Rgb = [1.00, 0.92, 0.62];
const BOOKS: [Rgb; 4] = [
    [0.85, 0.35, 0.35],
    [0.35, 0.55, 0.85],
    [0.95, 0.80, 0.35],
    [0.45, 0.70, 0.45],
];
const BEDDING: Rgb = [0.65, 0.80, 0.98];
const PILLOW: Rgb = [1.0, 1.0, 1.0];
const WATER: Rgb = [0.30, 0.62, 0.92];
const WATER_DEEP: Rgb = [0.20, 0.48, 0.85];
const SAND: Rgb = [0.90, 0.82, 0.62];
const REED: Rgb = [0.45, 0.62, 0.25];
const AWNING: [Rgb; 2] = [[0.95, 0.40, 0.35], [1.0, 1.0, 1.0]];
const SEED_AWNING: [Rgb; 2] = [[0.45, 0.75, 0.35], [1.0, 0.97, 0.85]];
const PITCH: Rgb = [0.42, 0.74, 0.30];
const LINE_WHITE: Rgb = [0.97, 0.97, 0.95];
const GOAL_POST: Rgb = [0.98, 0.98, 0.98];
const LANTERNS: [Rgb; 4] = [
    [1.00, 0.45, 0.45],
    [1.00, 0.82, 0.35],
    [0.55, 0.85, 1.00],
    [0.80, 0.60, 1.00],
];
const POLE: Rgb = [0.40, 0.30, 0.25];

fn part(mesh: MeshId, pos: Vec3, scale: Vec3, color: Rgb, outline: bool) -> Part {
    Part {
        mesh,
        local: Mat4::from_trs(pos, 0.0, scale),
        color,
        outline,
        night: NightLight::None,
        surface: terrive_render::Surface::Solid,
        material: terrive_render::Material::Plain,
    }
}

/// 연못: 모래 둑, 물, 가운데 더 깊은 물, 갈대
fn pond_parts(meshes: &Meshes) -> Vec<Part> {
    let r = POND_RADIUS;
    let mut parts = vec![
        part(
            meshes.sphere,
            Vec3::Y * -0.02,
            Vec3::new((r + 0.8) * 2.0, 0.1, (r + 0.8) * 2.0),
            SAND,
            false,
        )
        .material(terrive_render::Material::Sand),
        part(
            meshes.sphere,
            Vec3::Y * 0.0,
            Vec3::new(r * 2.0, 0.12, r * 2.0),
            WATER,
            false,
        )
        .surface(Surface::Water),
        part(
            meshes.sphere,
            Vec3::Y * 0.01,
            Vec3::new(r * 1.1, 0.12, r * 1.1),
            WATER_DEEP,
            false,
        )
        .surface(Surface::Water),
    ];
    for i in 0..9 {
        let a = i as f32 * 0.7 + 2.2;
        let at = Vec3::new(a.cos() * (r + 0.3), 0.45, a.sin() * (r + 0.3));
        if i % 3 == 1 {
            continue;
        }
        for k in 0..3 {
            parts.push(
                part(
                    meshes.cube,
                    at + Vec3::new(k as f32 * 0.15 - 0.15, k as f32 * 0.08, 0.0),
                    Vec3::new(0.06, 0.9 + k as f32 * 0.15, 0.06),
                    REED,
                    true,
                )
                .surface(Surface::Foliage),
            );
        }
    }
    parts
}

/// 낚시터 매점 가판대: 계산대와 줄무늬 차양
/// 가판대에 올려 둔 물건 모양
enum Goods {
    Fish,
    Seeds,
}

fn stall_parts(meshes: &Meshes, awning: [Rgb; 2], goods: Goods) -> Vec<Part> {
    let mut parts = vec![
        part(
            meshes.cube,
            Vec3::Y * 0.5,
            Vec3::new(2.0, 1.0, 1.2),
            COUNTER,
            true,
        ),
        part(
            meshes.cube,
            Vec3::new(-0.9, 1.2, -0.5),
            Vec3::new(0.1, 2.4, 0.1),
            POLE,
            true,
        ),
        part(
            meshes.cube,
            Vec3::new(0.9, 1.2, -0.5),
            Vec3::new(0.1, 2.4, 0.1),
            POLE,
            true,
        ),
    ];
    for i in 0..5 {
        parts.push(part(
            meshes.cube,
            Vec3::new(-0.8 + i as f32 * 0.4, 2.35, -0.2),
            Vec3::new(0.4, 0.1, 1.6),
            awning[i % 2],
            true,
        ));
    }
    match goods {
        // 나무 상자 위 물고기 모형
        Goods::Fish => parts.push(part(
            meshes.sphere,
            Vec3::new(0.3, 1.1, 0.0),
            Vec3::new(0.5, 0.18, 0.2),
            WATER_DEEP,
            true,
        )),
        // 씨앗 봉투와 작은 화분
        Goods::Seeds => {
            for (i, color) in LANTERNS.iter().enumerate() {
                parts.push(part(
                    meshes.cube,
                    Vec3::new(-0.7 + i as f32 * 0.3, 1.15, 0.1),
                    Vec3::new(0.22, 0.3, 0.05),
                    *color,
                    true,
                ));
            }
            parts.push(part(
                meshes.cube,
                Vec3::new(0.55, 1.12, 0.0),
                Vec3::new(0.3, 0.24, 0.3),
                POT,
                true,
            ));
            parts.push(part(
                meshes.sphere,
                Vec3::new(0.55, 1.35, 0.0),
                Vec3::splat(0.35),
                LEAF_GREENS[1],
                true,
            ));
        }
    }
    parts
}

/// 운동장: 잔디, 흰 선, 양쪽 골대
fn field_parts(meshes: &Meshes) -> Vec<Part> {
    let (w, d) = (FIELD.width(), FIELD.depth());
    let line = 0.12;
    let mut parts = vec![
        part(
            meshes.quad,
            Vec3::Y * 0.015,
            Vec3::new(w, 1.0, d),
            PITCH,
            false,
        ),
        // 테두리와 가운데 선
        part(
            meshes.quad,
            Vec3::new(0.0, 0.02, -d / 2.0),
            Vec3::new(w, 1.0, line),
            LINE_WHITE,
            false,
        ),
        part(
            meshes.quad,
            Vec3::new(0.0, 0.02, d / 2.0),
            Vec3::new(w, 1.0, line),
            LINE_WHITE,
            false,
        ),
        part(
            meshes.quad,
            Vec3::new(-w / 2.0, 0.02, 0.0),
            Vec3::new(line, 1.0, d),
            LINE_WHITE,
            false,
        ),
        part(
            meshes.quad,
            Vec3::new(w / 2.0, 0.02, 0.0),
            Vec3::new(line, 1.0, d),
            LINE_WHITE,
            false,
        ),
        part(
            meshes.quad,
            Vec3::new(0.0, 0.02, 0.0),
            Vec3::new(line, 1.0, d),
            LINE_WHITE,
            false,
        ),
        part(
            meshes.sphere,
            Vec3::Y * 0.0,
            Vec3::new(3.0, 0.05, 3.0),
            LINE_WHITE,
            false,
        ),
        part(
            meshes.sphere,
            Vec3::Y * 0.005,
            Vec3::new(2.7, 0.06, 2.7),
            PITCH,
            false,
        ),
    ];
    let g = GOAL_WIDTH / 2.0;
    for side in [-1.0f32, 1.0] {
        let x = side * (w / 2.0 + 0.3);
        for z in [-g, g] {
            parts.push(part(
                meshes.cube,
                Vec3::new(x, 0.75, z),
                Vec3::new(0.12, 1.5, 0.12),
                GOAL_POST,
                true,
            ));
        }
        parts.push(part(
            meshes.cube,
            Vec3::new(x, 1.5, 0.0),
            Vec3::new(0.12, 0.12, GOAL_WIDTH + 0.12),
            GOAL_POST,
            true,
        ));
    }
    parts
}

/// 축구공: 흰 공에 검은 점
fn ball_parts(meshes: &Meshes) -> Vec<Part> {
    let r = terrive_shared::play::BALL_RADIUS;
    let mut parts = vec![part(
        meshes.sphere,
        Vec3::ZERO,
        Vec3::splat(r * 2.0),
        LINE_WHITE,
        true,
    )];
    for (x, y, z) in [
        (1.0, 0.3, 0.0),
        (-0.6, 0.5, 0.6),
        (0.0, -0.2, -1.0),
        (-0.5, 0.8, -0.4),
    ] {
        let n = Vec3::new(x, y, z).normalize();
        parts.push(part(
            meshes.sphere,
            n * (r * 0.92),
            Vec3::splat(r * 0.55),
            EYE_DARK,
            false,
        ));
    }
    parts
}

/// 저녁 축제 장식: 광장 둘레의 기둥과 등불 (축제 시간에만 그린다)
pub fn festival_draws(meshes: &Meshes, time: f32, out: &mut Vec<terrive_render::Draw>) {
    use terrive_shared::play::{PLAZA_CENTER, PLAZA_RADIUS};
    let count = 10;
    let mut tops = Vec::new();
    for i in 0..count {
        let a = i as f32 / count as f32 * std::f32::consts::TAU + 0.3;
        let at = PLAZA_CENTER + Vec3::new(a.cos(), 0.0, a.sin()) * PLAZA_RADIUS;
        out.push(terrive_render::Draw {
            mesh: meshes.cube,
            transform: Mat4::from_trs(at + Vec3::Y * 1.6, 0.0, Vec3::new(0.12, 3.2, 0.12)),
            color: POLE,
            outline: true,
            glow: 0.0,
            surface: terrive_render::Surface::Solid,
            material: terrive_render::Material::Plain,
        });
        tops.push(at + Vec3::Y * 3.1);
    }
    // 기둥 사이에 줄을 걸고 등불을 단다 (살랑살랑)
    for i in 0..count {
        let (a, b) = (tops[i], tops[(i + 1) % count]);
        for k in 1..4 {
            let f = k as f32 / 4.0;
            let sag = (f * std::f32::consts::PI).sin() * 0.5;
            let swing = (time * 1.5 + (i * 4 + k) as f32).sin() * 0.05;
            let p = a.lerp(b, f) - Vec3::Y * (sag + 0.25) + Vec3::X * swing;
            out.push(terrive_render::Draw {
                mesh: meshes.sphere,
                transform: Mat4::from_trs(p, 0.0, Vec3::new(0.38, 0.45, 0.38)),
                color: LANTERNS[(i + k) % LANTERNS.len()],
                outline: true,
                glow: 0.9,
                surface: terrive_render::Surface::Solid,
                material: terrive_render::Material::Plain,
            });
        }
    }
}

/// 가로등: 짙은 기둥, 위에 등갓과 불빛
fn street_lamp_parts(meshes: &Meshes) -> Vec<Part> {
    vec![
        part(
            meshes.cube,
            Vec3::Y * 0.1,
            Vec3::new(0.5, 0.2, 0.5),
            LAMP_POST,
            true,
        ),
        part(
            meshes.cube,
            Vec3::Y * 1.8,
            Vec3::new(0.16, 3.6, 0.16),
            LAMP_POST,
            true,
        ),
        part(
            meshes.sphere,
            Vec3::Y * 3.7,
            Vec3::splat(0.55),
            LAMP_LIGHT,
            true,
        )
        .lit_at_night(NightLight::Lamp),
        part(
            meshes.cone,
            Vec3::Y * 4.05,
            Vec3::new(0.75, 0.35, 0.75),
            LAMP_POST,
            true,
        ),
    ]
}

fn spawn_model(world: &mut World, zone: u16, transform: Transform, parts: Vec<Part>) {
    let range = crate::components::ViewRange(crate::components::view_range(&parts));
    world.spawn_with((transform, Model { parts }, InZone(zone), range));
}

fn pond_like_parts(meshes: &Meshes, r: f32) -> Vec<Part> {
    let mut parts = pond_parts(meshes);
    // 연못 모양을 반지름 r로 키운다 (갈대는 그대로 크기, 둘레로 옮긴다)
    let k = r / POND_RADIUS;
    for p in &mut parts {
        let c = &p.local.cols;
        let at = Vec3::new(c[3][0], c[3][1], c[3][2]);
        if p.surface == Surface::Water {
            // 큰 호수는 깊어 더 짙다
            p.color = [p.color[0] * 0.55, p.color[1] * 0.7, p.color[2] * 0.75];
        }
        if p.surface == Surface::Foliage {
            p.local = Mat4::from_translation(
                Vec3::new(at.x * k, 0.0, at.z * k) - Vec3::new(at.x, 0.0, at.z),
            ) * p.local;
        } else {
            p.local = Mat4::from_scale(Vec3::new(k, 1.0, k)) * p.local;
        }
    }
    parts
}

/// 도시 길: 보도, 차도, 가운데 선 (교차로 앞에서 끊긴다), 길 끝의 횡단보도
fn spawn_streets(world: &mut World, map: &WorldMap, meshes: &Meshes) {
    use terrive_render::Material;
    use terrive_shared::city::SIDEWALK;
    for s in &map.streets {
        let c = s.center();
        let along_x = s.width() > s.depth();
        let walk = s.grow(SIDEWALK);
        let mut parts = vec![
            part(
                meshes.quad,
                Vec3::Y * 0.03,
                Vec3::new(walk.width(), 1.0, walk.depth()),
                SIDEWALK_COLOR,
                false,
            )
            .material(Material::Paving),
            part(
                meshes.quad,
                Vec3::Y * 0.045,
                Vec3::new(s.width(), 1.0, s.depth()),
                ASPHALT,
                false,
            )
            .material(Material::Asphalt),
        ];
        let (len, cross) = if along_x {
            (s.width(), s.depth())
        } else {
            (s.depth(), s.width())
        };
        let line = (len - 2.0 * (cross + 6.0)).max(0.0);
        if line > 1.0 {
            let size = if along_x {
                Vec3::new(line, 1.0, 0.18)
            } else {
                Vec3::new(0.18, 1.0, line)
            };
            parts.push(part(meshes.quad, Vec3::Y * 0.055, size, LANE_LINE, false));
        }
        parts.extend(crate::street_furniture::curb_parts(s, &map.streets, meshes));
        spawn_model(world, OUTDOOR, Transform::at(c), parts);
        // 횡단보도: 길 양 끝, 교차로 바로 앞
        for end in [-1.0f32, 1.0] {
            let mut zebra = Vec::new();
            let off = end * (len / 2.0 - cross / 2.0 - 4.5);
            let stripes = (cross / 1.1).floor() as i32;
            for k in 0..stripes {
                let t = -cross / 2.0 + 0.55 + k as f32 * 1.1;
                let (at, size) = if along_x {
                    (Vec3::new(off, 0.06, t), Vec3::new(3.0, 1.0, 0.55))
                } else {
                    (Vec3::new(t, 0.06, off), Vec3::new(0.55, 1.0, 3.0))
                };
                zebra.push(part(meshes.quad, at, size, ZEBRA, false));
            }
            if !zebra.is_empty() {
                world.spawn_with((
                    Transform::at(c),
                    Model { parts: zebra },
                    InZone(OUTDOOR),
                    crate::components::ViewRange(len / 2.0 + 90.0),
                ));
            }
        }
    }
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
        let parts = furniture_parts(&f, meshes, world.try_resource::<Models>());
        out.push(world.spawn_with((
            transform,
            Model { parts },
            InZone(zone),
            crate::components::Decor(p.id),
        )));
    }
    out
}

pub fn spawn(world: &mut World, map: &WorldMap, meshes: &Meshes) {
    // 바깥: 잔디, 길, 나무, 건물
    spawn_model(world, OUTDOOR, Transform::default(), {
        // 땅: 해변 모래밭 앞까지
        let south = terrive_shared::city::BEACH_Z;
        let half = terrive_shared::WORLD_HALF;
        vec![
            part(
                meshes.plane,
                Vec3::new(0.0, 0.0, (south - half) / 2.0),
                Vec3::new(1.0, 1.0, (south + half) / (2.0 * half)),
                GRASS,
                false,
            )
            .material(terrive_render::Material::Grass),
        ]
    });
    // 해변 모래밭과 바다 (수평선까지)
    {
        use terrive_shared::city::{BEACH_Z, SEA_Z};
        let half = terrive_shared::WORLD_HALF;
        let sand_d = SEA_Z - BEACH_Z + 1.0;
        spawn_model(
            world,
            OUTDOOR,
            Transform::default(),
            vec![
                part(
                    meshes.quad,
                    Vec3::new(0.0, 0.01, BEACH_Z - 1.0 + sand_d / 2.0),
                    Vec3::new(half * 2.0 + 6.0, 1.0, sand_d),
                    BEACH_SAND,
                    false,
                )
                .material(terrive_render::Material::Sand),
                // 물가: 젖어서 짙은 모래, 밀려드는 하얀 물거품
                part(
                    meshes.quad,
                    Vec3::new(0.0, 0.015, SEA_Z - 3.0),
                    Vec3::new(half * 2.0 + 6.0, 1.0, 6.0),
                    WET_SAND,
                    false,
                )
                .material(terrive_render::Material::Sand),
                part(
                    meshes.quad,
                    Vec3::new(0.0, 0.035, SEA_Z + 0.35),
                    Vec3::new(half * 2.0 + 6.0, 1.0, 1.1),
                    FOAM,
                    false,
                )
                .surface(Surface::Water),
                part(
                    meshes.quad,
                    Vec3::new(0.0, 0.03, SEA_Z + 1500.0),
                    Vec3::new(4000.0, 1.0, 3000.0),
                    SEA,
                    false,
                )
                .surface(Surface::Water),
            ],
        );
    }
    // 마을 밖 언덕과 먼 산, 언덕 위 숲. 지형 메시는 월드 좌표라 부품 크기로 거리를 재면
    // 마을 가운데에서 75m만 벗어나도 산이 사라진다: 늘 보이게 한다.
    world.spawn_with((
        Transform::default(),
        Model {
            parts: vec![
                part(
                    meshes.terrain,
                    Vec3::ZERO,
                    Vec3::ONE,
                    crate::terrain::HILL_COLOR,
                    false,
                )
                .material(terrive_render::Material::Grass),
            ],
        },
        InZone(OUTDOOR),
        crate::components::ViewRange(100_000.0),
    ));
    // 먼 숲은 산 위에 있어 멀리서도 보여야 한다 (크기는 메시에 있어 부품 크기로는 거리를 못 잰다)
    for (at, parts) in crate::terrain::forest(meshes) {
        world.spawn_with((
            Transform::at(at),
            Model { parts },
            InZone(OUTDOOR),
            crate::components::ViewRange(2500.0),
        ));
    }
    let models = world.try_resource::<Models>();
    let lamp = models
        .and_then(|m| m.street_lamp.parts())
        .unwrap_or_else(|| street_lamp_parts(meshes));
    let fish_stall = models
        .and_then(|m| m.fish_stall.parts())
        .unwrap_or_else(|| stall_parts(meshes, AWNING, Goods::Fish));
    let seed_stall = models
        .and_then(|m| m.seed_stall.parts())
        .unwrap_or_else(|| stall_parts(meshes, SEED_AWNING, Goods::Seeds));
    let furniture: Vec<_> = map
        .furniture
        .iter()
        .map(|f| (*f, furniture_parts(f, meshes, models)))
        .collect();
    // 마을 돌길은 옛 가로등, 도시 차도 옆은 팔이 차도로 뻗은 가로등
    let city_lamp = crate::street_furniture::city_lamp_parts(meshes);
    for p in &map.lamps {
        match crate::street_furniture::lamp_yaw(*p, &map.streets) {
            Some(yaw) => spawn_model(
                world,
                OUTDOOR,
                Transform {
                    position: *p,
                    yaw,
                    ..Transform::at(*p)
                },
                city_lamp.clone(),
            ),
            None => spawn_model(world, OUTDOOR, Transform::at(*p), lamp.clone()),
        }
    }
    for item in &map.street_items {
        spawn_model(
            world,
            OUTDOOR,
            Transform {
                position: item.position,
                yaw: item.yaw,
                ..Transform::at(item.position)
            },
            crate::street_furniture::item_parts(item, meshes),
        );
    }
    spawn_streets(world, map, meshes);
    for (i, r) in map.roads.iter().enumerate() {
        // 겹치는 길이 깜빡이지 않도록 높이를 조금씩 다르게
        let y = 0.02 + i as f32 * 0.005;
        spawn_model(
            world,
            OUTDOOR,
            Transform::at(r.center()),
            vec![
                part(
                    meshes.quad,
                    Vec3::Y * y,
                    Vec3::new(r.width(), 1.0, r.depth()),
                    ROAD,
                    false,
                )
                .material(terrive_render::Material::Cobble),
            ],
        );
    }
    for prop in &map.props {
        let transform = Transform::at(prop.position).with_yaw(prop.yaw);
        let parts = prop_parts(prop, meshes);
        // 나무는 크기가 메시에 있어 부품 크기로 거리를 재면 너무 가까이서 사라진다
        let tree = matches!(
            prop.kind,
            PropKind::RoundTree { .. } | PropKind::Pine { .. }
        );
        let range = crate::components::view_range(&parts).max(if tree { 420.0 } else { 0.0 });
        world.spawn_with((
            transform,
            Model { parts },
            InZone(OUTDOOR),
            crate::components::ViewRange(range),
        ));
    }
    let kit = world
        .try_resource::<Models>()
        .map(|m| m.building_kit.clone())
        .filter(|k| KIT_PIECES.iter().all(|n| k.has(n)));
    for b in &map.buildings {
        let parts = match &kit {
            Some(kit) => kit_building_parts(b, meshes, kit),
            None => building_parts(b, meshes),
        };
        let range = crate::components::ViewRange(crate::components::view_range(&parts));
        let e = world.spawn_with((
            Transform::at(b.footprint.center()),
            Model { parts },
            InZone(OUTDOOR),
            range,
        ));
        // 집·가게는 멀리서 벽과 지붕만
        if matches!(b.kind, BuildingKind::House | BuildingKind::Shop) {
            world.insert(
                e,
                crate::components::Lod {
                    far: far_building_parts(b, meshes, kit.as_ref()),
                    distance: 110.0,
                },
            );
        }
    }
    spawn_model(
        world,
        OUTDOOR,
        Transform::at(terrive_shared::city::LAKE_CENTER),
        pond_like_parts(meshes, terrive_shared::city::LAKE_RADIUS),
    );

    spawn_model(
        world,
        OUTDOOR,
        Transform::at(POND_CENTER),
        pond_parts(meshes),
    );
    crate::nature::spawn_all(world, map);
    spawn_model(world, OUTDOOR, Transform::at(FISHING_STALL), fish_stall);
    spawn_model(world, OUTDOOR, Transform::at(SEED_STALL), seed_stall);
    spawn_model(
        world,
        OUTDOOR,
        Transform::at(FIELD.center()),
        field_parts(meshes),
    );
    // 공은 서버(또는 오프라인이면 내 컴퓨터)가 움직인다
    world.spawn_with((
        Transform::at(terrive_shared::play::Ball::default().position),
        Model {
            parts: ball_parts(meshes),
        },
        InZone(OUTDOOR),
        crate::components::BallMarker,
    ));

    // 실내: 바닥, 낮은 벽, 가구. 집(HOME 틀)은 사람마다 따로지만 방 모양은 하나만 만든다.
    for zone in map.zones.iter().filter(|z| z.kind == ZoneKind::Indoor) {
        spawn_model(
            world,
            zone.id,
            Transform::default(),
            room_parts(zone.id, zone.half_x, zone.half_z, meshes),
        );
    }
    for (f, parts) in furniture {
        let transform = Transform::at(f.position).with_yaw(f.yaw);
        spawn_model(world, f.zone, transform, parts);
    }
}

/// 나무 메시(크기 1 = 높이 6.5m 안팎)를 지도의 나무 크기에 맞추는 비율
const TREE_SCALE: f32 = 0.85;
const LEAF_TINTS: [Rgb; 4] = [
    [1.0, 1.0, 1.0],
    [0.88, 1.0, 0.85],
    [1.05, 1.02, 0.85],
    [0.92, 0.96, 0.92],
];
const AUTUMN_TINTS: [Rgb; 2] = [[1.35, 1.05, 0.55], [1.4, 0.85, 0.5]];
const CONIFER_TINT: Rgb = [0.55, 0.72, 0.6];

/// 나무: 가지(나무껍질)와 잎 카드
fn tree_parts(wood: MeshId, leaves: MeshId, scale: f32, tint: Rgb) -> Vec<Part> {
    use terrive_render::Material;
    vec![
        part(wood, Vec3::ZERO, Vec3::splat(scale), TRUNK, false).material(Material::Bark),
        part(leaves, Vec3::ZERO, Vec3::splat(scale), tint, false)
            .surface(Surface::Foliage)
            .material(Material::Foliage),
    ]
}

fn prop_parts(prop: &Prop, meshes: &Meshes) -> Vec<Part> {
    let s = prop.size;
    match &prop.kind {
        PropKind::RoundTree { leaf, blossom } => {
            // 사진 잎이라 색은 살짝만 바꾼다 (꽃나무 자리는 노랗게 물든 나무)
            let tint = if *blossom {
                AUTUMN_TINTS[*leaf as usize % AUTUMN_TINTS.len()]
            } else {
                LEAF_TINTS[*leaf as usize % LEAF_TINTS.len()]
            };
            let (wood, leaves) = meshes.broadleaf[*leaf as usize % meshes.broadleaf.len()];
            tree_parts(wood, leaves, s * TREE_SCALE, tint)
        }
        PropKind::Pine { leaf } => {
            let (wood, leaves) = meshes.conifers[*leaf as usize % meshes.conifers.len()];
            tree_parts(wood, leaves, s * TREE_SCALE, CONIFER_TINT)
        }
        PropKind::Rock => vec![
            part(
                meshes.sphere,
                Vec3::Y * (0.15 * s),
                Vec3::new(1.3 * s, 0.8 * s, s),
                ROCK,
                true,
            )
            .material(terrive_render::Material::Rock),
        ],
        PropKind::Flowers { color, offsets } => {
            let color = FLOWERS[*color as usize % FLOWERS.len()];
            offsets
                .iter()
                .map(|o| {
                    part(meshes.sphere, *o, Vec3::splat(0.22), color, false)
                        .surface(Surface::Foliage)
                })
                .collect()
        }
    }
}

/// 건물 겉모습. 좌표는 건물 바닥 중심 기준.
/// 건물 조립에 쓰는 Blender 부품 (하나라도 없으면 기본 도형 건물)
pub const KIT_PIECES: [&str; 11] = [
    "gable_roof",
    "house_window",
    "flower_box",
    "office_window",
    "house_door",
    "shop_window",
    "awning",
    "office_entrance",
    "chimney",
    "ac_unit",
    "wall_lamp",
];

const PLINTH: Rgb = [0.60, 0.57, 0.55];
const TRIM_WHITE: Rgb = [0.97, 0.95, 0.90];

/// 벽 위 한 점에 부품을 놓는 변환. `side`가 +1이면 남쪽(+z) 벽, -1이면 북쪽, `x_side`는 동서 벽.
fn on_wall(pos: Vec3, yaw: f32) -> Mat4 {
    Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw)
}

/// 남쪽(+z) 벽이 0, 북쪽이 π
fn face_yaw(side: f32) -> f32 {
    if side > 0.0 { 0.0 } else { PI }
}

/// Blender 부품으로 조립한 건물: 받침돌, 박공지붕과 굴뚝(집·가게), 창틀 창문과 덧창, 화분,
/// 처마 달린 현관, 벽 등불, 가게 진열창과 차양, 회사 유리 출입구와 옥상 실외기
/// 건물 벽 재질: 회사는 콘크리트, 집과 가게는 칠한 벽
fn wall_material(b: &Building) -> terrive_render::Material {
    match b.kind {
        BuildingKind::Office => terrive_render::Material::Concrete,
        _ => terrive_render::Material::Plaster,
    }
}

/// 도시 빌딩 벽·옥상 색
const TOWER_COLORS: [Rgb; 6] = [
    [0.82, 0.80, 0.76],
    [0.62, 0.64, 0.68],
    [0.40, 0.42, 0.46],
    [0.56, 0.62, 0.70],
    [0.92, 0.91, 0.88],
    [0.68, 0.54, 0.44],
];
// 사진 텍스처에 곱하는 색 (텍스처가 이미 제 색을 가지고 있다)
const ASPHALT: Rgb = [0.62, 0.62, 0.64];
const SIDEWALK_COLOR: Rgb = [0.85, 0.83, 0.80];
const LANE_LINE: Rgb = [0.95, 0.82, 0.35];
const ZEBRA: Rgb = [0.95, 0.95, 0.93];
// 바다: 깊은 청록 (하늘이 비쳐 더 푸르게 보인다)
const SEA: Rgb = [0.05, 0.2, 0.26];
const WET_SAND: Rgb = [0.62, 0.56, 0.48];
const FOAM: Rgb = [0.92, 0.94, 0.95];
const BEACH_SAND: Rgb = [1.08, 0.98, 0.80];

/// 도시 빌딩: 유리창이 줄지은 벽(셰이더가 층·칸을 그린다), 높으면 위층이 들어간다.
/// 모서리 기둥, 옥상 테두리와 기계실, 입구 차양.
fn tower_parts(b: &Building, meshes: &Meshes) -> Vec<Part> {
    use terrive_render::Material;
    let (w, d, h) = (b.footprint.width(), b.footprint.depth(), b.height);
    let color = TOWER_COLORS[b.color as usize % TOWER_COLORS.len()];
    let trim = [color[0] * 0.8, color[1] * 0.8, color[2] * 0.8];
    let mut parts = Vec::new();
    let setback = h > 40.0;
    let base_h = if setback {
        (h * 0.62 / 3.6).round() * 3.6
    } else {
        h
    };
    parts.push(
        part(
            meshes.cube,
            Vec3::Y * (base_h / 2.0),
            Vec3::new(w, base_h, d),
            color,
            false,
        )
        .material(Material::Facade),
    );
    let (tw, td) = if setback {
        let (w2, d2) = (w * 0.72, d * 0.72);
        parts.push(
            part(
                meshes.cube,
                Vec3::Y * (base_h + (h - base_h) / 2.0),
                Vec3::new(w2, h - base_h, d2),
                color,
                false,
            )
            .material(Material::Facade),
        );
        parts.push(
            part(
                meshes.cube,
                Vec3::Y * (base_h + 0.2),
                Vec3::new(w + 0.4, 0.4, d + 0.4),
                trim,
                false,
            )
            .material(Material::Concrete),
        );
        (w2, d2)
    } else {
        (w, d)
    };
    // 모서리 기둥 (아래 몸통)
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        parts.push(
            part(
                meshes.cube,
                Vec3::new(sx * w / 2.0, base_h / 2.0, sz * d / 2.0),
                Vec3::new(0.7, base_h, 0.7),
                trim,
                false,
            )
            .material(Material::Concrete),
        );
    }
    // 옥상 테두리와 기계실
    parts.push(
        part(
            meshes.cube,
            Vec3::Y * (h + 0.3),
            Vec3::new(tw + 0.3, 0.6, td + 0.3),
            trim,
            false,
        )
        .material(Material::Concrete),
    );
    parts.push(
        part(
            meshes.cube,
            Vec3::new(tw * 0.1, h + 1.6, -td * 0.1),
            Vec3::new(tw * 0.4, 2.6, td * 0.35),
            [0.62, 0.63, 0.65],
            false,
        )
        .material(Material::Concrete),
    );
    // 입구 차양과 문 앞 받침
    let s = b.door_side;
    let door_x = b.door_x - b.footprint.center().x;
    parts.push(
        part(
            meshes.cube,
            Vec3::new(door_x, 3.3, s * (d / 2.0 + 1.3)),
            Vec3::new(6.5, 0.3, 2.6),
            trim,
            false,
        )
        .material(Material::Concrete),
    );
    parts.push(
        part(
            meshes.cube,
            Vec3::new(door_x, 1.25, s * (d / 2.0 + 0.05)),
            Vec3::new(3.2, 2.5, 0.12),
            [0.10, 0.12, 0.15],
            false,
        )
        .lit_at_night(NightLight::Window),
    );
    parts
}

/// 멀리서 보는 집·가게: 벽 상자와 지붕만
fn far_building_parts(
    b: &Building,
    meshes: &Meshes,
    kit: Option<&crate::models::Kit>,
) -> Vec<Part> {
    let (w, d, h) = (b.footprint.width(), b.footprint.depth(), b.height);
    let wall = WALLS[b.color as usize % WALLS.len()];
    let roof = ROOFS[b.color as usize % ROOFS.len()];
    let mut parts = vec![
        part(
            meshes.cube,
            Vec3::Y * (h / 2.0),
            Vec3::new(w, h, d),
            wall,
            false,
        )
        .material(wall_material(b)),
    ];
    let rise = (d * 0.36).clamp(2.0, 3.0);
    if let Some(kit) = kit {
        let colors = crate::models::KitColors {
            wall,
            roof,
            accent: roof,
        };
        kit.place(
            "gable_roof",
            Mat4::from_translation(Vec3::Y * h) * Mat4::from_scale(Vec3::new(w, rise, d)),
            colors,
            &mut parts,
        );
    }
    parts
}

fn kit_building_parts(b: &Building, meshes: &Meshes, kit: &crate::models::Kit) -> Vec<Part> {
    if b.kind == BuildingKind::Tower {
        return tower_parts(b, meshes);
    }
    let (w, d, h) = (b.footprint.width(), b.footprint.depth(), b.height);
    let wall = WALLS[b.color as usize % WALLS.len()];
    let roof = ROOFS[b.color as usize % ROOFS.len()];
    let colors = crate::models::KitColors {
        wall,
        roof,
        accent: roof,
    };
    let center = b.footprint.center();
    let s = b.door_side;
    let door_x = b.door_x - center.x;
    let mut parts = vec![
        part(
            meshes.cube,
            Vec3::Y * (h / 2.0),
            Vec3::new(w, h, d),
            wall,
            true,
        )
        .material(wall_material(b)),
        // 받침돌: 벽 아래 띠
        part(
            meshes.cube,
            Vec3::Y * 0.2,
            Vec3::new(w + 0.16, 0.4, d + 0.16),
            PLINTH,
            true,
        )
        .material(terrive_render::Material::Concrete),
    ];
    let put = |name: &str, at: Mat4, parts: &mut Vec<Part>| {
        kit.place(name, at, colors, parts);
    };

    match b.kind {
        BuildingKind::Office | BuildingKind::Tower => {
            // 옥상: 난간 띠와 실외기
            parts.push(part(
                meshes.cube,
                Vec3::Y * (h + 0.2),
                Vec3::new(w + 0.4, 0.4, d + 0.4),
                roof,
                true,
            ));
            parts.push(part(
                meshes.cube,
                Vec3::Y * (h + 0.02),
                Vec3::new(w + 0.1, 0.06, d + 0.1),
                TRIM_WHITE,
                false,
            ));
            for (x, z) in [
                (-w * 0.3, -d * 0.15),
                (-w * 0.3 + 1.3, -d * 0.15),
                (w * 0.25, d * 0.1),
            ] {
                put(
                    "ac_unit",
                    on_wall(Vec3::new(x, h + 0.4, z), 0.0),
                    &mut parts,
                );
            }
            // 층 사이 띠
            let floors = (h / 3.2).floor().max(1.0) as i32;
            for f in 1..floors {
                parts.push(part(
                    meshes.cube,
                    Vec3::Y * (f as f32 * 3.2 + 0.1),
                    Vec3::new(w + 0.08, 0.12, d + 0.08),
                    TRIM_WHITE,
                    false,
                ));
            }
            for f in 0..floors {
                let y = 1.7 + f as f32 * 3.2;
                let columns = ((w - 2.0) / 3.0).floor().max(1.0) as i32;
                for c in 0..columns {
                    let x = -w / 2.0 + 1.5 + (c as f32 + 0.5) * (w - 3.0) / columns as f32;
                    for side in [-1.0f32, 1.0] {
                        if f == 0 && side == s && (x - door_x).abs() < 2.4 {
                            continue;
                        }
                        let at = on_wall(Vec3::new(x, y, side * d / 2.0), face_yaw(side));
                        put("office_window", at, &mut parts);
                    }
                }
            }
            put(
                "office_entrance",
                on_wall(Vec3::new(door_x, 0.0, s * d / 2.0), face_yaw(s)),
                &mut parts,
            );
        }
        BuildingKind::House | BuildingKind::Shop => {
            // 박공지붕: 용마루가 동서로, 비탈이 문 쪽과 뒤쪽
            let rise = (d * 0.36).clamp(2.0, 3.0);
            put(
                "gable_roof",
                Mat4::from_translation(Vec3::Y * h) * Mat4::from_scale(Vec3::new(w, rise, d)),
                &mut parts,
            );
            // 굴뚝: 뒤쪽 비탈에서 솟는다
            let cz = -s * d * 0.22;
            let roof_y = h + rise * (1.0 - cz.abs() / (d / 2.0));
            put(
                "chimney",
                on_wall(Vec3::new(w * 0.28, roof_y - 0.5, cz), 0.0),
                &mut parts,
            );
            // 현관
            put(
                "house_door",
                on_wall(Vec3::new(door_x, 0.0, s * d / 2.0), face_yaw(s)),
                &mut parts,
            );
            for dx in [-1.0f32, 1.0] {
                put(
                    "wall_lamp",
                    on_wall(Vec3::new(door_x + dx, 2.05, s * d / 2.0), face_yaw(s)),
                    &mut parts,
                );
            }
            let y = 1.9;
            if b.kind == BuildingKind::Shop {
                // 문 양옆 큰 진열창 위에 차양
                for side_x in [-1.0f32, 1.0] {
                    let x = door_x + side_x * 2.95;
                    if x.abs() + 1.75 > w / 2.0 {
                        continue;
                    }
                    let front = on_wall(Vec3::new(x, 1.5, s * d / 2.0), face_yaw(s));
                    put("shop_window", front, &mut parts);
                    let top = on_wall(Vec3::new(x, 2.75, s * d / 2.0), face_yaw(s));
                    put("awning", top, &mut parts);
                }
            }
            // 앞뒤 창문: 문 쪽은 문을 비켜서
            let columns = ((w - 1.5) / 2.1).floor().max(1.0) as i32;
            for c in 0..columns {
                let x = -w / 2.0 + 0.75 + (c as f32 + 0.5) * (w - 1.5) / columns as f32;
                for side in [-1.0f32, 1.0] {
                    if side == s {
                        let clear = if b.kind == BuildingKind::Shop {
                            4.0
                        } else {
                            1.9
                        };
                        if (x - door_x).abs() < clear {
                            continue;
                        }
                    }
                    let at = on_wall(Vec3::new(x, y, side * d / 2.0), face_yaw(side));
                    put("house_window", at, &mut parts);
                    if side == s {
                        let under = on_wall(Vec3::new(x, y - 0.95, side * d / 2.0), face_yaw(side));
                        put("flower_box", under, &mut parts);
                    }
                }
            }
            // 옆벽 창문 하나씩
            for side_x in [-1.0f32, 1.0] {
                let at = on_wall(
                    Vec3::new(side_x * w / 2.0, y, 0.0),
                    side_x * std::f32::consts::FRAC_PI_2,
                );
                put("house_window", at, &mut parts);
            }
        }
    }
    if b.interior.is_some() {
        // 들어갈 수 있는 문 앞에는 매트
        parts.push(part(
            meshes.quad,
            Vec3::new(door_x, 0.05, s * (d / 2.0 + 1.1)),
            Vec3::new(2.0, 1.0, 1.0),
            MAT,
            false,
        ));
    }
    parts
}

fn building_parts(b: &Building, meshes: &Meshes) -> Vec<Part> {
    if b.kind == BuildingKind::Tower {
        return tower_parts(b, meshes);
    }
    let (w, d, h) = (b.footprint.width(), b.footprint.depth(), b.height);
    let wall = WALLS[b.color as usize % WALLS.len()];
    let roof = ROOFS[b.color as usize % ROOFS.len()];
    let center = b.footprint.center();
    let mut parts = vec![
        part(
            meshes.cube,
            Vec3::Y * (h / 2.0),
            Vec3::new(w, h, d),
            wall,
            true,
        )
        .material(wall_material(b)),
    ];

    // 지붕: 회사는 평평한 옥상, 집과 가게는 네모뿔 지붕
    match b.kind {
        BuildingKind::Office | BuildingKind::Tower => {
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
                night: NightLight::None,
                surface: terrive_render::Surface::Solid,
                material: terrive_render::Material::RoofTiles,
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
                parts.push(
                    part(
                        meshes.cube,
                        Vec3::new(x, y, side * (d / 2.0 + 0.04)),
                        Vec3::new(1.2, 1.2, 0.08),
                        WINDOW,
                        true,
                    )
                    .lit_at_night(NightLight::Window),
                );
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
    let mut parts = vec![
        part(
            meshes.quad,
            Vec3::Y * 0.01,
            Vec3::new(hx * 2.0, 1.0, hz * 2.0),
            if home { HOME_FLOOR } else { FLOOR },
            false,
        )
        .material(terrive_render::Material::Wood),
    ];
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
    if home {
        // 서쪽 벽 화분 (텃밭): 나무 틀
        for slot in 0..terrive_shared::garden::PLOTS {
            let p = terrive_shared::garden::planter(slot);
            parts.push(part(
                meshes.cube,
                p + Vec3::Y * (crate::garden::PLANTER_TOP / 2.0),
                Vec3::new(
                    terrive_shared::garden::PLANTER_WIDTH,
                    crate::garden::PLANTER_TOP,
                    terrive_shared::garden::PLANTER_DEPTH,
                ),
                WOOD,
                true,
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
/// Blender 모델이 있으면 그것을, 없으면 기본 도형으로 만든다.
pub fn furniture_parts(f: &Furniture, meshes: &Meshes, models: Option<&Models>) -> Vec<Part> {
    let pick = ((f.position.x * 7.0 + f.position.z * 3.0).abs() as usize) % CHAIRS.len();
    models
        .and_then(|m| m.furniture(f.kind, f.width, f.depth, CHAIRS[pick]))
        .unwrap_or_else(|| furniture_primitive_parts(f, meshes, pick))
}

fn furniture_primitive_parts(f: &Furniture, meshes: &Meshes, pick: usize) -> Vec<Part> {
    let (w, d) = (f.width, f.depth);
    let c = |pos: Vec3, size: Vec3, color: Rgb| part(meshes.cube, pos, size, color, true);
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
