//! 풍경: 공용 지도(terrive_shared::map)에 모양과 색을 입힌다.
//! 바깥 마을(나무, 길, 건물)과 건물 실내(바닥, 벽, 가구)를 만든다. 모든 엔티티에 구역 표시가 붙는다.

use terrive_core::ecs::World;
use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshId, Rgb, Surface};
use terrive_shared::components::{InZone, Transform};
use terrive_shared::map::{FISHING_STALL, SEED_STALL};
use terrive_shared::map::{Furniture, FurnitureKind, HOME, OUTDOOR, WorldMap, ZoneId, ZoneKind};
use terrive_shared::play::{FIELD, POND_CENTER, POND_RADIUS};
use terrive_shared::worldgen::{Prop, PropKind};

use crate::Meshes;
use crate::components::{Model, NightLight, Part};
use crate::models::Models;

/// 사진 재질 위에 곱하는 색 (텍스처가 이미 제 색을 가진다)
const GRASS: Rgb = [0.78, 1.00, 0.55];
const ROAD: Rgb = [1.12, 0.99, 0.82];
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

const DESK: Rgb = [0.95, 0.88, 0.75];
const DESK_LEG: Rgb = [0.40, 0.40, 0.45];
const MONITOR: Rgb = [0.16, 0.17, 0.22];
const SCREEN: Rgb = [0.55, 0.85, 1.00];
const CHAIRS: [Rgb; 3] = [[0.30, 0.55, 0.90], [0.95, 0.55, 0.35], [0.40, 0.75, 0.50]];
const POT: Rgb = [0.80, 0.45, 0.30];
const EYE_DARK: Rgb = [0.12, 0.12, 0.15];
const SOFA: Rgb = [0.55, 0.45, 0.80];
const COUNTER: Rgb = [0.60, 0.42, 0.30];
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
/// 깊은 물빛 (물가 쪽 얕은 물빛은 셰이더가 섞는다)
const POND_DEEP: Rgb = [0.06, 0.32, 0.38];
const LAKE_DEEP: Rgb = [0.04, 0.26, 0.36];
const SAND: Rgb = [1.5, 1.42, 1.2];
const REED: Rgb = [0.45, 0.62, 0.25];
const AWNING: [Rgb; 2] = [[0.95, 0.40, 0.35], [1.0, 1.0, 1.0]];
const SEED_AWNING: [Rgb; 2] = [[0.45, 0.75, 0.35], [1.0, 0.97, 0.85]];
const LINE_WHITE: Rgb = [0.97, 0.97, 0.95];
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

/// 호수·연못: 물가 모래, 물 (물가는 얕은 물빛, 가운데는 짙다), 물가에 무리 지은 갈대
#[allow(clippy::too_many_arguments)]
fn water_body_parts(
    meshes: &Meshes,
    water: MeshId,
    bank: MeshId,
    r: f32,
    inset: f32,
    salt: u32,
    deep: Rgb,
    reeds: usize,
) -> Vec<Part> {
    let mut parts = vec![
        part(bank, Vec3::ZERO, Vec3::ONE, SAND, false).material(terrive_render::Material::Sand),
        part(water, Vec3::ZERO, Vec3::ONE, deep, false).surface(Surface::Water),
    ];
    // 갈대: 물가 몇 군데에 무리 지어 (둘레를 고르게 두르지 않게)
    let mut rng = terrive_core::Rng::new(0x7265_6564 ^ salt as u64);
    let groups = reeds.div_ceil(6).max(1);
    for gi in 0..groups {
        let center = rng.range(0.0, std::f32::consts::TAU);
        let spread = rng.range(0.15, 0.4) * 6.0 / r.max(6.0);
        for _ in 0..6.min(reeds - gi * 6) {
            let a = center + rng.range(-spread, spread);
            let edge = crate::water::shore_radius(r, inset, a, salt) + rng.range(-0.3, 0.35);
            let at = Vec3::new(a.cos() * edge, 0.0, a.sin() * edge);
            let tall = rng.range(1.6, 2.6);
            let w = rng.range(0.22, 0.38);
            let mesh = meshes.grass_patches[rng.next_u64() as usize % meshes.grass_patches.len()];
            let mut p = part(mesh, at, Vec3::new(w, tall, w), REED, false)
                .surface(Surface::Foliage)
                .material(terrive_render::Material::Blades);
            p.local = Mat4::from_translation(at)
                * Mat4::from_rotation_y(rng.range(0.0, std::f32::consts::TAU))
                * Mat4::from_scale(Vec3::new(w, tall, w));
            parts.push(p);
        }
    }
    parts
}

