//! 스크린샷 모드: 창 없이 여러 시간대의 장면을 그려 PNG로 저장한다.
//! 그래픽 카드가 없는 CI 서버(소프트웨어 렌더러)에서도 돌아가서,
//! 실행 파일을 직접 못 돌리는 환경에서도 화면을 확인할 수 있다.
//!
//! 사용: terrive_client --screenshot <폴더>

use std::f32::consts::PI;
use std::path::Path;

use terrive_core::WorldClock;
use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_render::{Draw, Overlay, Renderer, Scene};
use terrive_shared::components::{InZone, Motion, Pose, Transform};
use terrive_shared::home::DecorPiece;
use terrive_shared::items;
use terrive_shared::map::{OFFICE, OUTDOOR, WorldMap, ZoneId, is_home};
use terrive_shared::weather::{Weather, WeatherNow};

use crate::actions::{ActionState, Window};
use crate::camera::OrbitCamera;
use crate::chat::ChatState;
use crate::components::{
    BUBBLE_SECS, CharacterLook, ChatBubble, DisplayName, LocalPlayer, WalkAnim,
};
use crate::net::WalletView;
use crate::{FONT, Meshes, environment, hud, is_indoor, scenery, systems, weather};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

struct Shot {
    name: &'static str,
    zone: ZoneId,
    hour: f64,
    focus: (f32, f32),
    yaw: f32,
    pitch: f32,
    distance: f32,
    /// 날씨를 정해서 찍는다 (None이면 맑음)
    weather: Option<Weather>,
}

/// 집 장면에 쓰는 집 구역
const SAMPLE_HOME: ZoneId = terrive_shared::map::HOME_BASE + 1;

/// 집 장면에 놓을 가구: (물건, x, z, 방향)
const SAMPLE_DECOR: [(u16, f32, f32, f32); 8] = [
    (items::RUG, 0.0, 0.5, 0.0),
    (items::SOFA, 0.0, -1.5, 0.0),
    (items::TABLE, 0.0, 1.0, 0.0),
    (items::BED, -2.5, -3.75, 0.0),
    (items::BOOKSHELF, 3.0, -4.75, 0.0),
    (items::LAMP, 2.0, -2.25, 0.0),
    (items::POTTED_PLANT, 5.25, -4.25, 0.0),
    (items::CHAIR, 1.25, 1.0, -PI / 2.0),
];

