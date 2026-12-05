//! 내 캐릭터의 동작과 상호작용.
//! - 감정 표현(1 손 흔들기, 2 박수, 3 춤), 앉기(F): 입력(MoveInput)에 실려 예측·서버 판정을 거친다.
//! - 가게(F로 열기)와 가방(I): 창이 열려 있으면 숫자 키나 마우스로 사거나 쓴다. 서버에 요청으로 보낸다.
//!   창(windows.rs)에서 고른 일도 여기서 서버 요청으로 바꾼다.
//! - 바닥에 놓인 물건(F): 가까이 가서 줍는다.
//!
//! - 집(F): 주택 문 앞에서 내 집·이웃집 목록을 열고, 집 안 문 앞에서 나간다.
//!   내 집에서는 가까운 가구를 F로 가방에 집어넣는다 (가구는 가방에서 쓰면 놓인다).
//!
//! - 낚시(F): 낚싯대를 갖고 연못가에서 F로 드리우고, 찌가 쏙 들어가면 F로 당긴다.
//!
//! 움직이거나 뛰면 동작이 끝나고 창이 닫힌다.

use terrive_core::ecs::World;
use terrive_platform::Key;
use terrive_shared::components::{Action, InZone, MoveInput, Pose, Transform};
use terrive_shared::home::PICKUP_REACH;
use terrive_shared::items::FISHING_ROD;
use terrive_shared::map::{SEAT_REACH, SharedMap, horizontal_distance};
use terrive_shared::play::near_pond;
use terrive_shared::protocol::ClientMsg;
use terrive_shared::protocol::FishState;

use crate::components::{LocalPlayer, Remote};
use crate::home::{HomeView, is_my_home};
use crate::input::Input;
use crate::net::{NetClient, WalletView};
use crate::windows::{Command, Kind as WinKind, Windows};

const DIGITS: [Key; 9] = [
    Key::Digit1,
    Key::Digit2,
    Key::Digit3,
    Key::Digit4,
    Key::Digit5,
    Key::Digit6,
    Key::Digit7,
    Key::Digit8,
    Key::Digit9,
];

/// 열려 있는 창
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Window {
    #[default]
    None,
    /// 지도의 가게 번호
    Shop(u16),
    /// 주택 문 앞: 1 내 집, 2~ 집에 있는 이웃
    Homes,
}

/// 가까이에서 F로 할 수 있는 일 (우선순위 순서로 고른다)
#[derive(Debug, Clone, Copy, PartialEq)]
enum Nearby {
    Shop(u16),
    /// 바닥 물건 (id)
    Ground(u32),
    HouseDoor,
    HomeExit,
    Decor(u32),
    Plot(usize, terrive_shared::garden::Stage),
    Pond,
    RaceStart,
    Seat(u16),
    None,
}

/// 손 흔들기·박수는 이 시간 뒤에 저절로 끝난다
const SHORT_EMOTE_SECS: f32 = 3.0;
/// 앉으려 했는데 이 시간이 지나도 서버가 앉혀 주지 않으면 포기한다 (다른 사람이 먼저 앉음)
pub const SIT_CONFIRM_SECS: f32 = 0.8;
/// 알림 표시 시간
const NOTICE_SECS: f32 = 2.5;

#[derive(Default)]
pub struct ActionState {
    pub current: Action,
    /// 지금 동작을 시작한 지 지난 시간
    pub elapsed: f32,
    /// 화면 아래 상호작용 안내 (예: "F 앉기")
    pub prompt: Option<&'static str>,
    /// 잠깐 보여 줄 알림과 남은 시간
    pub notice: Option<(String, f32)>,
    pub window: Window,
}

impl ActionState {
    pub fn set(&mut self, action: Action) {
        if self.current != action {
            self.current = action;
            self.elapsed = 0.0;
        }
    }

    pub fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), NOTICE_SECS));
    }
}

