mod actions;
mod architecture;
mod bend;
mod camera;
mod character;
mod chat;
mod cloth;
mod components;
mod controls;
mod creator;
mod cursor;
mod environment;
mod expression;
mod face;
mod figure;
mod flesh;
mod garden;
mod gear;
mod graphics;
mod ground;
mod guide;
mod home;
mod hud;
mod identity;
mod input;
mod item_art;
mod keepers;
mod loading;
mod local;
mod menu;
mod minimap;
mod models;
mod motion_shots;
mod moves;
mod music;
mod nature;
mod net;
mod pacer;
mod perf;
mod play;
mod props;
mod race;
mod recordings;
mod scenery;
mod screenshot;
mod shop_rooms;
mod signs;
mod skeleton;
mod sounds;
mod street_furniture;
mod systems;
mod talking;
mod terrain;
mod textures;
mod title;
mod trees;
mod ui;
mod vegetation;
mod water;
mod weather;
mod wheel;
mod windows;

use terrive_core::WorldClock;
use terrive_core::ecs::{Schedule, World};
use terrive_math::Vec3;
use terrive_net::Conditions;
use terrive_platform::{App, Event, Flow, Key, Window, WindowConfig};
use terrive_render::{DrawList, MeshData, MeshId, Overlay, Renderer, Scene};
use terrive_shared::components::{InZone, Motion, MoveInput, Mover, Transform};
use terrive_shared::map::{OUTDOOR, SharedMap, WorldMap, ZoneId, ZoneKind};
use terrive_shared::protocol::ClientMsg;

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
/// 호수·연못 물가가 충돌 원보다 안쪽으로 들어가는 최대 거리와 모양 시드
pub const LAKE_INSET: f32 = 1.6;
pub const LAKE_SALT: u32 = 11;
pub const POND_INSET: f32 = 0.5;
pub const POND_SALT: u32 = 23;
/// 바다 물가 띠의 깊이 (그 너머는 넓은 바다 판)
pub const SEA_STRIP: f32 = 120.0;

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
    /// 멀리서 쓰는 성긴 풀 조각 (가운데쯤, 먼 곳)
    pub grass_patches_lod: [[MeshId; 6]; 2],
    /// 들꽃 무리
    pub flower_patches: [MeshId; 3],
    /// 먼 숲의 나무 (잎 카드만): 침엽수 둘, 활엽수 둘
    pub far_trees: [MeshId; 4],
    /// 원기둥 (반지름 0.5, 높이 1)
    pub cylinder: MeshId,
    /// 활엽수 (가지, 잎 카드)
    pub broadleaf: [(MeshId, MeshId); 4],
    /// 침엽수 (가지, 잎 카드)
    pub conifers: [(MeshId, MeshId); 2],
    /// 호수·연못 물 (물가까지 거리를 담은 메시)과 물가 모래
    pub lake_water: MeshId,
    pub lake_bank: MeshId,
    pub pond_water: MeshId,
    pub pond_bank: MeshId,
    /// 바다 물가 띠와 해변 모래밭
    pub sea_strip: MeshId,
    pub beach: MeshId,
}

impl Meshes {
    pub fn upload(renderer: &mut Renderer) -> Self {
        Self {
            plane: renderer.upload_mesh(&MeshData::plane(terrive_shared::WORLD_HALF * 2.0, 20)),
            quad: renderer.upload_mesh(&MeshData::plane(1.0, 1)),
            cube: renderer.upload_mesh(&MeshData::rounded_box()),
            sphere: renderer.upload_mesh(&MeshData::sphere(20, 14)),
            cone: renderer.upload_mesh(&MeshData::cone(10)),
            pyramid: renderer.upload_mesh(&MeshData::cone(4)),
            lake_water: renderer.upload_mesh(&water::pond_water(
                terrive_shared::city::LAKE_RADIUS,
                LAKE_INSET,
                LAKE_SALT,
            )),
            lake_bank: renderer.upload_mesh(&water::pond_bank(
                terrive_shared::city::LAKE_RADIUS,
                LAKE_INSET,
                5.0,
                LAKE_SALT,
            )),
            pond_water: renderer.upload_mesh(&water::pond_water(
                terrive_shared::play::POND_RADIUS,
                POND_INSET,
                POND_SALT,
            )),
            pond_bank: renderer.upload_mesh(&water::pond_bank(
                terrive_shared::play::POND_RADIUS,
                POND_INSET,
                1.6,
                POND_SALT,
            )),
            sea_strip: renderer.upload_mesh(&water::sea_strip(
                terrive_shared::WORLD_HALF + 3.0,
                SEA_STRIP,
            )),
            beach: renderer.upload_mesh(&water::beach(
                terrive_shared::WORLD_HALF + 3.0,
                terrive_shared::city::SEA_Z - terrive_shared::city::BEACH_Z + 1.0,
            )),
            terrain: renderer.upload_mesh(&terrain::mesh()),
            grass_patches: std::array::from_fn(|i| {
                renderer.upload_mesh(&vegetation::grass_patch(0x6772_6173 + i as u64))
            }),
            grass_patches_lod: std::array::from_fn(|lod| {
                std::array::from_fn(|i| {
                    renderer.upload_mesh(&vegetation::grass_patch_lod(
                        0x6772_6173 + i as u64,
                        lod + 1,
                    ))
                })
            }),
            flower_patches: std::array::from_fn(|i| {
                renderer.upload_mesh(&vegetation::flower_patch(0x666c_6f77 + i as u64))
            }),
            far_trees: std::array::from_fn(|i| {
                renderer.upload_mesh(&trees::far_tree(0x6661_7200 + i as u64, i < 2))
            }),
            cylinder: renderer.upload_mesh(&street_furniture::cylinder(16)),
            broadleaf: std::array::from_fn(|i| {
                upload_tree(renderer, &trees::broadleaf(0x7472_6565 + i as u64))
            }),
            conifers: std::array::from_fn(|i| {
                upload_tree(renderer, &trees::conifer(0x7069_6e65 + i as u64))
            }),
        }
    }
}