const SHOTS: [Shot; 30] = [
    Shot {
        name: "1_morning_town",
        zone: OUTDOOR,
        hour: 8.5,
        focus: (0.0, -10.0),
        yaw: 0.35,
        pitch: 0.28,
        distance: 24.0,
        weather: None,
    },
    Shot {
        name: "2_noon_plaza",
        zone: OUTDOOR,
        hour: 13.0,
        focus: (0.0, 0.0),
        yaw: -0.6,
        pitch: 0.42,
        distance: 13.0,
        weather: None,
    },
    Shot {
        name: "3_sunset_street",
        zone: OUTDOOR,
        hour: 17.6,
        focus: (-8.0, 2.0),
        yaw: -1.9,
        pitch: 0.22,
        distance: 16.0,
        weather: None,
    },
    Shot {
        name: "4_night_town",
        zone: OUTDOOR,
        hour: 22.5,
        focus: (0.0, -12.0),
        yaw: 0.6,
        pitch: 0.4,
        distance: 26.0,
        weather: None,
    },
    Shot {
        name: "5_town_overview",
        zone: OUTDOOR,
        hour: 11.0,
        focus: (0.0, -8.0),
        yaw: 0.3,
        pitch: 1.05,
        distance: 62.0,
        weather: None,
    },
    Shot {
        name: "6_office",
        zone: OFFICE,
        hour: 10.0,
        focus: (0.0, -0.5),
        yaw: 0.0,
        pitch: 0.9,
        distance: 21.0,
        weather: None,
    },
    Shot {
        name: "7_office_desks",
        zone: OFFICE,
        hour: 10.0,
        focus: (-5.5, 0.5),
        yaw: 0.55,
        pitch: 0.48,
        distance: 9.0,
        weather: None,
    },
    Shot {
        name: "9_meeting",
        zone: OFFICE,
        hour: 14.0,
        focus: (0.0, -6.2),
        yaw: 2.6,
        pitch: 0.55,
        distance: 7.0,
        weather: None,
    },
    Shot {
        name: "8_emotes",
        zone: OUTDOOR,
        hour: 15.0,
        focus: (-1.0, -0.5),
        yaw: 0.25,
        pitch: 0.25,
        distance: 7.5,
        weather: None,
    },
    Shot {
        name: "10_rain",
        zone: OUTDOOR,
        hour: 16.0,
        focus: (0.0, -10.0),
        yaw: 0.35,
        pitch: 0.28,
        distance: 22.0,
        weather: Some(Weather::Rain),
    },
    Shot {
        name: "11_snow",
        zone: OUTDOOR,
        hour: 11.0,
        focus: (0.0, -4.0),
        yaw: -0.5,
        pitch: 0.35,
        distance: 18.0,
        weather: Some(Weather::Snow),
    },
    Shot {
        name: "12_home",
        zone: SAMPLE_HOME,
        hour: 20.0,
        focus: (0.0, 0.0),
        yaw: 0.5,
        pitch: 0.85,
        distance: 15.0,
        weather: None,
    },
    Shot {
        name: "13_fishing",
        zone: OUTDOOR,
        hour: 9.5,
        focus: (31.0, 17.0),
        yaw: -2.3,
        pitch: 0.5,
        distance: 13.0,
        weather: None,
    },
    Shot {
        name: "14_soccer",
        zone: OUTDOOR,
        hour: 16.5,
        focus: (-36.0, 20.0),
        yaw: 0.2,
        pitch: 0.55,
        distance: 20.0,
        weather: None,
    },
    Shot {
        name: "15_festival",
        zone: OUTDOOR,
        hour: 20.0,
        focus: (0.0, 0.0),
        yaw: 0.5,
        pitch: 0.45,
        distance: 19.0,
        weather: None,
    },
    Shot {
        name: "17_street_lamp",
        zone: OUTDOOR,
        hour: 19.2,
        focus: (-3.6, -14.0),
        yaw: 0.9,
        pitch: 0.12,
        distance: 6.5,
        weather: None,
    },
    Shot {
        name: "21_house",
        zone: OUTDOOR,
        hour: 10.5,
        focus: (18.0, -5.0),
        yaw: 0.45,
        pitch: 0.2,
        distance: 11.0,
        weather: None,
    },
    Shot {
        name: "22_shop",
        zone: OUTDOOR,
        hour: 16.0,
        focus: (-19.0, 5.0),
        yaw: PI - 0.4,
        pitch: 0.2,
        distance: 12.0,
        weather: None,
    },
    Shot {
        name: "23_sun_rays",
        zone: OUTDOOR,
        hour: 17.3,
        focus: (-14.0, -6.0),
        yaw: PI / 2.0 + 0.15,
        pitch: 0.06,
        distance: 9.0,
        weather: None,
    },
    Shot {
        name: "24_character_closeup",
        zone: OUTDOOR,
        hour: 15.0,
        focus: (-1.0, -0.5),
        yaw: 0.25,
        pitch: 0.12,
        distance: 3.2,
        weather: None,
    },
    Shot {
        name: "18_home_day",
        zone: SAMPLE_HOME,
        hour: 14.0,
        focus: (0.0, 0.0),
        yaw: 0.4,
        pitch: 0.6,
        distance: 9.0,
        weather: None,
    },
    Shot {
        name: "19_seed_stall",
        zone: OUTDOOR,
        hour: 10.0,
        focus: (-8.0, 7.5),
        yaw: 0.5,
        pitch: 0.14,
        distance: 6.5,
        weather: None,
    },
    Shot {
        name: "16_race",
        zone: OUTDOOR,
        hour: 16.0,
        focus: (5.0, 5.0),
        yaw: -0.6,
        pitch: 0.35,
        distance: 12.0,
        weather: None,
    },
    Shot {
        name: "25_downtown",
        zone: OUTDOOR,
        hour: 14.0,
        focus: (4.0, -80.0),
        yaw: 0.25,
        pitch: 0.12,
        distance: 14.0,
        weather: None,
    },
    Shot {
        name: "26_city_aerial",
        zone: OUTDOOR,
        hour: 15.5,
        focus: (0.0, -40.0),
        yaw: 0.5,
        pitch: 0.55,
        distance: 420.0,
        weather: None,
    },
    Shot {
        name: "27_residential",
        zone: OUTDOOR,
        hour: 10.0,
        focus: (170.0, 80.0),
        yaw: -0.5,
        pitch: 0.22,
        distance: 22.0,
        weather: None,
    },
    Shot {
        name: "28_lake_park",
        zone: OUTDOOR,
        hour: 16.0,
        focus: (-290.0, 10.0),
        yaw: 1.57,
        pitch: 0.2,
        distance: 30.0,
        weather: None,
    },
    Shot {
        name: "29_beach",
        zone: OUTDOOR,
        hour: 17.0,
        focus: (0.0, 398.0),
        yaw: PI,
        pitch: 0.18,
        distance: 22.0,
        weather: None,
    },
    Shot {
        name: "31_big_map",
        zone: OUTDOOR,
        hour: 13.0,
        focus: (0.0, 0.0),
        yaw: 0.3,
        pitch: 0.4,
        distance: 14.0,
        weather: None,
    },
    Shot {
        name: "30_downtown_night",
        zone: OUTDOOR,
        hour: 21.0,
        focus: (4.0, -80.0),
        yaw: 0.25,
        pitch: 0.18,
        distance: 18.0,
        weather: None,
    },
];