fn pond_parts(meshes: &Meshes) -> Vec<Part> {
    water_body_parts(
        meshes,
        meshes.pond_water,
        meshes.pond_bank,
        POND_RADIUS,
        crate::POND_INSET,
        crate::POND_SALT,
        POND_DEEP,
        12,
    )
}

fn lake_parts(meshes: &Meshes) -> Vec<Part> {
    water_body_parts(
        meshes,
        meshes.lake_water,
        meshes.lake_bank,
        terrive_shared::city::LAKE_RADIUS,
        crate::LAKE_INSET,
        crate::LAKE_SALT,
        LAKE_DEEP,
        60,
    )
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
            [0.20, 0.48, 0.85],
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
            skin: None,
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
                skin: None,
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

/// 도시 길: 보도, 차도, 가운데 선 (교차로 앞에서 끊긴다), 길 끝의 횡단보도
fn spawn_streets(world: &mut World, map: &WorldMap, meshes: &Meshes, props: &crate::props::Props) {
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
                crate::props::PAVING,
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
        // 길을 따라 놓인 네모: (길이 방향 자리, 가로 자리, 길이, 폭)
        let strip = |t: f32, off: f32, long: f32, wide: f32, y: f32, color: Rgb| {
            let (at, size) = if along_x {
                (Vec3::new(t, y, off), Vec3::new(long, 1.0, wide))
            } else {
                (Vec3::new(off, y, t), Vec3::new(wide, 1.0, long))
            };
            part(meshes.quad, at, size, color, false)
        };
        if line > 1.0 {
            // 가운데 노란 점선, 양쪽 흰 가장자리 선, 횡단보도 앞 정지선
            let n = (line / 6.0).floor().max(1.0) as i32;
            for k in 0..n {
                let t = -line / 2.0 + (k as f32 + 0.5) * line / n as f32;
                parts.push(strip(t, 0.0, 3.2, 0.14, 0.055, LANE_LINE));
            }
            for side in [-1.0f32, 1.0] {
                let off = side * (cross / 2.0 - 0.32);
                parts.push(strip(0.0, off, line + 4.0, 0.1, 0.055, ZEBRA));
                let stop = side * (line / 2.0 + 0.7);
                parts.push(strip(
                    stop,
                    side * cross / 4.0,
                    0.35,
                    cross / 2.0 - 0.5,
                    0.057,
                    ZEBRA,
                ));
                // 보도 바깥쪽 화강석 띠
                let rim = side * (cross / 2.0 + SIDEWALK - 0.12);
                parts.push(
                    strip(0.0, rim, line + 6.0, 0.24, 0.036, GRANITE).material(Material::Concrete),
                );
            }
        }
        parts.extend(crate::street_furniture::curb_parts(s, &map.streets, meshes));
        spawn_model(world, OUTDOOR, Transform::at(c), parts);
        // 길 위의 작은 것들: 맨홀, 빗물받이, 소화전, 횡단보도 신호등
        let place = |t: f32, off: f32| {
            if along_x {
                c + Vec3::new(t, 0.0, off)
            } else {
                c + Vec3::new(off, 0.0, t)
            }
        };
        let turn = if along_x {
            0.0
        } else {
            std::f32::consts::FRAC_PI_2
        };
        let mut small = |parts: &Vec<Part>, at: Vec3, yaw: f32, far: f32| {
            world.spawn_with((
                Transform::at(at).with_yaw(yaw),
                Model {
                    parts: parts.clone(),
                },
                InZone(OUTDOOR),
                crate::components::ViewRange(far),
            ));
        };
        let clear = |p: Vec3| {
            !map.streets
                .iter()
                .any(|o| o != s && o.grow(0.4).contains(p.x, p.z))
        };
        let mut t = -line / 2.0 + 9.0;
        let mut k = 0;
        while t < line / 2.0 - 6.0 {
            small(
                &props.manhole,
                place(t, if k % 2 == 0 { 1.6 } else { -1.6 }),
                turn,
                60.0,
            );
            for side in [-1.0f32, 1.0] {
                let gutter = side * (cross / 2.0 - 0.2);
                small(&props.drain, place(t + 7.0, gutter), turn, 50.0);
            }
            if k % 2 == 0 {
                small(
                    &props.hydrant,
                    place(t + 4.0, -(cross / 2.0 + 0.55)),
                    turn,
                    60.0,
                );
            }
            t += 26.0;
            k += 1;
        }
        for end in [-1.0f32, 1.0] {
            let t = end * (len / 2.0 - cross / 2.0 - 2.2);
            for side in [-1.0f32, 1.0] {
                let p = place(t, side * (cross / 2.0 + 0.5));
                if clear(p) {
                    // 다가오는 차를 본다
                    let yaw = if along_x {
                        -end * std::f32::consts::FRAC_PI_2
                    } else if end > 0.0 {
                        std::f32::consts::PI
                    } else {
                        0.0
                    };
                    small(&props.signal, p, yaw, 150.0);
                }
            }
        }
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
        spawn_model(
            world,
            OUTDOOR,
            Transform::default(),
            vec![
                // 모래밭 (물가로 갈수록 젖어 짙다)
                part(
                    meshes.beach,
                    Vec3::new(0.0, 0.0, BEACH_Z - 1.0),
                    Vec3::ONE,
                    BEACH_SAND,
                    false,
                )
                .material(terrive_render::Material::Sand),
                // 물가 띠: 얕은 물빛, 밀려오는 파도와 물거품
                part(
                    meshes.sea_strip,
                    Vec3::new(0.0, 0.0, SEA_Z),
                    Vec3::ONE,
                    SEA,
                    false,
                )
                .surface(Surface::Water),
                // 그 너머 수평선까지 넓은 바다
                part(
                    meshes.quad,
                    Vec3::new(0.0, -0.02, SEA_Z + crate::SEA_STRIP - 2.0 + 1500.0),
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
    let props = world
        .remove_resource::<crate::props::Props>()
        .expect("길가 물건 메시를 먼저 올린다");
    // 길 가장자리 돌과 건물 둘레 돌바닥은 지도 좌표로 한 덩어리
    for parts in [&props.edging, &props.aprons] {
        world.spawn_with((
            Transform::default(),
            Model {
                parts: parts.clone(),
            },
            InZone(OUTDOOR),
            crate::components::ViewRange(100_000.0),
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
        .filter(|f| !terrive_shared::shops::is_shop(f.zone))
        .map(|f| (*f, furniture_parts(f, meshes, models)))
        .collect();
    // 마을 돌길은 옛 가로등, 도시 차도 옆은 팔이 차도로 뻗은 가로등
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
                props.city_lamp.clone(),
            ),
            None => spawn_model(world, OUTDOOR, Transform::at(*p), lamp.clone()),
        }
    }
    for item in &map.street_items {
        let (near, far) = props.item(item);
        let e = world.spawn_with((
            Transform::at(item.position).with_yaw(item.yaw),
            Model {
                parts: near.clone(),
            },
            InZone(OUTDOOR),
            crate::components::ViewRange(if far.is_some() { 260.0 } else { 80.0 }),
        ));
        if let Some(far) = far.cloned() {
            world.insert(
                e,
                crate::components::Lod {
                    far,
                    distance: 45.0,
                },
            );
        }
    }
    spawn_streets(world, map, meshes, &props);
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
    for p in terrive_shared::city::build().street_trees {
        spawn_model(world, OUTDOOR, Transform::at(p), props.pit.clone());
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
    let city = world
        .remove_resource::<crate::architecture::Architecture>()
        .expect("건물 메시를 먼저 올린다");
    for (b, built) in map.buildings.iter().zip(city.buildings) {
        let e = world.spawn_with((
            Transform::at(b.footprint.center()).with_yaw(crate::architecture::yaw(b)),
            Model { parts: built.parts },
            InZone(OUTDOOR),
            crate::components::ViewRange(built.range),
        ));
        let (far, distance) = (built.far, built.far_at);
        world.insert(e, crate::components::Lod { far, distance });
    }
    spawn_model(
        world,
        OUTDOOR,
        Transform::at(terrive_shared::city::LAKE_CENTER),
        lake_parts(meshes),
    );

    spawn_model(
        world,
        OUTDOOR,
        Transform::at(POND_CENTER),
        pond_parts(meshes),
    );
    // 간판 판 (이름 글자는 hud가 판 앞면에 그린다)
    for sign in crate::signs::all(map) {
        spawn_model(
            world,
            OUTDOOR,
            Transform::default(),
            crate::signs::parts(&sign, meshes),
        );
    }
    crate::nature::spawn_all(world, map);
    spawn_model(world, OUTDOOR, Transform::at(FISHING_STALL), fish_stall);
    spawn_model(world, OUTDOOR, Transform::at(SEED_STALL), seed_stall);
    spawn_model(
        world,
        OUTDOOR,
        Transform::at(FIELD.center()),
        props.field.clone(),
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
    // 가게와 빌딩은 들어갈 때 짓는다 (`shop_rooms::follow`)
    let built_later = |zone| terrive_shared::shops::is_shop(zone);
    for zone in map
        .zones
        .iter()
        .filter(|z| z.kind == ZoneKind::Indoor && !built_later(z.id))
    {
        let room = if zone.id == HOME {
            &props.home
        } else {
            &props.office
        };
        spawn_model(world, zone.id, Transform::default(), room.floor.clone());
        for (parts, facing) in &room.walls {
            world.spawn_with((
                Transform::default(),
                Model {
                    parts: parts.clone(),
                },
                InZone(zone.id),
                *facing,
            ));
        }
    }
    for (f, parts) in furniture {
        let transform = Transform::at(f.position).with_yaw(f.yaw);
        spawn_model(world, f.zone, transform, parts);
    }
}

/// 나무 메시(크기 1 = 높이 6.5m 안팎)를 지도의 나무 크기에 맞추는 비율.
/// 실제 가로수·공원 나무처럼 9~11m: 사람(1.5~1.8m)이 나무 밑에서 작아 보이게
const TREE_SCALE: f32 = 1.3;
const LEAF_TINTS: [Rgb; 4] = [
    [1.0, 1.0, 1.0],
    [0.88, 1.0, 0.85],
    [1.05, 1.02, 0.85],
    [0.92, 0.96, 0.92],
];
const BLOSSOM_TINTS: [Rgb; 2] = [[1.05, 0.88, 0.92], [1.08, 0.80, 0.90]];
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
                BLOSSOM_TINTS[*leaf as usize % BLOSSOM_TINTS.len()]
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

// 사진 텍스처에 곱하는 색 (텍스처가 이미 제 색을 가지고 있다)
const ASPHALT: Rgb = [0.62, 0.66, 0.78];
const LANE_LINE: Rgb = [0.95, 0.82, 0.35];
const GRANITE: Rgb = [0.92, 0.90, 0.86];
const ZEBRA: Rgb = [0.95, 0.95, 0.93];
// 바다: 깊은 청록 (하늘이 비쳐 더 푸르게 보인다)
const SEA: Rgb = [0.03, 0.24, 0.42];
const BEACH_SAND: Rgb = [1.75, 1.72, 1.55];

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