/// 나무를 올리고, 멀리서는 잎이 적고 큰 단계로 바꿔 그리게 한다 (잎이 겹쳐 그려지는 일이 줄어든다)
fn upload_tree(renderer: &mut Renderer, t: &trees::TreeMesh) -> (MeshId, MeshId) {
    let wood = renderer.upload_mesh(&t.wood);
    let leaves = renderer.upload_mesh(&t.leaves);
    let near = renderer.upload_mesh(&t.leaves_lod[0]);
    let far = renderer.upload_mesh(&t.leaves_lod[1]);
    renderer.set_lods(
        leaves,
        &[(TREE_LOD_DISTANCE[0], near), (TREE_LOD_DISTANCE[1], far)],
    );
    (wood, leaves)
}

/// 나무 잎을 단순화하는 거리 (m)
const TREE_LOD_DISTANCE: [f32; 2] = [45.0, 90.0];

/// 실내 구역인지
pub fn is_indoor(map: &WorldMap, zone: ZoneId) -> bool {
    map.zone(zone).is_some_and(|z| z.kind == ZoneKind::Indoor)
}

struct Client {
    window: Option<Window>,
    renderer: Option<Renderer>,
    world: World,
    schedule: Schedule,
    draws: DrawList,
    overlay: Overlay,
    /// 내 이름 (이름표에 표시)
    name: String,
    title: String,
    exit: bool,
    perf: perf::Perf,
    /// 프레임을 고른 간격으로 내기
    pacer: pacer::Pacer,
    /// 벤치마크: 남은 시간 (초)
    bench: Option<f64>,
    /// 벤치마크 기록 (처음 2초는 데우는 시간이라 뺀다)
    bench_log: perf::BenchLog,
    /// 이번 프레임 장면 만들기에 든 시간 (ms)
    scene_ms: f32,
    /// 프로그램을 켠 때 (구름·바람·물결 시간)
    born: std::time::Instant,
    /// 일시정지 메뉴 (조작 키 바꾸기)
    menu: menu::Menu,
    /// 프레임을 지키려고 3D 해상도를 맞추는 것
    auto_scale: pacer::AutoScale,
    /// 지금 켜져 있는 수직 동기화
    vsync: bool,
    /// 창이 앞에 있는지
    focused: bool,
    /// 마지막으로 창에 맞춘 화면 모드와 창 크기
    display_applied: Option<(terrive_platform::DisplayMode, (u32, u32))>,
    /// F11·Alt+Enter로 창 모드에서 돌아갈 때 쓸 전체 화면 종류
    last_fullscreen: terrive_platform::DisplayMode,
    /// 불러오기 화면 (다 걷히면 None)
    loading: Option<loading::Loading>,
    /// 마지막으로 정한 마우스 가두기 (같으면 다시 부르지 않는다)
    /// 입력기(한글)가 켜져 있는지
    text_input: bool,
    captured: Option<bool>,
    /// 메인 화면 (게임 중이면 None)
    front: Option<title::Title>,
    /// 지금 쓰는 프로필과 그 캐릭터의 마지막 모습
    profile: String,
    card: Option<identity::Card>,
    card_timer: f32,
    /// 게임에 막 들어왔다 (화면이 밝아지는 중)
    entered: Option<std::time::Instant>,
    options: Options,
}

/// 실행 옵션:
///   terrive_client [--server 주소:포트] [--name 이름] [--profile 계정이름] [--offline] [--screenshot 폴더]
///                  [--lag 왕복ms] [--jitter ms] [--loss %]   ← 지연 시뮬레이터 (시험용)
///                  [--bench 초]   ← 수직 동기화를 끄고 성능을 재어 찍은 뒤 끝낸다
///                                   (TERRIVE_BENCH_VSYNC=1이면 수직 동기화를 켠 채로 잰다)
#[derive(Clone)]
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
    /// 메인 화면을 건너뛰고 바로 들어간다 (--profile·--name·--offline·--bench)
    direct: bool,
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
            direct: ["--profile", "--name", "--offline", "--bench"]
                .iter()
                .any(|f| args.iter().any(|a| a == f)),
            bench: value("--bench").and_then(|v| v.parse().ok()),
        }
    }
}

/// 한 캐릭터로 노는 동안의 것들을 처음 상태로 (캐릭터를 바꿀 때 앞사람 것이 남지 않게)
fn fresh_session(world: &mut World, profile: &str) {
    world.insert_resource(terrive_shared::new_world_clock());
    world.insert_resource(chat::ChatState::default());
    world.insert_resource(net::MeView::default());
    world.insert_resource(net::SocialView::default());
    world.insert_resource(actions::DressUp::default());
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
    world.insert_resource(windows::Windows::load(profile));
    world.insert_resource(ground::GroundView::default());
}

fn connect(world: &mut World, options: &Options, profile: &str, name: &str) -> std::io::Result<()> {
    let token = identity::load_or_create(profile)?;
    let addr = terrive_net::resolve(&options.server)?;
    let net = NetClient::connect(
        addr,
        options.server.clone(),
        identity::known_server_key(&options.server),
        name.to_string(),
        token,
        options.conditions,
    )?;
    println!("[net] 서버 {}에 접속 시도 중...", net.server());
    world.insert_resource(net);
    Ok(())
}

