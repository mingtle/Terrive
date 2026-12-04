mod actions;
mod camera;
mod character;
mod chat;
mod components;
mod controls;
mod environment;
mod garden;
mod home;
mod hud;
mod identity;
mod input;
mod local;
mod minimap;
mod models;
mod nature;
mod net;
mod perf;
mod play;
mod race;
mod scenery;
mod screenshot;
mod skeleton;
mod street_furniture;
mod systems;
mod terrain;
mod textures;
mod trees;
mod vegetation;
mod weather;

use terrive_core::WorldClock;
use terrive_core::ecs::{Schedule, World};
use terrive_math::Vec3;
use terrive_net::Conditions;
use terrive_platform::{App, Event, Flow, Key, Window, WindowConfig};
use terrive_render::{Draw, MeshData, MeshId, Overlay, Renderer, Scene};
use terrive_shared::components::{InZone, Motion, MoveInput, Mover, Transform};
use terrive_shared::map::{OUTDOOR, SharedMap, WorldMap, ZoneId, ZoneKind};

use camera::OrbitCamera;
use components::{CharacterLook, DisplayName, LocalPlayer, WalkAnim};
use input::Input;
use local::LocalSim;
use net::{NetClient, NetState};

/// T를 누르고 있으면 시간이 이만큼 빨리 흐른다 (오프라인일 때만)
const FAST_TIME: f64 = 40.0;

/// 한글 글꼴 (Noto Sans KR, SIL OFL 1.1 — assets/fonts/OFL.txt)
pub const FONT: &[u8] = include_bytes!("../../../assets/fonts/NotoSansKR-VF.ttf");

/// 공용 도형 (한 번만 GPU에 올린다). 월드 리소스로 들어간다.
#[derive(Debug, Clone, Copy)]
pub struct Meshes {
    /// 바깥 땅 전체
    pub plane: MeshId,
    /// 한 변 1인 바닥 사각형 (길, 실내 바닥, 매트)
    pub quad: MeshId,
    pub cube: MeshId,
    pub sphere: MeshId,
    pub cone: MeshId,
    /// 네모뿔 (지붕)
    pub pyramid: MeshId,
    /// 마을 밖 언덕과 먼 산 (월드 좌표)
    pub terrain: MeshId,
    /// 풀 조각 (2m 네모, 모양 여럿)
    pub grass_patches: [MeshId; 6],
    /// 들꽃 무리
    pub flower_patches: [MeshId; 3],
    /// 먼 숲의 나무 (잎 카드만): 침엽수 둘, 활엽수 둘
    pub far_trees: [MeshId; 4],
    /// 원기둥 (반지름 0.5, 높이 1)
    pub cylinder: MeshId,
    /// 차 지붕·유리창
    pub car_cabin: MeshId,
    /// 활엽수 (가지, 잎 카드)
    pub broadleaf: [(MeshId, MeshId); 4],
    /// 침엽수 (가지, 잎 카드)
    pub conifers: [(MeshId, MeshId); 2],
}

impl Meshes {
    pub fn upload(renderer: &mut Renderer) -> Self {
        Self {
            plane: renderer.upload_mesh(&MeshData::plane(terrive_shared::WORLD_HALF * 2.0, 20)),
            quad: renderer.upload_mesh(&MeshData::plane(1.0, 1)),
            cube: renderer.upload_mesh(&MeshData::cube()),
            sphere: renderer.upload_mesh(&MeshData::sphere(20, 14)),
            cone: renderer.upload_mesh(&MeshData::cone(10)),
            pyramid: renderer.upload_mesh(&MeshData::cone(4)),
            terrain: renderer.upload_mesh(&terrain::mesh()),
            grass_patches: std::array::from_fn(|i| {
                renderer.upload_mesh(&vegetation::grass_patch(0x6772_6173 + i as u64))
            }),
            flower_patches: std::array::from_fn(|i| {
                renderer.upload_mesh(&vegetation::flower_patch(0x666c_6f77 + i as u64))
            }),
            far_trees: std::array::from_fn(|i| {
                renderer.upload_mesh(&trees::far_tree(0x6661_7200 + i as u64, i < 2))
            }),
            cylinder: renderer.upload_mesh(&street_furniture::cylinder(16)),
            car_cabin: renderer.upload_mesh(&street_furniture::car_cabin()),
            broadleaf: std::array::from_fn(|i| {
                let t = trees::broadleaf(0x7472_6565 + i as u64);
                (
                    renderer.upload_mesh(&t.wood),
                    renderer.upload_mesh(&t.leaves),
                )
            }),
            conifers: std::array::from_fn(|i| {
                let t = trees::conifer(0x7069_6e65 + i as u64);
                (
                    renderer.upload_mesh(&t.wood),
                    renderer.upload_mesh(&t.leaves),
                )
            }),
        }
    }
}