/// 인물별 자세. 앉는 사람은 지도의 자리 번호에 앉힌다 (자리 위치·방향을 따른다).
const POSES: [(Pose, Option<u16>); 19] = [
    (Pose::Wave, None),
    (Pose::Clap, None),
    (Pose::Stand, None),
    (Pose::Stand, None),
    (Pose::Stand, None),
    (Pose::Stand, None),
    (Pose::Dance, None),
    (Pose::Sit, Some(0)),
    (Pose::Sit, Some(4)),
    (Pose::Sit, Some(6)),
    (Pose::Sit, Some(11)),
    (Pose::Sit, Some(14)),
    (Pose::Sit, Some(12)),
    (Pose::Sit, Some(13)),
    (Pose::Fish, None),
    (Pose::Fish, None),
    (Pose::Stand, None),
    (Pose::Stand, None),
    (Pose::Clap, None),
];

/// 이름표에 쓸 이름 (PEOPLE 순서)
const NAMES: [&str; 19] = [
    "민트",
    "하늘",
    "도토리",
    "콩떡",
    "바람",
    "새벽",
    "구름",
    "소나무",
    "라임",
    "모카",
    "별빛",
    "나비",
    "보리",
    "솔",
    "윤슬",
    "단비",
    "하람",
    "노을",
    "보라",
];

/// 말풍선: (PEOPLE 번호, 말)
const SAYINGS: [(usize, &str); 4] = [
    (0, "안녕하세요! 오늘 날씨 좋네요"),
    (1, "출근하는 길이에요~"),
    (11, "회의 10분 뒤에 시작해요"),
    (12, "자료 공유 드릴게요"),
];