impl Client {
    fn new(options: Options) -> Self {
        let mut world = World::new();
        world.insert_resource::<SharedMap>(WorldMap::shared());
        let mut input = Input::default();
        input.bindings = controls::Bindings::load();
        world.insert_resource(input);
        fresh_session(&mut world, &options.profile);
        if options.offline {
            println!("[net] 오프라인 모드");
        } else if options.direct
            && let Err(e) = connect(&mut world, &options, &options.profile, &options.name)
        {
            eprintln!(
                "[net] 접속 준비 실패 ({}): {e}. 오프라인으로 실행합니다.",
                options.server
            );
        }

        let graphics = graphics::Graphics::load_or_env();
        world.insert_resource(sounds::SoundQueue::default());
        // 성능을 잴 때는 소리를 내지 않는다
        if options.bench.is_none()
            && let Some(s) = sounds::Sounds::open(graphics.volumes)
        {
            world.insert_resource(s);
        }

        let mut schedule = Schedule::new();
        schedule.add("net_receive", net::net_receive);
        schedule.add("player_input", systems::player_input);
        schedule.add("player_actions", actions::player_actions);
        schedule.add("local_simulation", local::local_simulation);
        schedule.add("remote_interpolation", net::remote_interpolation);
        schedule.add("ball", play::ball_system);
        schedule.add("fishing_marker", play::fishing_marker);
        schedule.add("keepers", keepers::keepers);
        schedule.add("look_at_partner", talking::look_at_partner);
        schedule.add("walk_animation", systems::walk_animation);
        schedule.add("camera_follow", systems::camera_follow);
        schedule.add("bubble_timer", hud::bubble_timer);
        schedule.add("chat", chat::chat_system);
        schedule.add("sound", sounds::sound_system);

        Self {
            window: None,
            renderer: None,
            world,
            schedule,
            draws: DrawList::default(),
            overlay: Overlay::default(),
            name: if options.name.trim().is_empty() {
                "나".into()
            } else {
                options.name.trim().to_string()
            },
            title: String::new(),
            exit: false,
            perf: perf::Perf::new(options.bench.is_some()),
            pacer: pacer::Pacer::new(60.0),
            bench: options.bench,
            bench_log: perf::BenchLog::default(),
            scene_ms: 0.0,
            born: std::time::Instant::now(),
            menu: menu::Menu::with_graphics(graphics),
            auto_scale: pacer::AutoScale::default(),
            vsync: true,
            focused: false,
            display_applied: None,
            last_fullscreen: terrive_platform::DisplayMode::Borderless,
            loading: None,
            captured: None,
            text_input: false,
            front: (!options.direct).then(|| title::Title::open(false)),
            card: identity::load_card(&options.profile),
            profile: options.profile.clone(),
            card_timer: 0.0,
            entered: None,
            options,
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

    /// 이 캐릭터로 놀 준비: 앞사람 것을 치우고 내 캐릭터를 새로 세운다
    fn start_session(&mut self, profile: &str) {
        self.world.remove_resource::<NetClient>();
        let old: Vec<_> = self
            .world
            .query::<LocalPlayer>()
            .map(|(e, _)| e)
            .chain(self.world.query::<components::Remote>().map(|(e, _)| e))
            .collect();
        for e in old {
            self.world.despawn(e);
        }
        home::clear_decor(&mut self.world);
        fresh_session(&mut self.world, profile);
        self.profile = profile.to_string();
        self.card = identity::load_card(profile);
        self.card_timer = 0.0;
        if let Some(c) = &self.card {
            self.name = c.name.clone();
            // 만들 때 이미 꾸몄다: 들어가자마자 꾸미기 창을 열지 않는다
            self.world
                .resource_mut::<actions::DressUp>()
                .already_chosen();
        }
        self.spawn_local_player();
        if let Some(c) = &self.card {
            let look = CharacterLook::from_avatar(c.look);
            let me = self.world.query::<LocalPlayer>().map(|(e, _)| e).next();
            if let Some(e) = me {
                self.world.insert(e, look);
            }
        }
    }

    /// 게임에서 캐릭터 고르기로
    fn back_to_title(&mut self) {
        self.keep_card();
        self.start_session("default");
        self.front = Some(title::Title::open(true));
        self.captured = None;
        self.sync_cursor();
    }

    /// 메인 화면이 부탁한 일
    fn title_request(&mut self, r: title::Request) {
        use title::Request;
        match r {
            Request::Join(profile) => {
                self.start_session(&profile);
                let name = self.card.as_ref().map_or(String::new(), |c| c.name.clone());
                if let Err(e) = connect(&mut self.world, &self.options, &profile, &name)
                    && let Some(t) = &mut self.front
                {
                    t.fail(format!("접속을 준비하지 못했어요: {e}"));
                }
            }
            Request::Leave => {
                self.world.remove_resource::<NetClient>();
            }
            Request::Alone => {
                self.world.remove_resource::<NetClient>();
                self.enter_game();
            }
            Request::Settings => {
                self.menu.on_title = true;
                self.menu.open_settings(0);
            }
            Request::Quit => self.exit = true,
            Request::TextInput(on) => {
                if let Some(w) = &self.window {
                    w.set_text_input(on);
                }
            }
        }
    }

    fn enter_game(&mut self) {
        if let Some(mut t) = self.front.take() {
            t.clear(&mut self.world);
        }
        self.menu.on_title = false;
        // 메인 화면에서 감춰 둔 내 캐릭터를 다시 보인다
        let distance = self
            .world
            .resource::<Input>()
            .bindings
            .get(controls::Opt::Distance);
        let camera = self.world.resource_mut::<OrbitCamera>();
        camera.first_person = false;
        camera.distance = distance;
        self.entered = Some(std::time::Instant::now());
        self.captured = None;
        self.sync_cursor();
    }

    /// 접속 중: 서버가 받아 주면 게임으로, 거절하면 까닭을 보여 준다
    fn watch_join(&mut self) {
        let Some(t) = &mut self.front else { return };
        if t.screen != title::Screen::Joining {
            return;
        }
        let Some(net) = self.world.try_resource::<NetClient>() else {
            return;
        };
        if let NetState::Rejected(why) = &net.state {
            t.fail(format!("들어가지 못했어요: {why}"));
        } else if net.synced() {
            self.enter_game();
        }
    }

    /// 새로 만든 캐릭터의 이름과 모습을 서버에 알리고, 고르기 화면에 보일 카드를 적어 둔다
    fn keep_card(&mut self) {
        let me = self.world.resource::<net::MeView>();
        if self.options.bench.is_some() || !me.known || !self.online() {
            return;
        }
        let progress = me.progress;
        if progress.guide == terrive_shared::guide::Guide::Look {
            return;
        }
        let name = self
            .world
            .query2::<LocalPlayer, DisplayName>()
            .map(|(_, _, n)| n.0.clone())
            .next()
            .unwrap_or_default();
        if name.is_empty() {
            return;
        }
        let card = identity::Card {
            name,
            look: progress.avatar,
            coins: self.world.resource::<net::WalletView>().coins,
            day: self.world.resource::<WorldClock>().day() + 1,
            played: identity::now(),
        };
        if let Err(e) = identity::save_card(&self.profile, &card) {
            eprintln!("[계정] 캐릭터 카드를 적지 못함: {e}");
        }
        self.card = Some(card);
    }

    /// 만들기 화면에서 고른 모습을 처음 한 번 보낸다 (꾸미기 창을 다시 띄우지 않게)
    fn send_first_look(&mut self) {
        let me = self.world.resource::<net::MeView>();
        if !me.known || me.progress.guide != terrive_shared::guide::Guide::Look {
            return;
        }
        let Some(card) = self.card.take() else { return };
        if let Some(net) = self.world.try_resource_mut::<NetClient>() {
            net.request(|request| ClientMsg::SetLook {
                request,
                name: card.name,
                avatar: card.look,
            });
        }
    }

    /// 메인 화면 한 프레임: 뒤로 마을이 보이고 인물이 서 있다
    fn render_title(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let Some((w, h)) = self.renderer.as_ref().map(|r| r.size()) else {
            return Ok(());
        };
        let Some(title) = &mut self.front else {
            return Ok(());
        };
        let camera = title.camera();
        self.overlay.clear();
        if !self.menu.is_open() {
            title.draw(
                &mut self.overlay,
                (w as f32, h as f32),
                &self.options.server,
            );
        }
        let lighting = title_scene(&self.world, camera.position, &mut self.draws);
        let bindings = self.world.resource::<Input>().bindings.clone();
        self.menu
            .draw(&bindings, (w as f32, h as f32), self.overlay.layer());
        if let Some(l) = &mut self.loading {
            l.draw(self.overlay.layer(), (w as f32, h as f32));
        }
        let scene = Scene {
            camera,
            time: (self.born.elapsed().as_secs_f64() % 10_000.0) as f32,
            lighting,
            draws: &self.draws,
            bones: &self.draws.bones,
            overlay: &self.overlay,
        };
        match &mut self.renderer {
            Some(r) => r.render(&scene),
            None => Ok(()),
        }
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
        ground::draws(
            self.world.resource::<ground::GroundView>(),
            zone,
            (self.born.elapsed().as_secs_f64() % 1000.0) as f32,
            self.world.resource::<Meshes>(),
            &mut self.draws,
        );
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
                camera.position,
                seconds,
                self.world.resource::<Meshes>(),
                &mut self.draws,
            );
            weather::season_particles(
                terrive_shared::season::Season::of(clock.day()),
                &now,
                camera.target,
                camera.position,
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
            play: play::status_lines(&self.world, zone, clock.day(), clock.hour()),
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
            self.world.resource::<chat::ChatState>(),
            self.world.resource::<actions::ActionState>(),
            &mut self.overlay,
        );
        self.world
            .resource_scope::<windows::Windows, _>(|world, wins| {
                wins.draw(
                    world,
                    zone,
                    &status,
                    (w as f32, h as f32),
                    &mut self.overlay,
                )
            });
        if self.menu.graphics.show_fps {
            self.perf.draw_fps(&mut self.overlay, w as f32);
        }
        self.perf.draw(&mut self.overlay, h as f32);
        if self.perf.show && self.pacer.enabled {
            // 고르게 내기 목표 빠르기
            let mut t = terrive_render::Text::new(
                format!("고르게 내기 {:.0}fps", self.pacer.target_fps()),
                terrive_render::Anchor::Screen {
                    x: 12.0,
                    y: h as f32 - 76.0,
                },
                13.0,
                [1.0, 1.0, 0.85, 1.0],
            );
            t.background = Some([0.0, 0.0, 0.0, 0.55]);
            self.overlay.texts.push(t);
        }
        let input = self.world.resource::<Input>();
        let bindings = input.bindings.clone();
        if input.wheel.open {
            input.wheel.draw((w as f32, h as f32), &mut self.overlay);
        }
        // 메뉴와 불러오기 화면은 창들 위에
        self.menu
            .draw(&bindings, (w as f32, h as f32), self.overlay.layer());
        if let Some(l) = &mut self.loading {
            l.draw(self.overlay.layer(), (w as f32, h as f32));
        }
        // 메인 화면에서 막 들어왔다: 어둠이 걷힌다
        if let Some(at) = self.entered {
            let k = 1.0 - at.elapsed().as_secs_f32() / 0.7;
            if k <= 0.0 {
                self.entered = None;
            } else {
                self.overlay.layer().panels.push(terrive_render::Panel::new(
                    0.0,
                    0.0,
                    w as f32,
                    h as f32,
                    [0.004, 0.006, 0.014, k],
                ));
            }
        }
        self.scene_ms = started.elapsed().as_secs_f32() * 1000.0;
        let scene = Scene {
            camera,
            time: (self.born.elapsed().as_secs_f64() % 10_000.0) as f32,
            lighting,
            draws: &self.draws,
            bones: &self.draws.bones,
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
        let title = if self.front.is_some() {
            "Terrive".to_string()
        } else {
            let zone = systems::current_zone(&self.world);
            format!("Terrive — {}", systems::place_name(&self.world, zone))
        };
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
        let target = chat.target.clone();
        if close && let Some(w) = &self.window {
            w.set_text_input(false);
        }
        self.text_input = !close;
        let Some(text) = said else { return };
        match target {
            chat::Target::Chat => self.say(text),
            chat::Target::Name => {
                self.world.resource_mut::<windows::Windows>().draft_name = Some(text);
            }
            chat::Target::Whisper(to, _) => {
                if let Some(net) = self.world.try_resource_mut::<NetClient>() {
                    net.request(|request| ClientMsg::Whisper { request, to, text });
                }
            }
            chat::Target::Note => {
                if let Some(net) = self.world.try_resource_mut::<NetClient>() {
                    net.request(|request| ClientMsg::WriteNote { request, text });
                }
            }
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
        // 이름은 게임 안에서 바꿀 수 있다
        let name = self
            .world
            .query2::<LocalPlayer, DisplayName>()
            .map(|(_, _, n)| n.0.clone())
            .next()
            .unwrap_or_else(|| self.name.clone());
        let chat = self.world.resource_mut::<chat::ChatState>();
        chat.add_line(&name, &text, true);
        if online {
            chat.queue_send(text);
        }
    }

    /// 불러오기 한 단계
    fn load_step(&mut self, step: loading::Step) {
        use loading::Step;
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let started = std::time::Instant::now();
        match step {
            Step::Textures => textures::load(renderer),
            Step::Meshes => {
                let meshes = Meshes::upload(renderer);
                self.world.insert_resource(meshes);
            }
            Step::Models => {
                let models = models::Models::upload(renderer);
                self.world.insert_resource(models);
            }
            Step::Map => {
                let map = self.world.resource::<SharedMap>().clone();
                renderer.set_map_image(&minimap::image(&map));
                let city = architecture::Architecture::upload(renderer, &map);
                let props = props::Props::upload(renderer, &map);
                self.world.insert_resource(props);
                self.world.insert_resource(city);
            }
            Step::Town => {
                let map = self.world.resource::<SharedMap>().clone();
                let meshes = *self.world.resource::<Meshes>();
                scenery::spawn(&mut self.world, &map, &meshes);
            }
            Step::Player => {
                self.spawn_local_player();
                println!(
                    "[client] 엔티티 {}개, 시스템: {}",
                    self.world.entity_count(),
                    self.schedule.names().collect::<Vec<_>>().join(" → ")
                );
            }
            Step::Connect | Step::Done => return,
        }
        println!(
            "[loading] {step:?} {:.0}ms",
            started.elapsed().as_secs_f32() * 1000.0
        );
    }

    /// 세상이 아직 없을 때: 불러오기 화면만 그린다
    fn render_loading(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let Some((w, h)) = self.renderer.as_ref().map(|r| r.size()) else {
            return Ok(());
        };
        self.draws.clear();
        self.overlay.clear();
        if let Some(l) = &mut self.loading {
            l.draw(&mut self.overlay, (w as f32, h as f32));
        }
        let camera = self.world.resource::<OrbitCamera>().camera();
        let lighting = environment::lighting(self.world.resource::<WorldClock>());
        let scene = Scene {
            camera,
            time: 0.0,
            lighting,
            draws: &self.draws,
            bones: &self.draws.bones,
            overlay: &self.overlay,
        };
        match &mut self.renderer {
            Some(r) => r.render(&scene),
            None => Ok(()),
        }
    }

    /// 화질 설정을 렌더러·풀·프레임 빠르기에 맞춘다 (바뀐 것이 없으면 거의 일이 없다)
    fn apply_graphics(&mut self) {
        let g = self.menu.graphics;
        if let Some(r) = &mut self.renderer {
            let mut q = g.quality();
            q.render_scale = (q.render_scale * self.auto_scale.factor()).max(0.45);
            r.set_quality(q);
            // 벤치마크는 수직 동기화를 따로 정한다
            if g.vsync != self.vsync && self.bench.is_none() {
                r.set_vsync(g.vsync);
                self.vsync = g.vsync;
            }
        }
        if let Some(m) = self.world.try_resource_mut::<nature::Meadow>() {
            m.reach = g.grass;
        }
        self.pacer.cap = g.fps_cap;
        let muted = !self.focused;
        if let Some(s) = self.world.try_resource_mut::<sounds::Sounds>() {
            s.set_volumes(g.volumes, muted);
        }
        // 화면 모드: 바뀌었을 때만 창에 알린다 (창 모드가 아니면 창 크기는 상관없다)
        let want = (g.display, g.window_size);
        let changed = match self.display_applied {
            None => true,
            Some((mode, size)) => {
                mode != g.display
                    || (g.display == terrive_platform::DisplayMode::Windowed
                        && size != g.window_size)
            }
        };
        if changed && let Some(w) = &self.window {
            w.set_display_mode(g.display, g.window_size);
            println!("[window] 화면 모드 {:?}", g.display);
            self.display_applied = Some(want);
            if g.display != terrive_platform::DisplayMode::Windowed {
                self.last_fullscreen = g.display;
            }
        }
        // 창이 뒤에 있으면 아주 느리게 (벤치마크는 그대로)
        self.pacer.background = !self.focused && self.bench.is_none();
    }

    /// F11·Alt+Enter: 창 모드 ↔ 전체 화면 (고른 값은 저장한다)
    fn toggle_fullscreen(&mut self) {
        use terrive_platform::DisplayMode;
        let g = &mut self.menu.graphics;
        g.display = if g.display == DisplayMode::Windowed {
            self.last_fullscreen
        } else {
            DisplayMode::Windowed
        };
        g.save();
        self.apply_graphics();
    }

    /// 마우스를 가둘지 정해 바뀌었을 때만 창에 알리고, 커서 그림을 고른다.
    /// 게임 중에는 가둬 시점을 돌리고, 메뉴·창이 열렸거나 Alt를 누르고 있거나 불러오는 중이면 푼다
    fn sync_cursor(&mut self) {
        let input = self.world.resource::<Input>();
        let alt = input.held(Key::Alt);
        let wins = self.world.resource::<windows::Windows>();
        let capture = self.focused
            && !self.menu.is_open()
            && !wins.any_open()
            && !alt
            && self.loading.as_ref().is_none_or(|l| !l.blocking())
            && self.front.is_none()
            && self.bench.is_none();
        let look = if self.menu.is_open() {
            cursor::ARROW
        } else {
            wins.cursor_look()
        };
        self.world.resource_mut::<Input>().captured = capture;
        if let Some(w) = &self.window {
            if self.captured != Some(capture) {
                w.set_cursor_captured(capture);
            }
            w.set_cursor_image(look);
        }
        self.captured = Some(capture);
    }

    fn quit(&mut self) -> Flow {
        if self.front.is_none() {
            self.keep_card();
        }
        if let Some(net) = self.world.try_resource_mut::<NetClient>() {
            net.say_goodbye();
        }
        Flow::Exit
    }
}

/// 메인 화면의 하늘 시각: 해가 낮아 빛이 따뜻한 아침
const TITLE_HOUR: f64 = 9.0;

/// 메인 화면의 배경: 봄날 아침의 광장 (내 캐릭터는 아직 없다)
pub fn title_scene(world: &World, eye: Vec3, draws: &mut DrawList) -> terrive_render::Lighting {
    let night = environment::night_factor(TITLE_HOUR);
    systems::collect_draws(world, OUTDOOR, night, eye, draws);
    let mut clock = terrive_shared::new_world_clock();
    clock.set(0, TITLE_HOUR * 3600.0);
    environment::lighting(&clock)
}

impl App for Client {
    fn init(&mut self, window: &Window) {
        let (width, height) = window.size();
        terrive_render::prefer_msaa(self.menu.graphics.msaa);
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
        renderer.set_quality(self.menu.graphics.quality());
        self.menu.msaa_now = renderer.msaa();
        if let Err(e) = renderer.set_font(FONT) {
            eprintln!("글꼴을 읽지 못했습니다 (글자 없이 실행): {e}");
        }
        // 나머지(재질·모델·마을)는 불러오기 화면을 보이며 한 단계씩 한다
        self.loading = Some(loading::Loading::new());

        self.renderer = Some(renderer);
        self.window = Some(window.clone());
        self.pacer = pacer::Pacer::new(window.refresh_hz());
        // 성능 측정은 최대한 빨리 그려야 하므로 고르게 내기를 끈다
        self.pacer.enabled =
            self.bench.is_none() || std::env::var_os("TERRIVE_BENCH_PACE").is_some();
        self.focused = true;
        self.sync_cursor();
    }

    fn event(&mut self, event: Event) {
        if let Event::Resized { width, height } = event
            && let Some(r) = &mut self.renderer
        {
            if (width, height) != r.size() {
                println!("[window] 크기 {width}x{height}");
            }
            r.resize(width, height);
        }
        match &event {
            Event::Focused(on) => {
                self.focused = *on;
                if !on {
                    self.world.resource_mut::<Input>().release_all();
                }
                self.captured = None;
                self.sync_cursor();
                return;
            }
            Event::CursorMoved { x, y } => {
                if self.menu.is_open() {
                    let mut b = self.world.resource::<Input>().bindings.clone();
                    self.menu.cursor_moved(*x, *y, &mut b);
                    self.world.resource_mut::<Input>().bindings = b;
                    return;
                }
                if let Some(t) = &mut self.front {
                    t.event(&event);
                    return;
                }
                self.world
                    .resource_mut::<windows::Windows>()
                    .mouse_move(*x, *y);
                return;
            }
            _ => {}
        }
        // 불러오는 동안에는 입력을 받지 않는다
        if self.loading.as_ref().is_some_and(|l| l.blocking()) {
            return;
        }
        // F11: 창 모드 ↔ 전체 화면 (메뉴가 열려 있어도)
        if let Event::Key {
            key: Key::F11,
            pressed: true,
        } = event
        {
            self.toggle_fullscreen();
            return;
        }
        // 메뉴가 열려 있으면 메뉴가 입력을 모두 받는다
        if self.menu.is_open() {
            let mut bindings = self.world.resource::<Input>().bindings.clone();
            let result = match &event {
                Event::Key { key, pressed: true } => self.menu.key(*key, &mut bindings),
                Event::MouseButton {
                    button: terrive_platform::MouseButton::Left,
                    pressed: true,
                } => self.menu.press(&mut bindings),
                Event::MouseButton {
                    button: terrive_platform::MouseButton::Left,
                    pressed: false,
                } => {
                    self.menu.release(&bindings);
                    menu::MenuResult::None
                }
                _ => menu::MenuResult::None,
            };
            self.world.resource_mut::<Input>().bindings = bindings;
            if matches!(
                event,
                Event::Key { pressed: true, .. } | Event::MouseButton { pressed: true, .. }
            ) {
                sounds::cue(&mut self.world, sounds::Cue::Click);
            }
            match result {
                menu::MenuResult::Quit => self.exit = true,
                menu::MenuResult::Characters => self.back_to_title(),
                menu::MenuResult::Resume => self.sync_cursor(),
                menu::MenuResult::None => {}
            }
            return;
        }
        if let Some(t) = &mut self.front {
            if let Event::Key {
                key: Key::F3,
                pressed: true,
            } = event
            {
                self.perf.show = !self.perf.show;
            }
            let request = t.event(&event);
            if matches!(event, Event::MouseButton { pressed: true, .. }) {
                sounds::cue(&mut self.world, sounds::Cue::Click);
            }
            if let Some(r) = request {
                self.title_request(r);
            }
            return;
        }
        if self.world.resource::<chat::ChatState>().typing {
            self.chat_event(event);
            return;
        }
        // 내려놓기 확인 창: 키와 바퀴를 이 창이 받는다
        if self.world.resource::<windows::Windows>().asking() {
            match event {
                Event::Key { key, pressed: true } => {
                    self.world.resource_mut::<windows::Windows>().ask_key(key);
                    return;
                }
                Event::Scroll { lines } => {
                    self.world
                        .resource_mut::<windows::Windows>()
                        .ask_scroll(lines);
                    return;
                }
                // 놓은 키는 그대로 넘긴다 (걷던 키가 눌린 채 남지 않게)
                _ => {}
            }
        }
        let captured = self.world.resource::<Input>().captured;
        match event {
            // 커서가 보일 때: 창·단추가 먼저 받는다
            Event::MouseButton { button, pressed } if !captured => {
                let shift = self.world.resource::<Input>().held(Key::Shift);
                let used = self
                    .world
                    .resource_mut::<windows::Windows>()
                    .mouse_button(button, pressed, shift);
                if used {
                    if pressed {
                        sounds::cue(&mut self.world, sounds::Cue::Click);
                    }
                    return;
                }
                // 열린 창 없이 세상을 누르면 다시 마우스로 시점을 돌린다 (다른 창에 갔다 왔을 때)
                if button == terrive_platform::MouseButton::Left
                    && pressed
                    && !self.world.resource::<windows::Windows>().any_open()
                {
                    self.captured = None;
                    self.sync_cursor();
                    return;
                }
            }
            // 창 위에서 바퀴를 굴려도 시점을 당기지 않는다
            Event::Scroll { lines }
                if !captured && self.world.resource::<windows::Windows>().over_ui() =>
            {
                self.world.resource_mut::<windows::Windows>().scroll(lines);
                return;
            }
            Event::Key {
                key: Key::Escape,
                pressed: true,
            } => {
                // 열린 창이 있으면 맨 앞 창을 닫고, 없으면 메뉴를 연다
                if !self.world.resource_mut::<windows::Windows>().close_top() {
                    self.world.resource_mut::<Input>().release_all();
                    self.menu.open();
                    self.sync_cursor();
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
            } if self.world.resource::<Input>().held(Key::Alt) => {
                self.toggle_fullscreen();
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
        // 불러오는 중: 이 단계 화면을 보인 뒤 그 일을 한다 (한 프레임에 한 단계)
        if let Some(step) = self
            .loading
            .as_ref()
            .filter(|l| !l.world_ready())
            .map(|l| l.step)
        {
            if let Err(e) = self.render_loading() {
                eprintln!("렌더링 오류: {e}");
                return self.quit();
            }
            self.load_step(step);
            if let Some(l) = &mut self.loading {
                l.advance();
            }
            self.sync_cursor();
            return Flow::Continue;
        }
        let frame_ms = (dt * 1000.0) as f32;
        let dt = self.pacer.smooth_dt(dt).min(0.1); // 창을 끌거나 멈췄다 돌아와도 순간이동하지 않게
        let started = std::time::Instant::now();
        self.apply_graphics();
        // 온라인이면 시각은 서버가 정한다
        let time_scale = if !self.online() && self.world.resource::<Input>().held(Key::T) {
            FAST_TIME
        } else {
            1.0
        };
        self.world
            .resource_mut::<WorldClock>()
            .advance(dt * time_scale);

        if let Some(mut t) = self.front.take() {
            // 메인 화면: 접속만 처리하고 게임 입력은 받지 않는다
            net::net_receive(&mut self.world, dt as f32);
            t.update(&mut self.world, dt as f32);
            systems::walk_animation(&mut self.world, dt as f32);
            // 뒤에 서 있는 내 캐릭터는 감춘다
            self.world.resource_mut::<OrbitCamera>().first_person = true;
            sounds::sound_system(&mut self.world, dt as f32);
            self.world.resource_mut::<Input>().end_frame();
            self.front = Some(t);
            self.watch_join();
        } else {
            self.schedule.run(&mut self.world, dt as f32);
            if let Some(r) = &mut self.renderer {
                shop_rooms::follow(&mut self.world, r);
            }
            self.world.resource_mut::<Input>().end_frame();
            self.send_first_look();
            self.card_timer += dt as f32;
            if self.card_timer > 5.0 {
                self.card_timer = 0.0;
                self.keep_card();
            }
        }
        self.update_title();
        // 창 단추로 연 메뉴·지도
        let (menu, map) = {
            let wins = self.world.resource_mut::<windows::Windows>();
            (
                std::mem::take(&mut wins.menu_requested),
                std::mem::take(&mut wins.map_requested),
            )
        };
        if menu {
            self.world.resource_mut::<Input>().release_all();
            self.menu.open();
        }
        if map && let Some(m) = self.world.try_resource_mut::<minimap::MapState>() {
            m.big = !m.big;
        }
        // 서버에서 내 상태를 받았으면 (또는 오프라인이면) 불러오기 화면을 걷는다
        let server_ready = self.front.is_some()
            || self
                .world
                .try_resource::<NetClient>()
                .is_none_or(|n| n.synced() || matches!(n.state, NetState::Rejected(_)));
        if let Some(l) = &mut self.loading {
            l.wait_for_server(server_ready);
            if l.gone() {
                self.loading = None;
            }
        }
        // 창의 단추로 글쓰기를 시작했으면 입력기를 켠다
        if self.world.resource::<chat::ChatState>().typing && !self.text_input {
            self.text_input = true;
            self.world.resource_mut::<Input>().release_all();
            if let Some(w) = &self.window {
                w.set_text_input(true);
            }
        }
        self.sync_cursor();
        let update_ms = started.elapsed().as_secs_f32() * 1000.0;

        if let Some(at) = self.pacer.present_time(started)
            && let Some(r) = &mut self.renderer
        {
            r.set_present_at(at);
        }
        let drawn = if self.front.is_some() {
            self.render_title()
        } else {
            self.render()
        };
        if let Err(e) = drawn {
            eprintln!("렌더링 오류: {e}");
            return self.quit();
        }
        let stats = self
            .renderer
            .as_ref()
            .map(|r| r.stats())
            .unwrap_or_default();
        if let Some(r) = &self.renderer {
            self.pacer.end_frame(
                r.ready_at()
                    .saturating_duration_since(started)
                    .as_secs_f64(),
            );
        }
        // 그래픽 카드가 버거우면 3D 해상도를 낮춘다 (성능을 잴 때와 창이 뒤에 있을 때는 그대로)
        let auto = self.menu.graphics.auto_scale;
        let measured = self.bench.is_some();
        if auto == 0 || (measured && !self.pacer.enabled) {
            self.auto_scale.reset();
        } else if (self.focused || measured)
            && let Some(r) = &self.renderer
        {
            let gpu: f32 = r.gpu_times().iter().map(|(_, ms)| ms).sum();
            let budget = self.pacer.budget_ms(auto == 2);
            let was = self.auto_scale.factor();
            self.auto_scale.update(gpu, budget, dt as f32);
            let now = self.auto_scale.factor();
            if measured && now != was {
                println!(
                    "[scale] 3D 해상도 {:.0}% (GPU {gpu:.1}ms, 목표 {budget:.1}ms)",
                    now * 100.0
                );
            }
        }
        let sample = perf::Sample {
            frame: frame_ms,
            update: update_ms,
            scene: self.scene_ms,
            acquire: stats.acquire_ms,
            encode: stats.encode_ms,
        };
        let summary = self.perf.record(sample, stats);
        if self.bench.is_some() && std::env::var_os("TERRIVE_FRAME_LOG").is_some() {
            println!("[ft] {:.3}", sample.frame);
        }
        if self.bench.is_some() && sample.frame > 33.0 {
            // 튀는 프레임: 어디서 늦었는지
            println!(
                "[spike] {:.1}ms · 갱신 {:.2} · 장면 {:.2} · 기록 {:.2} · 보내기 {:.2} · 화면 내기 {:.2} · 받기 {:.2}",
                sample.frame,
                sample.update,
                sample.scene,
                stats.record_ms,
                stats.submit_ms,
                stats.present_ms,
                stats.acquire_ms
            );
        }
        if let Some(left) = self.bench {
            self.bench_log.frame(sample.frame);
            self.bench_log.shadow_redraw(stats.shadow_redraw);
            if let Some(s) = summary {
                let gpu = self
                    .renderer
                    .as_mut()
                    .map(|r| r.take_gpu_average())
                    .unwrap_or_default();
                self.bench_log.second(&s, &gpu);
                println!("[bench] {}", s.line());
                let st = self
                    .renderer
                    .as_ref()
                    .map(|r| r.stats())
                    .unwrap_or_default();
                println!(
                    "[bench] CPU ms (마지막 프레임): 기록 {:.2} (고르기 {:.2} · 올리기 {:.2} · 글자 {:.2}) · 보내기 {:.2} · 화면 내기 {:.2}",
                    st.record_ms,
                    st.cull_ms,
                    st.instances_ms,
                    st.overlay_ms,
                    st.submit_ms,
                    st.present_ms
                );
                println!(
                    "[bench] 삼각형 (천): 그림자 {} · 장면 {} · 외곽선 {}",
                    st.triangles[0] / 1000,
                    st.triangles[1] / 1000,
                    st.triangles[2] / 1000
                );
                if !gpu.is_empty() {
                    println!("[bench] GPU ms (1초 평균): {}", perf::gpu_line(&gpu));
                }
            }
            let left = left - dt;
            self.bench = Some(left);
            if left <= 0.0 {
                if let Some(report) = self.perf.report() {
                    println!("[bench] 평균: {report}");
                }
                for line in self.bench_log.report() {
                    println!("[bench] {line}");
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
        cursors: Some(cursor::make),
    };
    if let Err(e) = terrive_platform::run(config, Client::new(options)) {
        eprintln!("실행 오류: {e}");
        std::process::exit(1);
    }
}