/// 실내 구역인지
pub fn is_indoor(map: &WorldMap, zone: ZoneId) -> bool {
    map.zone(zone).is_some_and(|z| z.kind == ZoneKind::Indoor)
}

struct Client {
    window: Option<Window>,
    renderer: Option<Renderer>,
    world: World,
    schedule: Schedule,
    draws: Vec<Draw>,
    overlay: Overlay,
    /// 내 이름 (이름표에 표시)
    name: String,
    title: String,
    exit: bool,
    perf: perf::Perf,
    /// 벤치마크: 남은 시간 (초)
    bench: Option<f64>,
    /// 이번 프레임 장면 만들기에 든 시간 (ms)
    scene_ms: f32,
    /// 프로그램을 켠 때 (구름·바람·물결 시간)
    born: std::time::Instant,
    /// 일시정지 메뉴 (조작 키 바꾸기)
    menu: controls::Menu,
    /// 창이 앞에 있는지
    focused: bool,
}

/// 실행 옵션:
///   terrive_client [--server 주소:포트] [--name 이름] [--profile 계정이름] [--offline] [--screenshot 폴더]
///                  [--lag 왕복ms] [--jitter ms] [--loss %]   ← 지연 시뮬레이터 (시험용)
///                  [--bench 초]   ← 수직 동기화를 끄고 성능을 재어 찍은 뒤 끝낸다
///                                   (TERRIVE_BENCH_VSYNC=1이면 수직 동기화를 켠 채로 잰다)
struct Options {
    server: String,
    name: String,
    /// 이 PC에 보관하는 계정 이름 (여러 계정을 나눠 쓸 때)
    profile: String,
    offline: bool,
    conditions: Conditions,
    /// 지정하면 창을 띄우지 않고 이 폴더에 스크린샷만 저장하고 끝낸다
    screenshot: Option<String>,
    bench: Option<f64>,
}

impl Options {
    fn parse() -> Self {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let value = |flag: &str| {
            let i = args.iter().position(|a| a == flag)?;
            args.get(i + 1).cloned()
        };
        Self {
            server: value("--server")
                .unwrap_or_else(|| format!("127.0.0.1:{}", terrive_shared::protocol::DEFAULT_PORT)),
            name: value("--name").unwrap_or_default(),
            profile: value("--profile").unwrap_or_else(|| "default".into()),
            offline: args.iter().any(|a| a == "--offline"),
            conditions: Conditions::from_round_trip(
                value("--lag").and_then(|v| v.parse().ok()).unwrap_or(0),
                value("--jitter").and_then(|v| v.parse().ok()).unwrap_or(0),
                value("--loss").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            ),
            screenshot: value("--screenshot"),
            bench: value("--bench").and_then(|v| v.parse().ok()),
        }
    }
}

impl Client {
    fn new(options: Options) -> Self {
        let mut world = World::new();
        world.insert_resource(terrive_shared::new_world_clock());
        world.insert_resource::<SharedMap>(WorldMap::shared());
        let mut input = Input::default();
        input.bindings = controls::Bindings::load();
        world.insert_resource(input);
        world.insert_resource(chat::ChatState::default());
        world.insert_resource(actions::ActionState::default());
        world.insert_resource(net::WalletView::default());
        world.insert_resource(hud::WorkView::default());
        world.insert_resource(minimap::MapState::default());
        world.insert_resource(home::HomeView::default());
        world.insert_resource(play::FishView::default());
        world.insert_resource(garden::GardenView::default());
        world.insert_resource(race::RaceView::default());
        world.insert_resource(play::BallView::default());
        world.insert_resource(OrbitCamera::new());

        if options.offline {
            println!("[net] 오프라인 모드");
        } else {
            let connect = identity::load_or_create(&options.profile).and_then(|token| {
                let addr = terrive_net::resolve(&options.server)?;
                let trusted = identity::known_server_key(&options.server);
                NetClient::connect(
                    addr,
                    options.server.clone(),
                    trusted,
                    options.name.clone(),
                    token,
                    options.conditions,
                )
            });
            match connect {
                Ok(net) => {
                    println!("[net] 서버 {}에 접속 시도 중...", net.server());
                    world.insert_resource(net);
                }
                Err(e) => eprintln!(
                    "[net] 접속 준비 실패 ({}): {e}. 오프라인으로 실행합니다.",
                    options.server
                ),
            }
        }

        let mut schedule = Schedule::new();
        schedule.add("net_receive", net::net_receive);
        schedule.add("player_input", systems::player_input);
        schedule.add("player_actions", actions::player_actions);
        schedule.add("local_simulation", local::local_simulation);
        schedule.add("remote_interpolation", net::remote_interpolation);
        schedule.add("ball", play::ball_system);
        schedule.add("fishing_marker", play::fishing_marker);
        schedule.add("walk_animation", systems::walk_animation);
        schedule.add("camera_follow", systems::camera_follow);
        schedule.add("bubble_timer", hud::bubble_timer);
        schedule.add("chat", chat::chat_system);

        Self {
            window: None,
            renderer: None,
            world,
            schedule,
            draws: Vec::new(),
            overlay: Overlay::default(),
            name: if options.name.trim().is_empty() {
                "나".into()
            } else {
                options.name.trim().to_string()
            },
            title: String::new(),
            exit: false,
            perf: perf::Perf::new(options.bench.is_some()),
            bench: options.bench,
            scene_ms: 0.0,
            born: std::time::Instant::now(),
            menu: controls::Menu::default(),
            focused: false,
        }
    }