/// 키 입력으로 동작을 바꾼다. player_input 뒤에 돈다.
pub fn player_actions(world: &mut World, dt: f32) {
    let Some((player, position, zone)) = world
        .query2::<LocalPlayer, Transform>()
        .map(|(e, _, t)| {
            (
                e,
                t.position,
                world.get::<InZone>(e).copied().unwrap_or_default().0,
            )
        })
        .next()
    else {
        return;
    };
    let map = world.resource::<SharedMap>().clone();
    // 다른 사람이 앉아 있는 자리는 고르지 않는다
    let occupied: Vec<_> = world
        .query2::<Remote, Transform>()
        .filter(|(e, _, _)| {
            world.get::<Pose>(*e).copied() == Some(Pose::Sit)
                && world.get::<InZone>(*e).copied().unwrap_or_default().0 == zone
        })
        .map(|(_, _, t)| t.position)
        .collect();
    let free_seat = map
        .seats
        .iter()
        .enumerate()
        .filter(|(_, s)| s.zone == zone)
        .filter(|(_, s)| {
            !occupied
                .iter()
                .any(|p| horizontal_distance(*p, s.position) < 0.3)
        })
        .map(|(i, s)| (i as u16, horizontal_distance(s.position, position)))
        .filter(|(_, d)| *d <= SEAT_REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i);

    let shop_here = map.nearest_shop(zone, position);
    let my_home = is_my_home(world, zone);
    let decor_here = if my_home {
        let view = world.resource::<HomeView>();
        view.pieces
            .iter()
            .filter(|_| view.zone == Some(zone))
            .map(|p| (p.id, horizontal_distance(p.position(), position)))
            .filter(|(_, d)| *d <= PICKUP_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    } else {
        None
    };
    // 내 집 화분 앞
    let plot_here = if my_home {
        terrive_shared::garden::nearest_plot(position).map(|slot| {
            let view = world.resource::<crate::garden::GardenView>();
            let stage = view
                .plots
                .get(slot)
                .filter(|_| view.zone == Some(zone))
                .map_or(terrive_shared::garden::Stage::Empty, |p| p.stage);
            (slot, stage)
        })
    } else {
        None
    };
    let ground_here = world
        .try_resource::<crate::ground::GroundView>()
        .and_then(|g| g.nearest(zone, position));
    let nearby = if let Some(s) = shop_here {
        Nearby::Shop(s)
    } else if let Some((id, _, _)) = ground_here {
        Nearby::Ground(id)
    } else if map.nearest_house_entrance(zone, position).is_some() {
        Nearby::HouseDoor
    } else if map.near_home_exit(zone, position) {
        Nearby::HomeExit
    } else if let Some((slot, stage)) = plot_here {
        Nearby::Plot(slot, stage)
    } else if let Some(id) = decor_here {
        Nearby::Decor(id)
    } else if near_pond(zone, position) {
        Nearby::Pond
    } else if terrive_shared::race::near_start(zone, position) {
        Nearby::RaceStart
    } else if let Some(seat) = free_seat {
        Nearby::Seat(seat)
    } else {
        Nearby::None
    };
    let (moving, digit, keys, toggles) = {
        let input = world.resource::<Input>();
        use crate::controls::Control;
        let moving = [
            Control::Forward,
            Control::Back,
            Control::Left,
            Control::Right,
            Control::Jump,
        ]
        .iter()
        .any(|c| input.control_held(*c));
        let digit = DIGITS.iter().position(|k| input.pressed(*k));
        let keys = [Control::Interact, Control::SitDown, Control::LieDown]
            .map(|c| input.control_pressed(c));
        let toggles = [
            (Control::Bag, WinKind::Bag),
            (Control::Profile, WinKind::Profile),
            (Control::People, WinKind::People),
            (Control::Journal, WinKind::Journal),
        ]
        .map(|(c, k)| (input.control_pressed(c), k));
        (moving, digit, keys, toggles)
    };
    let [interact, sit_down, lie_down] = keys;

    // 창에서 고른 것 → 서버 요청
    let mut requests: Vec<Box<dyn FnOnce(u32) -> ClientMsg>> = Vec::new();
    let mut commands = Vec::new();
    if let Some(wins) = world.try_resource_mut::<Windows>() {
        for (pressed, k) in toggles {
            if pressed {
                wins.toggle(k);
            }
        }
        commands = std::mem::take(&mut wins.commands);
    }
    let bag_open = world
        .try_resource::<Windows>()
        .is_some_and(|w| w.is_open(WinKind::Bag));

    let state = world.resource_mut::<ActionState>();
    state.elapsed += dt;
    if let Some((_, left)) = &mut state.notice {
        *left -= dt;
        if *left <= 0.0 {
            state.notice = None;
        }
    }
    if moving {
        state.set(Action::None);
    } else {
        // 그 자리에 앉기·엎드리기: 같은 키를 다시 누르면 일어선다
        for (pressed, action) in [(sit_down, Action::SitGround), (lie_down, Action::Lie)] {
            if pressed {
                let next = if state.current == action {
                    Action::None
                } else {
                    action
                };
                state.set(next);
            }
        }
    }
    let has_rod = world
        .resource::<WalletView>()
        .items
        .iter()
        .any(|(i, _)| *i == FISHING_ROD);
    let fish_state = world.resource::<crate::play::FishView>().state;
    let racing = world.resource::<crate::race::RaceView>().next.is_some();
    let state = world.resource_mut::<ActionState>();
    let mut list_homes = false;
    if interact {
        if matches!(state.window, Window::Shop(_) | Window::Homes) {
            state.window = Window::None;
        } else if matches!(state.current, Action::Sit(_)) {
            state.set(Action::None);
        } else if state.current == Action::Fish {
            // 드리운 낚싯대를 당긴다 (서버가 물었는지 판정)
            requests.push(Box::new(|request| ClientMsg::Reel { request }));
        } else {
            match nearby {
                Nearby::Shop(shop) => state.window = Window::Shop(shop),
                Nearby::HouseDoor => {
                    state.window = Window::Homes;
                    list_homes = true;
                }
                Nearby::HomeExit => {
                    requests.push(Box::new(|request| ClientMsg::LeaveHome { request }));
                }
                Nearby::Plot(_, terrive_shared::garden::Stage::Empty) => {
                    state.notify("빈 화분이에요. 가방(I)에서 씨앗을 쓰면 심어요");
                }
                Nearby::Plot(slot, _) => {
                    let slot = slot as u8;
                    requests.push(Box::new(move |request| ClientMsg::Tend { request, slot }));
                }
                Nearby::Decor(piece) => {
                    requests.push(Box::new(move |request| ClientMsg::PickUp {
                        request,
                        piece,
                    }));
                }
                Nearby::Seat(seat) => state.set(Action::Sit(seat)),
                Nearby::Pond if has_rod => {
                    state.window = Window::None;
                    state.set(Action::Fish);
                }
                Nearby::Pond => state.notify("낚싯대가 있어야 해요 (연못가 낚시터 매점)"),
                Nearby::RaceStart => {
                    requests.push(Box::new(|request| ClientMsg::Race { request }));
                }
                Nearby::Ground(id) => {
                    requests.push(Box::new(move |request| ClientMsg::Take { request, id }));
                }
                Nearby::None => state.notify("가까이에 쓸 수 있는 것이 없어요"),
            }
        }
    }
    // 가게·집 앞에서 멀어지면 닫는다
    match state.window {
        Window::Shop(i) if shop_here != Some(i) => state.window = Window::None,
        Window::Homes if nearby != Nearby::HouseDoor => state.window = Window::None,
        _ => {}
    }
    let window = state.window;
    if list_homes {
        world.resource_mut::<HomeView>().neighbors.clear();
        if let Some(net) = world
            .try_resource_mut::<NetClient>()
            .filter(|n| n.connected())
        {
            net.send(&ClientMsg::ListHomes);
        }
    }

    // 숫자 키: 가게·집 창이 열려 있으면 그 줄, 가방이 열려 있으면 그 칸, 아니면 감정 표현
    let mut chosen: Vec<(Window, usize)> = Vec::new();
    match (window, digit) {
        (Window::Shop(_) | Window::Homes, Some(n)) => chosen.push((window, n)),
        (Window::None, Some(n)) if bag_open => {
            if let Some(item) = world.resource::<Windows>().slot_item(n) {
                requests.push(Box::new(move |request| ClientMsg::UseItem {
                    request,
                    item,
                }));
            }
        }
        (Window::None, Some(n)) => {
            let emote = [Action::Wave, Action::Clap, Action::Dance].get(n).copied();
            if let Some(a) = emote {
                let state = world.resource_mut::<ActionState>();
                let next = if state.current == a { Action::None } else { a };
                state.set(next);
            }
        }
        _ => {}
    }
    // 창에서 마우스로 고른 일
    for command in commands {
        match command {
            Command::Use(item) => requests.push(Box::new(move |request| ClientMsg::UseItem {
                request,
                item,
            })),
            Command::Drop { item, one } => {
                let have = world
                    .resource::<WalletView>()
                    .items
                    .iter()
                    .find(|(i, _)| *i == item)
                    .map_or(0, |(_, n)| *n);
                let count = if one { have.min(1) } else { have };
                if count > 0 {
                    requests.push(Box::new(move |request| ClientMsg::Drop {
                        request,
                        item,
                        count,
                    }));
                }
            }
            Command::Choose(WinKind::Shop | WinKind::Homes, n) => chosen.push((window, n)),
            Command::Choose(..) => {}
            Command::Close(WinKind::Shop | WinKind::Homes) => {
                world.resource_mut::<ActionState>().window = Window::None;
            }
            Command::Close(_) => {}
        }
    }
    for (window, n) in chosen {
        match window {
            Window::Shop(shop) => {
                if let Some((item, _, _)) = map.shop(shop).and_then(|s| s.row(n)) {
                    requests.push(Box::new(move |request| ClientMsg::Buy {
                        request,
                        shop,
                        item,
                    }));
                }
            }
            Window::Homes => {
                let host = if n == 0 {
                    Some(None)
                } else {
                    world
                        .resource::<HomeView>()
                        .neighbors
                        .get(n - 1)
                        .map(|(id, _)| Some(*id))
                };
                if let Some(host) = host {
                    world.resource_mut::<ActionState>().window = Window::None;
                    requests.push(Box::new(move |request| ClientMsg::EnterHome {
                        request,
                        host,
                    }));
                }
            }
            Window::None => {}
        }
    }

    if !requests.is_empty() {
        match world
            .try_resource_mut::<NetClient>()
            .filter(|n| n.connected())
        {
            Some(net) => {
                for make in requests {
                    net.request(make);
                }
            }
            None => world
                .resource_mut::<ActionState>()
                .notify("서버에 접속해 있을 때만 할 수 있어요"),
        }
    }
    let ctx = world.resource::<ActionState>().window;
    if let Some(wins) = world.try_resource_mut::<Windows>() {
        wins.sync_context(ctx);
    }
    if let Some(items) = world.try_resource::<WalletView>().map(|w| w.items.clone())
        && let Some(wins) = world.try_resource_mut::<Windows>()
    {
        wins.sync_slots(&items);
    }

    let state = world.resource_mut::<ActionState>();
    if matches!(state.current, Action::Wave | Action::Clap) && state.elapsed > SHORT_EMOTE_SECS {
        state.set(Action::None);
    }
    // 연못에서 멀어지면 (밀리거나 해서) 낚시를 그만둔다
    if state.current == Action::Fish && nearby != Nearby::Pond {
        state.set(Action::None);
    }
    state.prompt = match (state.window, state.current, nearby) {
        (Window::Shop(_), ..) => Some("누르거나 숫자 키로 사고팔기 · F 닫기"),
        (_, Action::Fish, _) => Some(match fish_state {
            FishState::Bite => "F 당기기!",
            _ => "찌를 보며 기다리는 중 · 움직이면 그만",
        }),
        (Window::Homes, ..) => Some("숫자 키로 고르기 · F 닫기"),
        (_, Action::Sit(_), _) => Some("F 일어서기"),
        (_, Action::SitGround | Action::Lie, _) => {
            Some("같은 키를 다시 누르거나 움직이면 일어서기")
        }
        (_, _, Nearby::Shop(_)) => Some("F 가게"),
        (_, _, Nearby::Ground(_)) => Some("F 줍기"),
        (_, _, Nearby::HouseDoor) => Some("F 집"),
        (_, _, Nearby::HomeExit) => Some("F 나가기"),
        (_, _, Nearby::Decor(_)) => Some("F 가방에 넣기"),
        (_, _, Nearby::Plot(_, stage)) => Some(match stage {
            terrive_shared::garden::Stage::Empty => "빈 화분 · 가방(I)에서 씨앗 쓰기",
            terrive_shared::garden::Stage::Ripe => "F 거두기",
            _ => "F 물 주기",
        }),
        (_, _, Nearby::Seat(_)) => Some("F 앉기"),
        (_, _, Nearby::Pond) => Some("F 낚시"),
        (_, _, Nearby::RaceStart) => Some(if racing {
            "F 경주 그만두기"
        } else {
            "F 달리기 경주 출발"
        }),
        _ => None,
    };
    let action = state.current;
    if let Some(input) = world.get_mut::<MoveInput>(player) {
        input.action = action;
    }
}
