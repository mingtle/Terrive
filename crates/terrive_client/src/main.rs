mod camera;
mod character;
mod components;
mod environment;
mod input;
mod scenery;
mod systems;

use terrive_core::WorldClock;
use terrive_core::ecs::{Schedule, World};
use terrive_math::Vec3;
use terrive_platform::{App, Event, Flow, Key, Window, WindowConfig};
use terrive_render::{Draw, MeshData, MeshId, Renderer, Scene};
use terrive_shared::components::{Motion, MoveInput, Mover, Transform};
use terrive_shared::movement::movement_system;

use camera::OrbitCamera;
use components::{CharacterLook, LocalPlayer, WalkAnim};
use input::Input;

/// T를 누르고 있으면 시간이 이만큼 빨리 흐른다
const FAST_TIME: f64 = 40.0;
const WORLD_SEED: u64 = 20261203;

/// 공용 도형 (한 번만 GPU에 올린다). 월드 리소스로 들어간다.
#[derive(Debug, Clone, Copy)]
pub struct Meshes {
    pub plane: MeshId,
    pub cube: MeshId,
    pub sphere: MeshId,
    pub cone: MeshId,
}

struct Client {
    window: Option<Window>,
    renderer: Option<Renderer>,
    world: World,
    schedule: Schedule,
    draws: Vec<Draw>,
    shown_hour: u32,
    exit: bool,
}

impl Client {
    fn new() -> Self {
        let mut world = World::new();
        world.insert_resource(terrive_shared::new_world_clock());
        world.insert_resource(Input::default());
        world.insert_resource(OrbitCamera::new());

        let mut schedule = Schedule::new();
        schedule.add("player_input", systems::player_input);
        schedule.add("movement", movement_system);
        schedule.add("walk_animation", systems::walk_animation);
        schedule.add("camera_follow", systems::camera_follow);

        Self {
            window: None,
            renderer: None,
            world,
            schedule,
            draws: Vec::new(),
            shown_hour: u32::MAX,
            exit: false,
        }
    }

    fn spawn_local_player(&mut self) {
        self.world.spawn_with((
            Transform::at(Vec3::ZERO),
            Mover::default(),
            MoveInput::default(),
            Motion {
                on_ground: true,
                ..Default::default()
            },
            WalkAnim::default(),
            CharacterLook {
                outfit: [0.95, 0.42, 0.32],
                skin: [1.00, 0.84, 0.70],
                hat: [0.25, 0.45, 0.95],
            },
            LocalPlayer,
        ));
    }

    fn render(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let Some(renderer) = &mut self.renderer else {
            return Ok(());
        };
        systems::collect_draws(&self.world, &mut self.draws);
        let scene = Scene {
            camera: self.world.resource::<OrbitCamera>().camera(),
            lighting: environment::lighting(self.world.resource::<WorldClock>()),
            draws: &self.draws,
        };
        renderer.render(&scene)
    }

    fn update_title(&mut self) {
        let clock = self.world.resource::<WorldClock>();
        let hour = clock.hour() as u32;
        if hour == self.shown_hour {
            return;
        }
        self.shown_hour = hour;
        if let Some(win) = &self.window {
            win.set_title(&format!(
                "Terrive — {}일차 {:02}시   [WASD 이동 · Shift 달리기 · Space 점프 · 우클릭 드래그 시점 · 휠 줌 · T 시간 빨리]",
                clock.day() + 1,
                hour
            ));
        }
    }
}

impl App for Client {
    fn init(&mut self, window: &Window) {
        let (width, height) = window.size();
        let mut renderer = match Renderer::new(window.clone(), width, height) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("렌더러 초기화 실패: {e}");
                self.exit = true;
                return;
            }
        };
        let meshes = Meshes {
            plane: renderer.upload_mesh(&MeshData::plane(terrive_shared::WORLD_HALF * 2.0, 20)),
            cube: renderer.upload_mesh(&MeshData::cube()),
            sphere: renderer.upload_mesh(&MeshData::sphere(20, 14)),
            cone: renderer.upload_mesh(&MeshData::cone(10)),
        };
        self.world.insert_resource(meshes);
        scenery::spawn(&mut self.world, WORLD_SEED, &meshes);
        self.spawn_local_player();
        println!(
            "[client] 엔티티 {}개, 시스템: {}",
            self.world.entity_count(),
            self.schedule.names().collect::<Vec<_>>().join(" → ")
        );

        self.renderer = Some(renderer);
        self.window = Some(window.clone());
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Resized { width, height } => {
                if let Some(r) = &mut self.renderer {
                    r.resize(width, height);
                }
            }
            Event::Key {
                key: Key::Escape,
                pressed: true,
            } => self.exit = true,
            _ => {}
        }
        self.world.resource_mut::<Input>().handle(event);
    }

    fn frame(&mut self, dt: f64) -> Flow {
        if self.exit {
            return Flow::Exit;
        }
        let dt = dt.min(0.1); // 창을 끌거나 멈췄다 돌아와도 순간이동하지 않게
        let time_scale = if self.world.resource::<Input>().held(Key::T) {
            FAST_TIME
        } else {
            1.0
        };
        self.world
            .resource_mut::<WorldClock>()
            .advance(dt * time_scale);

        self.schedule.run(&mut self.world, dt as f32);
        self.world.resource_mut::<Input>().end_frame();
        self.update_title();

        if let Err(e) = self.render() {
            eprintln!("렌더링 오류: {e}");
            return Flow::Exit;
        }
        Flow::Continue
    }
}

fn main() {
    let config = WindowConfig {
        title: "Terrive".into(),
        width: 1280,
        height: 720,
    };
    if let Err(e) = terrive_platform::run(config, Client::new()) {
        eprintln!("실행 오류: {e}");
        std::process::exit(1);
    }
}