    fn spawn_local_player(&mut self) {
        let map = self.world.resource::<SharedMap>().clone();
        self.world.insert_resource(LocalSim::new(Vec3::ZERO, map));
        let player = self.world.spawn_with((
            Transform::at(Vec3::ZERO),
            Mover::default(),
            MoveInput::default(),
            Motion {
                on_ground: true,
                ..Default::default()
            },
            WalkAnim::default(),
            CharacterLook::from_index(0),
            LocalPlayer,
            InZone(OUTDOOR),
        ));
        self.world.insert(player, DisplayName(self.name.clone()));
    }

    fn render(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let Some((w, h)) = self.renderer.as_ref().map(|r| r.size()) else {
            return Ok(());
        };
        let started = std::time::Instant::now();
        let zone = systems::current_zone(&self.world);
        let night = environment::night_factor(self.world.resource::<WorldClock>().hour());
        let camera = self.world.resource::<OrbitCamera>().camera();
        systems::collect_draws(&self.world, zone, night, camera.position, &mut self.draws);
        let clock = self.world.resource::<WorldClock>();
        let now = terrive_shared::weather::weather_at(clock.day(), clock.hour());
        let indoor = is_indoor(self.world.resource::<SharedMap>(), zone);
        let lighting = if indoor {
            garden::draws(
                self.world.resource::<garden::GardenView>(),
                zone,
                (clock.hour() * 60.0) as f32 % 1000.0,
                self.world.resource::<Meshes>(),
                &mut self.draws,
            );
            environment::indoor_lighting()
        } else {
            let mut l = environment::lighting(clock);
            weather::apply(&mut l, &now);
            let seconds =
                (clock.day() as f64 * 24.0 + clock.hour()) * 3600.0 / terrive_shared::TIME_SCALE;
            weather::particles(
                &now,
                camera.target,
                seconds,
                self.world.resource::<Meshes>(),
                &mut self.draws,
            );
            race::draws(
                self.world.resource::<race::RaceView>(),
                seconds as f32 % 1000.0,
                self.world.resource::<Meshes>(),
                &mut self.draws,
            );
            if terrive_shared::play::festival_on(clock.hour()) {
                scenery::festival_draws(
                    self.world.resource::<Meshes>(),
                    seconds as f32 % 1000.0,
                    &mut self.draws,
                );
            }
            l
        };
        let network = self.network_status();
        let place = systems::place_name(&self.world, zone);
        let status = hud::Status {
            place: &place,
            weather: now.kind.name(),
            play: play::status_lines(&self.world, zone, clock.hour()),
            day: clock.day(),
            hour: clock.hour(),
            work: if self.online() {
                hud::work_line(self.world.resource::<hud::WorkView>(), clock.hour())
            } else {
                None
            },
            network: &network,
        };
        hud::build(
            &self.world,
            zone,
            (w as f32, h as f32),
            &status,
            &self.world.resource::<Input>().bindings.hint(),
            self.world.resource::<chat::ChatState>(),
            self.world.resource::<actions::ActionState>(),
            self.world.resource::<net::WalletView>(),
            &mut self.overlay,
        );
        self.perf.draw(&mut self.overlay, h as f32);
        let bindings = self.world.resource::<Input>().bindings.clone();
        self.menu
            .draw(&bindings, (w as f32, h as f32), &mut self.overlay);
        self.scene_ms = started.elapsed().as_secs_f32() * 1000.0;
        let scene = Scene {
            camera,
            time: (self.born.elapsed().as_secs_f64() % 10_000.0) as f32,
            lighting,
            draws: &self.draws,
            overlay: &self.overlay,
        };
        match &mut self.renderer {
            Some(r) => r.render(&scene),
            None => Ok(()),
        }
    }

