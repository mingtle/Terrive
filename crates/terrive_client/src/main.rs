mod camera;
mod environment;
mod input;
mod player;
mod scenery;

use terrive_core::WorldClock;
use terrive_math::Vec3;
use terrive_platform::{App, Event, Flow, Key, Window, WindowConfig};
use terrive_render::{Draw, MeshData, MeshId, Renderer, Scene};

use camera::OrbitCamera;
use input::Input;
use player::Player;
use scenery::Scenery;

const MOUSE_SENSITIVITY: f32 = 0.005;
const KEY_TURN_SPEED: f32 = 2.2;
/// T를 누르고 있으면 시간이 이만큼 빨리 흐른다
const FAST_TIME: f64 = 40.0;
const WORLD_SEED: u64 = 20261203;

/// 공용 도형 (한 번만 GPU에 올린다)
pub struct Meshes {
    pub plane: MeshId,
    pub cube: MeshId,
    pub sphere: MeshId,
    pub cone: MeshId,
}

struct World {
    renderer: Renderer,
    meshes: Meshes,
    scenery: Scenery,
    player: Player,
    camera: OrbitCamera,
    draws: Vec<Draw>,
}

struct Client {
    window: Option<Window>,
    world: Option<World>,
    clock: WorldClock,
    input: Input,
    shown_hour: u32,
    exit: bool,
}

impl Client {
    fn update(&mut self, dt: f32) {
        let Some(w) = &mut self.world else { return };
        let input = &self.input;

        // 카메라: 우클릭 드래그 또는 Q/E·방향키로 회전, 휠로 줌
        if input.right_mouse {
            w.camera.rotate(
                -input.mouse_delta.0 * MOUSE_SENSITIVITY,
                input.mouse_delta.1 * MOUSE_SENSITIVITY,
            );
        }
        let turn = (input.held(Key::Q) || input.held(Key::Left)) as i32
            - (input.held(Key::E) || input.held(Key::Right)) as i32;
        let tilt = input.held(Key::Up) as i32 - input.held(Key::Down) as i32;
        w.camera.rotate(
            turn as f32 * KEY_TURN_SPEED * dt,
            tilt as f32 * KEY_TURN_SPEED * 0.5 * dt,
        );
        w.camera.zoom(input.scroll);

        // 이동: 카메라 기준 WASD
        let mut dir = Vec3::ZERO;
        if input.held(Key::W) {
            dir += w.camera.forward();
        }
        if input.held(Key::S) {
            dir -= w.camera.forward();
        }
        if input.held(Key::D) {
            dir += w.camera.right();
        }
        if input.held(Key::A) {
            dir -= w.camera.right();
        }
        w.player.update(
            dt,
            dir.normalize(),
            input.held(Key::Shift),
            input.pressed(Key::Space),
            &w.scenery.obstacles,
        );
        w.camera.follow(w.player.position, dt);
    }

    fn render(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let Some(w) = &mut self.world else {
            return Ok(());
        };
        w.draws.clear();
        w.draws.extend_from_slice(&w.scenery.draws);
        w.player.draws(&w.meshes, &mut w.draws);
        let scene = Scene {
            camera: w.camera.camera(),
            lighting: environment::lighting(&self.clock),
            draws: &w.draws,
        };
        w.renderer.render(&scene)
    }

    fn update_title(&mut self) {
        let hour = self.clock.hour() as u32;
        if hour == self.shown_hour {
            return;
        }
        self.shown_hour = hour;
        if let Some(win) = &self.window {
            win.set_title(&format!(
                "Terrive — {}일차 {:02}시   [WASD 이동 · Shift 달리기 · Space 점프 · 우클릭 드래그 시점 · 휠 줌 · T 시간 빨리]",
                self.clock.day() + 1,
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
            plane: renderer.upload_mesh(&MeshData::plane(scenery::WORLD_HALF * 2.0, 20)),
            cube: renderer.upload_mesh(&MeshData::cube()),
            sphere: renderer.upload_mesh(&MeshData::sphere(20, 14)),
            cone: renderer.upload_mesh(&MeshData::cone(10)),
        };
        let scenery = scenery::generate(WORLD_SEED, &meshes);
        self.world = Some(World {
            renderer,
            meshes,
            scenery,
            player: Player::new(),
            camera: OrbitCamera::new(),
            draws: Vec::new(),
        });
        self.window = Some(window.clone());
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Resized { width, height } => {
                if let Some(w) = &mut self.world {
                    w.renderer.resize(width, height);
                }
            }
            Event::Key {
                key: Key::Escape,
                pressed: true,
            } => self.exit = true,
            _ => {}
        }
        self.input.handle(event);
    }

    fn frame(&mut self, dt: f64) -> Flow {
        if self.exit {
            return Flow::Exit;
        }
        let dt = dt.min(0.1); // 창을 끌거나 멈췄다 돌아와도 순간이동하지 않게
        let time_scale = if self.input.held(Key::T) {
            FAST_TIME
        } else {
            1.0
        };
        self.clock.advance(dt * time_scale);

        self.update(dt as f32);
        self.update_title();
        self.input.end_frame();

        if let Err(e) = self.render() {
            eprintln!("렌더링 오류: {e}");
            return Flow::Exit;
        }
        Flow::Continue
    }
}

fn main() {
    let client = Client {
        window: None,
        world: None,
        clock: terrive_shared::new_world_clock(),
        input: Input::default(),
        shown_hour: u32::MAX,
        exit: false,
    };
    let config = WindowConfig {
        title: "Terrive".into(),
        width: 1280,
        height: 720,
    };
    if let Err(e) = terrive_platform::run(config, client) {
        eprintln!("실행 오류: {e}");
        std::process::exit(1);
    }
}
