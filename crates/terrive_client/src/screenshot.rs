//! 스크린샷 모드: 창 없이 여러 시간대의 장면을 그려 PNG로 저장한다.
//! 그래픽 카드가 없는 CI 서버(소프트웨어 렌더러)에서도 돌아가서,
//! 실행 파일을 직접 못 돌리는 환경에서도 화면을 확인할 수 있다.
//!
//! 사용: terrive_client --screenshot <폴더>

use std::path::Path;

use terrive_core::WorldClock;
use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_render::{Draw, MeshData, Renderer, Scene};
use terrive_shared::components::{Motion, Transform};

use crate::camera::OrbitCamera;
use crate::components::{CharacterLook, LocalPlayer, WalkAnim};
use crate::{Meshes, environment, scenery, systems};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

struct Shot {
    name: &'static str,
    hour: f64,
    yaw: f32,
    pitch: f32,
    distance: f32,
}

const SHOTS: [Shot; 5] = [
    Shot {
        name: "1_morning",
        hour: 8.5,
        yaw: 0.35,
        pitch: 0.30,
        distance: 9.0,
    },
    Shot {
        name: "2_noon",
        hour: 13.0,
        yaw: -0.6,
        pitch: 0.42,
        distance: 12.0,
    },
    Shot {
        name: "3_sunset",
        hour: 17.6,
        yaw: 2.6,
        pitch: 0.22,
        distance: 10.0,
    },
    Shot {
        name: "4_night",
        hour: 22.5,
        yaw: 0.9,
        pitch: 0.35,
        distance: 10.0,
    },
    Shot {
        name: "5_overview",
        hour: 11.0,
        yaw: 0.2,
        pitch: 0.95,
        distance: 25.0,
    },
];

/// 장면 속 인물: (위치, 바라보는 방향, 생김새 번호, 걷는 중인지, 공중 높이)
const PEOPLE: [(f32, f32, f32, u8, bool, f32); 7] = [
    (0.0, 0.0, 0.2, 0, false, 0.0),
    (-2.2, -1.0, 0.6, 1, false, 0.0),
    (2.0, -1.6, -0.7, 2, true, 0.0),
    (-1.0, -3.6, 0.1, 3, true, 0.0),
    (3.4, 1.2, -1.4, 4, false, 0.9),
    (-3.8, 1.8, 1.2, 5, true, 0.0),
    (1.2, -5.0, 3.0, 6, false, 0.0),
];

pub fn run(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let mut renderer = Renderer::headless(WIDTH, HEIGHT)?;
    let meshes = Meshes {
        plane: renderer.upload_mesh(&MeshData::plane(terrive_shared::WORLD_HALF * 2.0, 20)),
        cube: renderer.upload_mesh(&MeshData::cube()),
        sphere: renderer.upload_mesh(&MeshData::sphere(20, 14)),
        cone: renderer.upload_mesh(&MeshData::cone(10)),
    };

    let mut world = World::new();
    world.insert_resource(meshes);
    world.insert_resource(terrive_shared::new_world_clock());
    scenery::spawn(&mut world, terrive_shared::worldgen::WORLD_SEED, &meshes);

    for (i, &(x, z, yaw, look, walking, air)) in PEOPLE.iter().enumerate() {
        let e = world.spawn_with((
            Transform::at(Vec3::new(x, air, z)).with_yaw(yaw),
            Motion {
                on_ground: air == 0.0,
                ground_speed: if walking { 5.0 } else { 0.0 },
                vertical_speed: if air > 0.0 { 2.0 } else { 0.0 },
            },
            WalkAnim {
                phase: if walking { 1.1 + i as f32 } else { 0.0 },
            },
            CharacterLook::from_index(look),
        ));
        if i == 0 {
            world.insert(e, LocalPlayer);
        }
    }

    let mut draws: Vec<Draw> = Vec::new();
    systems::collect_draws(&world, &mut draws);
    println!("[screenshot] 그리기 {}개, {WIDTH}x{HEIGHT}", draws.len());

    for shot in &SHOTS {
        let mut clock = WorldClock::new(shot.hour, 0.0);
        clock.set(0, shot.hour * 3600.0);
        let mut camera = OrbitCamera::new();
        camera.yaw = shot.yaw;
        camera.pitch = shot.pitch;
        camera.distance = shot.distance;
        camera.follow(Vec3::ZERO, 100.0);

        let scene = Scene {
            camera: camera.camera(),
            lighting: environment::lighting(&clock),
            draws: &draws,
        };
        let image = renderer.capture(&scene)?;
        let path = dir.join(format!("{}.png", shot.name));
        image.save_png(&path)?;
        println!("[screenshot] {}", path.display());
    }
    Ok(())
}