    fn network_status(&self) -> String {
        match self.world.try_resource::<NetClient>().map(|n| &n.state) {
            None => "오프라인".to_string(),
            Some(NetState::Connecting) => "서버 접속 중...".to_string(),
            Some(NetState::Connected { players, .. }) => {
                let ping = self.world.resource::<NetClient>().ping_ms();
                match ping {
                    Some(ms) => format!("온라인 {players}명 · 핑 {ms:.0}ms"),
                    None => format!("온라인 {players}명"),
                }
            }
            Some(NetState::Rejected(reason)) => format!("접속 거부: {reason}"),
        }
    }

    fn online(&self) -> bool {
        self.world
            .try_resource::<NetClient>()
            .is_some_and(|n| matches!(n.state, NetState::Connected { .. }))
    }

    fn update_title(&mut self) {
        let zone = systems::current_zone(&self.world);
        let place = systems::place_name(&self.world, zone);
        let title = format!("Terrive — {place}");
        if title != self.title {
            if let Some(win) = &self.window {
                win.set_title(&title);
            }
            self.title = title;
        }
    }

    /// 입력창이 열려 있을 때의 키·글자 입력
    fn chat_event(&mut self, event: Event) {
        let chat = self.world.resource_mut::<chat::ChatState>();
        let mut close = false;
        let mut said = None;
        match event {
            Event::Text(text) => chat.type_text(&text),
            Event::Preedit(text) => chat.preedit = text,
            Event::Key {
                key: Key::Backspace,
                pressed: true,
            } => chat.backspace(),
            Event::Key {
                key: Key::Escape,
                pressed: true,
            } => {
                chat.cancel();
                close = true;
            }
            Event::Key {
                key: Key::Enter,
                pressed: true,
            } => {
                said = chat.submit();
                close = true;
            }
            _ => {}
        }
        if close && let Some(w) = &self.window {
            w.set_text_input(false);
        }
        if let Some(text) = said {
            self.say(text);
        }
    }

    /// 내가 한 말: 머리 위 말풍선, 대화 기록, (접속 중이면) 서버로
    fn say(&mut self, text: String) {
        let player = self.world.query::<LocalPlayer>().map(|(e, _)| e).next();
        if let Some(e) = player {
            self.world.insert(
                e,
                components::ChatBubble {
                    text: text.clone(),
                    remaining: components::BUBBLE_SECS,
                },
            );
        }
        let online = self.online();
        let name = self.name.clone();
        let chat = self.world.resource_mut::<chat::ChatState>();
        chat.add_line(&name, &text, true);
        if online {
            chat.queue_send(text);
        }
    }

    /// 게임 중(메뉴가 닫혀 있고 창이 앞에 있을 때)에는 마우스를 가둬 시점을 돌리고, 아니면 커서를 보인다
    fn update_cursor(&mut self) {
        let capture = self.focused && !self.menu.is_open() && self.bench.is_none();
        self.world.resource_mut::<Input>().captured = capture;
        if let Some(w) = &self.window {
            w.set_cursor_captured(capture);
        }
    }

    fn quit(&mut self) -> Flow {
        if let Some(net) = self.world.try_resource_mut::<NetClient>() {
            net.say_goodbye();
        }
        Flow::Exit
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
        if self.bench.is_some() && std::env::var_os("TERRIVE_BENCH_VSYNC").is_none() {
            renderer.set_vsync(false);
        }
        if let Err(e) = renderer.set_font(FONT) {
            eprintln!("글꼴을 읽지 못했습니다 (글자 없이 실행): {e}");
        }
        textures::load(&mut renderer);
        let meshes = Meshes::upload(&mut renderer);
        self.world.insert_resource(meshes);
        let models = models::Models::upload(&mut renderer);
        self.world.insert_resource(models);
        let map = self.world.resource::<SharedMap>().clone();
        renderer.set_map_image(&minimap::image(&map));
        scenery::spawn(&mut self.world, &map, &meshes);
        self.spawn_local_player();
        println!(
            "[client] 엔티티 {}개, 시스템: {}",
            self.world.entity_count(),
            self.schedule.names().collect::<Vec<_>>().join(" → ")
        );

        self.renderer = Some(renderer);
        self.window = Some(window.clone());
        self.focused = true;
        self.update_cursor();
    }