/// 장면 속 인물: (구역, x, z, 바라보는 방향, 생김새 번호, 걷는 중인지)
const PEOPLE: [(ZoneId, f32, f32, f32, u8, bool); 19] = [
    (OUTDOOR, 0.0, 0.0, 0.2, 0, false),
    (OUTDOOR, -2.2, -1.0, 0.6, 1, false),
    (OUTDOOR, 1.4, -6.0, 3.1, 2, true),
    (OUTDOOR, -1.0, -14.0, 3.1, 3, true),
    (OUTDOOR, 0.8, -21.0, 3.1, 4, true),
    (OUTDOOR, -10.0, 0.8, -1.6, 5, true),
    (OUTDOOR, 9.0, -1.0, 1.6, 6, false),
    // 사무실: 책상 앞, 통로, 회의 탁자
    (OFFICE, -8.0, -2.3, PI, 1, false),
    (OFFICE, -4.5, 0.7, PI, 2, false),
    (OFFICE, 4.5, -2.3, PI, 3, false),
    (OFFICE, 8.0, 3.7, PI, 5, false),
    (OFFICE, 0.0, 2.0, PI, 0, true),
    (OFFICE, -1.3, -4.4, PI, 6, false),
    (OFFICE, 1.3, -4.4, PI, 7, false),
    // 연못가 낚시, 운동장 공차기
    (OUTDOOR, 29.0, 22.0, PI / 2.0, 2, false),
    (OUTDOOR, 36.0, 15.0, 0.0, 4, false),
    (OUTDOOR, -35.4, 20.2, PI / 2.0, 5, true),
    (OUTDOOR, -31.0, 22.5, -PI / 2.0 - 0.3, 3, true),
    (OUTDOOR, -40.0, 18.0, PI / 2.0, 7, false),
];

pub fn run(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let mut renderer = Renderer::headless(WIDTH, HEIGHT)?;
    renderer.set_font(FONT)?;
    crate::textures::load(&mut renderer);
    let meshes = Meshes::upload(&mut renderer);
    let map = WorldMap::shared();
    renderer.set_map_image(&crate::minimap::image(&map));

    let mut world = World::new();
    world.insert_resource(meshes);
    world.insert_resource(crate::models::Models::upload(&mut renderer));
    let mut ball = crate::play::BallView::default();
    ball.score = (2, 1);
    world.insert_resource(ball);
    let mut race = crate::race::RaceView::default();
    race.board = vec![
        ("하늘".into(), 58_420),
        ("민트".into(), 61_050),
        ("도토리".into(), 74_900),
    ];
    world.insert_resource(race);
    world.insert_resource(terrive_shared::new_world_clock());
    world.insert_resource::<terrive_shared::map::SharedMap>(map.clone());
    scenery::spawn(&mut world, &map, &meshes);

    let mut people = Vec::new();
    for (i, &(zone, x, z, yaw, look, walking)) in PEOPLE.iter().enumerate() {
        let (pose, seat) = POSES[i];
        let transform = match seat.and_then(|s| map.seat(s)) {
            Some(seat) => Transform::at(seat.position).with_yaw(seat.yaw),
            None => Transform::at(Vec3::new(x, 0.0, z)).with_yaw(yaw),
        };
        let e = world.spawn_with((
            transform,
            Motion {
                on_ground: true,
                ground_speed: if walking { 5.0 } else { 0.0 },
                ..Default::default()
            },
            WalkAnim {
                phase: if walking { 1.1 + i as f32 } else { 0.0 },
                clock: 0.4 + i as f32 * 0.37,
                blend: None,
            },
            CharacterLook::from_index(look),
            InZone(zone),
            DisplayName(NAMES[i].into()),
        ));
        world.insert(e, pose);
        people.push(e);
    }
    // 첫 번째 낚시꾼의 찌에 물고기가 물었다
    world.insert(people[14], crate::components::FishBite);
    // 공은 차는 사람 바로 앞에
    let balls: Vec<_> = world
        .query::<crate::components::BallMarker>()
        .map(|(e, _)| e)
        .collect();
    for b in balls {
        world.insert(
            b,
            Transform::at(Vec3::new(-34.7, terrive_shared::play::BALL_RADIUS, 20.3)),
        );
    }
    let mut chat = ChatState::default();
    chat.add_line("하늘", "오늘 점심 뭐 먹을까요?", false);
    chat.add_line("민트", "카페 새로 생겼대요! 가 봐요", true);
    chat.add_line("도토리", "좋아요 12시에 광장에서 만나요", false);
    let actions = ActionState {
        prompt: Some("F 앉기"),
        ..Default::default()
    };
    // 사무실 장면에서는 카페 창이 열린 모습
    let cafe = map.shops.iter().position(|s| s.zone == OFFICE).unwrap_or(0) as u16;
    let shop_open = ActionState {
        prompt: Some("숫자 키로 사기 · F 닫기"),
        window: Window::Shop(cafe),
        notice: Some(("커피를 샀어요 (-150코인)".into(), 2.0)),
        ..Default::default()
    };
    let work = hud::WorkView {
        today: terrive_shared::work::WorkDay {
            day: 0,
            clock_in: Some(8 * 60 + 52),
            clock_out: None,
            worked_seconds: 70 * 60,
            earned: 70,
        },
        working: true,
        known: true,
    };
    let wallet = WalletView {
        coins: 850,
        items: vec![(terrive_shared::items::COFFEE, 2)],
        known: true,
    };
    world.insert(people[0], LocalPlayer);
    for (i, text) in SAYINGS {
        world.insert(
            people[i],
            ChatBubble {
                text: text.into(),
                remaining: BUBBLE_SECS,
            },
        );
    }

    let decor: Vec<DecorPiece> = SAMPLE_DECOR
        .iter()
        .enumerate()
        .map(|(i, &(item, x, z, yaw))| DecorPiece {
            id: i as u32 + 1,
            item,
            x,
            z,
            yaw,
        })
        .collect();
    scenery::spawn_decor(&mut world, SAMPLE_HOME, &decor, &meshes);

    // 집 화분: 다 자란 상추, 토마토, 물 준 해바라기
    let plot = |seed, stage, wet| terrive_shared::protocol::PlotView { seed, stage, wet };
    let garden_view = crate::garden::GardenView {
        zone: Some(SAMPLE_HOME),
        plots: vec![
            plot(
                items::LETTUCE_SEED,
                terrive_shared::garden::Stage::Ripe,
                false,
            ),
            plot(
                items::TOMATO_SEED,
                terrive_shared::garden::Stage::Ripe,
                true,
            ),
            plot(
                items::SUNFLOWER_SEED,
                terrive_shared::garden::Stage::Ripe,
                true,
            ),
        ],
    };

    let mut draws: Vec<Draw> = Vec::new();
    let mut overlay = Overlay::default();
    for shot in &SHOTS {
        // 화면 정보의 "나": 바깥에서는 민트, 사무실에서는 회의 자리의 보리
        let me = if shot.name == "13_fishing" {
            people[14]
        } else if shot.name == "14_soccer" {
            people[16]
        } else if shot.zone == OUTDOOR || is_home(shot.zone) {
            people[0]
        } else {
            people[12]
        };
        for &p in &people {
            world.remove::<LocalPlayer>(p);
        }
        world.insert(me, LocalPlayer);
        // 집 장면: 민트가 잠깐 자기 집 탁자 옆에 서 있다
        let saved = (
            *world.get::<Transform>(me).expect("인물"),
            *world.get::<InZone>(me).expect("인물"),
        );
        if is_home(shot.zone) {
            world.insert(me, Transform::at(Vec3::new(1.6, 0.0, 2.4)).with_yaw(-2.4));
            world.insert(me, InZone(shot.zone));
        }
        let racing = shot.name == "16_race";
        world.resource_mut::<crate::race::RaceView>().receive(
            if racing {
                4
            } else {
                terrive_shared::protocol::NOT_RACING
            },
            52_310,
        );
        let festival = shot.name == "15_festival";
        if festival {
            for &p in &people[..7] {
                world.insert(p, Pose::Dance);
            }
        }
        let night = environment::night_factor(shot.hour);
        let mut camera = OrbitCamera::new();
        camera.yaw = shot.yaw;
        camera.pitch = shot.pitch;
        camera.distance = shot.distance;
        camera.follow(Vec3::new(shot.focus.0, 0.0, shot.focus.1), 100.0);
        systems::collect_draws(
            &world,
            shot.zone,
            night,
            camera.camera().position,
            &mut draws,
        );
        // 미니맵이 카메라 방향으로 돌아가게, 큰 지도 장면은 큰 지도를 연다
        let mut map_camera = OrbitCamera::new();
        map_camera.yaw = shot.yaw;
        world.insert_resource(map_camera);
        world.insert_resource(crate::minimap::MapState {
            big: shot.name == "31_big_map",
        });
        if festival {
            scenery::festival_draws(&meshes, 1.3, &mut draws);
        }
        world.insert(me, saved.0);
        world.insert(me, saved.1);
        let mut clock = WorldClock::new(shot.hour, 0.0);
        clock.set(0, shot.hour * 3600.0);

        let kind = shot.weather.unwrap_or(Weather::Clear);
        let now = WeatherNow {
            kind,
            clouds: if kind == Weather::Clear { 0.0 } else { 1.0 },
            rain: if kind == Weather::Rain { 1.0 } else { 0.0 },
            snow: if kind == Weather::Snow { 1.0 } else { 0.0 },
        };
        let lighting = if is_indoor(&map, shot.zone) {
            crate::garden::draws(&garden_view, shot.zone, 2.0, &meshes, &mut draws);
            environment::indoor_lighting()
        } else {
            let mut l = environment::lighting(&clock);
            weather::apply(&mut l, &now);
            weather::particles(&now, camera.camera().target, 3.7, &meshes, &mut draws);
            crate::race::draws(world.resource(), 1.0, &meshes, &mut draws);
            l
        };
        let status = hud::Status {
            place: if is_home(shot.zone) {
                "민트님의 집"
            } else {
                if shot.zone == OUTDOOR {
                    terrive_shared::city::district_at(shot.focus.0, shot.focus.1).name()
                } else {
                    map.zone(shot.zone).map_or("", |z| z.name)
                }
            },
            weather: kind.name(),
            play: crate::play::status_lines(&world, shot.zone, shot.hour),
            day: 0,
            hour: shot.hour,
            work: hud::work_line(&work, shot.hour),
            network: "온라인 14명 · 핑 32ms",
        };
        hud::build(
            &world,
            shot.zone,
            (WIDTH as f32, HEIGHT as f32),
            &status,
            &crate::controls::Bindings::default().hint(),
            &chat,
            if shot.name == "6_office" {
                &shop_open
            } else {
                &actions
            },
            &wallet,
            &mut overlay,
        );
        // 조작 키 메뉴 (22_shop 장면 위에)
        if shot.name == "22_shop" {
            let mut menu = crate::controls::Menu::default();
            let mut b = crate::controls::Bindings::default();
            menu.open();
            menu.key(terrive_platform::Key::Down, &mut b);
            menu.key(terrive_platform::Key::Enter, &mut b);
            menu.key(terrive_platform::Key::Down, &mut b);
            menu.draw(&b, (WIDTH as f32, HEIGHT as f32), &mut overlay);
        }
        let scene = Scene {
            camera: camera.camera(),
            time: 12.0,
            lighting,
            draws: &draws,
            overlay: &overlay,
        };
        let image = renderer.capture(&scene)?;
        let path = dir.join(format!("{}.png", shot.name));
        image.save_png(&path)?;
        println!("[screenshot] {} (그리기 {}개)", path.display(), draws.len());
    }
    motion_sheet(dir, &mut renderer, &world)?;
    Ok(())
}