    fn event(&mut self, event: Event) {
        if let Event::Resized { width, height } = event
            && let Some(r) = &mut self.renderer
        {
            r.resize(width, height);
        }
        match &event {
            Event::Focused(on) => {
                self.focused = *on;
                if !on {
                    self.world.resource_mut::<Input>().release_all();
                }
                self.update_cursor();
                return;
            }
            Event::CursorMoved { x, y } => {
                self.menu.cursor_moved(*x, *y);
                return;
            }
            _ => {}
        }
        // 메뉴가 열려 있으면 메뉴가 입력을 모두 받는다
        if self.menu.is_open() {
            let mut bindings = self.world.resource::<Input>().bindings.clone();
            let result = match event {
                Event::Key { key, pressed: true } => self.menu.key(key, &mut bindings),
                Event::MouseButton {
                    button: terrive_platform::MouseButton::Left,
                    pressed: true,
                } => self.menu.click(&mut bindings),
                _ => controls::MenuResult::None,
            };
            self.world.resource_mut::<Input>().bindings = bindings;
            match result {
                controls::MenuResult::Quit => self.exit = true,
                controls::MenuResult::Resume => self.update_cursor(),
                controls::MenuResult::None => {}
            }
            return;
        }
        if self.world.resource::<chat::ChatState>().typing {
            self.chat_event(event);
            return;
        }
        match event {
            // 창을 누르면 다시 마우스로 시점을 돌린다 (다른 창에 갔다 왔을 때)
            Event::MouseButton {
                button: terrive_platform::MouseButton::Left,
                pressed: true,
            } if !self.world.resource::<Input>().captured => {
                self.update_cursor();
            }
            Event::Key {
                key: Key::Escape,
                pressed: true,
            } => {
                // 열린 창이 있으면 닫고, 없으면 메뉴를 연다
                let actions = self.world.resource_mut::<actions::ActionState>();
                if actions.window != actions::Window::None {
                    actions.window = actions::Window::None;
                } else {
                    self.world.resource_mut::<Input>().release_all();
                    self.menu.open();
                    self.update_cursor();
                }
                return;
            }
            Event::Key {
                key: Key::F3,
                pressed: true,
            } => {
                self.perf.show = !self.perf.show;
                return;
            }
            Event::Key {
                key: Key::Enter,
                pressed: true,
            } => {
                // 입력창 열기: 움직이던 키는 놓은 것으로 하고, 입력기(한글)를 켠다
                self.world.resource_mut::<Input>().release_all();
                self.world.resource_mut::<chat::ChatState>().open();
                if let Some(w) = &self.window {
                    w.set_text_input(true);
                }
                return;
            }
            _ => {}
        }
        self.world.resource_mut::<Input>().handle(event);
    }

    fn frame(&mut self, dt: f64) -> Flow {
        if self.exit {
            return self.quit();
        }
        let frame_ms = (dt * 1000.0) as f32;
        let dt = dt.min(0.1); // 창을 끌거나 멈췄다 돌아와도 순간이동하지 않게
        let started = std::time::Instant::now();
        // 온라인이면 시각은 서버가 정한다
        let time_scale = if !self.online() && self.world.resource::<Input>().held(Key::T) {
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
        let update_ms = started.elapsed().as_secs_f32() * 1000.0;

        if let Err(e) = self.render() {
            eprintln!("렌더링 오류: {e}");
            return self.quit();
        }
        let stats = self
            .renderer
            .as_ref()
            .map(|r| r.stats())
            .unwrap_or_default();
        let sample = perf::Sample {
            frame: frame_ms,
            update: update_ms,
            scene: self.scene_ms,
            acquire: stats.acquire_ms,
            encode: stats.encode_ms,
        };
        let summary = self.perf.record(sample, stats);
        if let Some(left) = &mut self.bench {
            if let Some(s) = summary {
                println!("[bench] {}", s.line());
            }
            *left -= dt;
            if *left <= 0.0 {
                if let Some(report) = self.perf.report() {
                    println!("[bench] 평균: {report}");
                }
                return self.quit();
            }
        }
        Flow::Continue
    }
}

fn main() {
    let options = Options::parse();
    if let Some(dir) = &options.screenshot {
        if let Err(e) = screenshot::run(std::path::Path::new(dir)) {
            eprintln!("스크린샷 실패: {e}");
            std::process::exit(1);
        }
        return;
    }
    let config = WindowConfig {
        title: "Terrive".into(),
        width: 1280,
        height: 720,
    };
    if let Err(e) = terrive_platform::run(config, Client::new(options)) {
        eprintln!("실행 오류: {e}");
        std::process::exit(1);
    }
}