/// 모션 표: 동작마다 캐릭터를 한 줄로 세워 앞에서 찍는다 (애니메이션 확인용)
fn motion_sheet(
    dir: &Path,
    renderer: &mut Renderer,
    source: &World,
) -> Result<(), Box<dyn std::error::Error>> {
    let meshes = *source.resource::<Meshes>();
    let mut world = World::new();
    world.insert_resource(meshes);
    world.insert_resource(source.resource::<crate::models::Models>().clone());
    world.spawn_with((
        Transform::default(),
        crate::components::Model {
            parts: vec![crate::components::Part {
                mesh: meshes.plane,
                local: terrive_math::Mat4::IDENTITY,
                color: [0.42, 0.70, 0.30],
                outline: false,
                night: crate::components::NightLight::None,
                surface: terrive_render::Surface::Solid,
                material: terrive_render::Material::Plain,
            }],
        },
        InZone(OUTDOOR),
    ));
    // (이름, 자세, 속력, 걸음, 땅 위, 위아래 속력, 시각)
    let rows: [(&str, Pose, f32, f32, bool, f32, f32); 10] = [
        ("서기", Pose::Stand, 0.0, 0.0, true, 0.0, 0.3),
        ("걷기", Pose::Stand, 5.0, 0.6, true, 0.0, 0.3),
        ("걷기", Pose::Stand, 5.0, 2.2, true, 0.0, 0.3),
        ("뛰기", Pose::Stand, 9.0, 1.2, true, 0.0, 0.3),
        ("점프", Pose::Stand, 0.0, 0.0, false, 5.0, 0.3),
        ("손 흔들기", Pose::Wave, 0.0, 0.0, true, 0.0, 0.2),
        ("박수", Pose::Clap, 0.0, 0.0, true, 0.0, 0.35),
        ("춤", Pose::Dance, 0.0, 0.0, true, 0.0, 0.4),
        ("앉기", Pose::Sit, 0.0, 0.0, true, 0.0, 0.3),
        ("낚시", Pose::Fish, 0.0, 0.0, true, 0.0, 0.3),
    ];
    let mut overlay = Overlay::default();
    let spacing = 1.25;
    let half = (rows.len() as f32 - 1.0) * spacing / 2.0;
    for (i, (name, pose, speed, phase, ground, vertical, time)) in rows.into_iter().enumerate() {
        let x = i as f32 * spacing - half;
        let y = if ground { 0.0 } else { 0.5 };
        world.spawn_with((
            Transform::at(Vec3::new(x, y, 0.0)).with_yaw(0.75),
            Motion {
                on_ground: ground,
                ground_speed: speed,
                vertical_speed: vertical,
                ..Default::default()
            },
            WalkAnim {
                phase,
                clock: time,
                blend: None,
            },
            CharacterLook::from_index(i as u8),
            InZone(OUTDOOR),
            pose,
        ));
        let mut label = terrive_render::Text::new(
            name,
            terrive_render::Anchor::World {
                position: Vec3::new(x, 2.3, 0.0),
                lift: 0.0,
            },
            18.0,
            [1.0, 1.0, 1.0, 1.0],
        );
        label.pivot = (0.5, 1.0);
        label.outline = Some([0.1, 0.1, 0.15, 1.0]);
        overlay.texts.push(label);
    }
    let mut draws = Vec::new();
    let mut camera = OrbitCamera::new();
    camera.yaw = 0.0;
    camera.pitch = 0.12;
    camera.distance = 10.5;
    camera.follow(Vec3::new(0.0, 0.2, 0.0), 100.0);
    systems::collect_draws(&world, OUTDOOR, 0.0, camera.camera().position, &mut draws);
    let mut clock = WorldClock::new(14.0, 0.0);
    clock.set(0, 14.0 * 3600.0);
    let scene = Scene {
        camera: camera.camera(),
        time: 12.0,
        lighting: environment::lighting(&clock),
        draws: &draws,
        overlay: &overlay,
    };
    let image = renderer.capture(&scene)?;
    let path = dir.join("20_motions.png");
    image.save_png(&path)?;
    println!("[screenshot] {}", path.display());
    Ok(())
}
