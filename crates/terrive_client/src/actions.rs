//! 내 캐릭터의 동작과 상호작용.
//! - 감정 표현(G 바퀴, 1 손 흔들기, 2 박수, 3 춤), 앉기(F): 입력(MoveInput)에 실려 예측·서버 판정을 거친다.
//! - 가게(점원에게 F로 말 걸기)와 가방(I): 창이 열려 있으면 숫자 키나 마우스로 사거나 쓴다. 서버에 요청으로 보낸다.
//!   창(windows.rs)에서 고른 일도 여기서 서버 요청으로 바꾼다.
//! - 바닥에 놓인 물건(F): 가까이 가서 줍는다.
//!
//! - 집: 주택 문으로 걸어 들어가면 내 집, 집 안 문으로 걸어 나가면 바깥이다.
//!   주택 문 앞에서 F를 누르면 집에 있는 이웃에게 놀러 갈 수 있다.
//!   내 집에서는 가까운 가구를 F로 가방에 집어넣는다 (가구는 가방에서 쓰면 놓인다).
//!
//! - 낚시(F): 낚싯대를 갖고 연못가에서 F로 드리우고, 찌가 쏙 들어가면 F로 당긴다.
//!
//! 움직이거나 뛰면 동작이 끝나고 창이 닫힌다.

use terrive_core::ecs::World;
use terrive_platform::Key;
use terrive_shared::components::{Action, InZone, MoveInput, Pose, Stance, Transform};
use terrive_shared::guide::Guide;
use terrive_shared::home::PICKUP_REACH;
use terrive_shared::items::FISHING_ROD;
use terrive_shared::map::{SEAT_REACH, SharedMap, ZoneId, horizontal_distance, is_home};
use terrive_shared::play::near_pond;
use terrive_shared::protocol::ClientMsg;
use terrive_shared::protocol::FishState;

use crate::camera::OrbitCamera;
use crate::chat::{ChatState, Target};
use crate::components::{CharacterLook, LocalPlayer, Remote};
use crate::home::{HomeView, is_my_home};
use crate::input::Input;
use crate::net::{MeView, NetClient, SocialView, WalletView};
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
    /// 주민과 이야기하는 중 (서버 엔티티 번호)
    Talk(u64),
}

/// 가까이에서 F로 할 수 있는 일 (우선순위 순서로 고른다)
#[derive(Debug, Clone, Copy, PartialEq)]
enum Nearby {
    Shop(u16),
    /// 바닥 물건 (id)
    Ground(u32),
    HouseDoor,
    Decor(u32),
    Plot(usize, terrive_shared::garden::Stage),
    Pond,
    RaceStart,
    Seat(u16),
    /// 마을 주민 (서버 엔티티 번호)
    Talk(u64),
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
    /// 집 문에 닿아 있다 (들어가기를 한 번만 청한다)
    pub at_door: bool,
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

/// 꾸미기 창: 처음이면 저절로 열고, 열려 있는 동안 고르는 모습을 내 캐릭터에 보이고 카메라를 앞으로 돌린다.
/// 방명록은 남의 집에 들어가면 연다.
fn dress_up(world: &mut World, player: terrive_core::ecs::Entity, zone: ZoneId) {
    let me = world.resource::<MeView>();
    let (known, progress) = (me.known, me.progress);
    let my_home = is_my_home(world, zone);
    let Some(state) = world.try_resource::<DressUp>().copied() else {
        return;
    };
    let mut next = state;
    let Some(wins) = world.try_resource_mut::<Windows>() else {
        return;
    };
    if known && progress.guide == Guide::Look && !state.offered {
        next.offered = true;
        wins.open_look(progress.avatar);
    }
    let open = wins.is_open(WinKind::Look);
    if open && state.camera.is_none() {
        // 막 열렸다: 지금 모습에서 시작
        wins.draft = progress.avatar;
        wins.draft_name = None;
    }
    let (draft, tab) = (wins.draft, wins.look_tab);
    if is_home(zone) != is_home(state.zone) || zone != state.zone {
        if is_home(zone) && !my_home && !wins.is_open(WinKind::Notes) {
            wins.toggle(WinKind::Notes);
        } else if !is_home(zone) && wins.is_open(WinKind::Notes) {
            wins.shut(WinKind::Notes);
        }
        next.zone = zone;
    }
    if open {
        world.insert(player, CharacterLook::from_avatar(draft));
    } else if state.camera.is_some() {
        world.insert(player, CharacterLook::from_avatar(progress.avatar));
    }
    let yaw = world.get::<Transform>(player).map_or(0.0, |t| t.yaw);
    if let Some(cam) = world.try_resource_mut::<OrbitCamera>() {
        match (open, state.camera) {
            (true, None) => {
                next.camera = Some((cam.yaw, cam.pitch, cam.distance, cam.first_person));
                // 얼굴이 보이게 앞에서
                cam.yaw = yaw;
                cam.pitch = 0.04;
                cam.distance = 3.0;
                cam.first_person = false;
                cam.focus = Some(crate::creator::view(&tab, &draft));
                next.tab = tab.tab;
            }
            (false, Some((y, p, d, f))) => {
                (cam.yaw, cam.pitch, cam.distance, cam.first_person) = (y, p, d, f);
                cam.focus = None;
                next.camera = None;
            }
            (true, Some(_)) if tab.tab != state.tab => {
                cam.focus = Some(crate::creator::view(&tab, &draft));
                next.tab = tab.tab;
            }
            // 체형을 바꾸면 보는 높이만 따라간다 (거리는 바퀴로 바꾼 그대로)
            (true, Some(_)) => {
                if let Some(focus) = &mut cam.focus {
                    focus.0 = crate::creator::view(&tab, &draft).0;
                }
            }
            _ => {}
        }
    }
    world.insert_resource(next);
}

/// 꾸미기 창과 카메라 상태
#[derive(Debug, Clone, Copy, Default)]
pub struct DressUp {
    /// 처음 안내에서 이미 한 번 열어 주었다
    offered: bool,
    /// 창을 열기 전의 카메라 (yaw, pitch, 거리, 1인칭)
    camera: Option<(f32, f32, f32, bool)>,
    /// 꾸미기 판의 쪽 (바뀌면 볼 곳도 바뀐다)
    tab: usize,
    zone: ZoneId,
}

impl DressUp {
    /// 만들기 화면에서 이미 골랐다: 꾸미기 창을 저절로 열지 않는다
    pub fn already_chosen(&mut self) {
        self.offered = true;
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
    // 말을 걸 주민: 바로 곁이면 다른 것보다 먼저
    let residents: Vec<(u64, f32)> = world
        .query2::<crate::components::Resident, Transform>()
        .filter(|(e, _, _)| world.get::<InZone>(*e).copied().unwrap_or_default().0 == zone)
        .filter_map(|(e, _, t)| {
            let id = world.get::<crate::components::NetId>(e)?.0;
            Some((id, horizontal_distance(t.position, position)))
        })
        .filter(|(_, d)| *d <= terrive_shared::people::TALK_REACH)
        .collect();
    let talkable: Vec<u64> = residents.iter().map(|(id, _)| *id).collect();
    let talk_here = residents.into_iter().min_by(|a, b| a.1.total_cmp(&b.1));
    let nearby = if let Some((id, _)) = talk_here.filter(|(_, d)| *d < 1.8) {
        Nearby::Talk(id)
    } else if let Some(s) = shop_here {
        Nearby::Shop(s)
    } else if let Some((id, _, _)) = ground_here {
        Nearby::Ground(id)
    } else if map.nearest_house_entrance(zone, position).is_some() {
        Nearby::HouseDoor
    } else if let Some((slot, stage)) = plot_here {
        Nearby::Plot(slot, stage)
    } else if let Some(id) = decor_here {
        Nearby::Decor(id)
    } else if let Some((id, _)) = talk_here {
        Nearby::Talk(id)
    } else if near_pond(zone, position) {
        Nearby::Pond
    } else if terrive_shared::race::near_start(zone, position) {
        Nearby::RaceStart
    } else if let Some(seat) = free_seat {
        Nearby::Seat(seat)
    } else {
        Nearby::None
    };
    let (moving, digit, keys, toggles, chosen, lowering) = {
        let input = world.resource_mut::<Input>();
        let chosen = input.chosen.take();
        use crate::controls::Control;
        let moving = [
            Control::Forward,
            Control::Back,
            Control::Left,
            Control::Right,
            Control::Jump,
        ]
        .iter()
        .any(|c| input.control_held(*c))
            || input.auto_run;
        // 몸을 낮추는 키도 하던 동작을 끝낸다
        let lowering =
            input.control_pressed(Control::Crouch) || input.control_pressed(Control::Prone);
        let digit = DIGITS.iter().position(|k| input.pressed(*k));
        let keys = [Control::Interact, Control::SitDown].map(|c| input.control_pressed(c));
        let toggles = [
            (Control::Bag, WinKind::Bag),
            (Control::Profile, WinKind::Profile),
            (Control::People, WinKind::People),
            (Control::Journal, WinKind::Journal),
        ]
        .map(|(c, k)| (input.control_pressed(c), k));
        (moving, digit, keys, toggles, chosen, lowering)
    };
    let [interact, sit_down] = keys;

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
    if moving || lowering {
        state.set(Action::None);
        if chosen.is_some() && moving {
            state.notify("멈춰 서서 할 수 있어요");
        }
    } else if let Some(action) = chosen {
        // 같은 것을 다시 골라도 처음부터 한다
        state.set(Action::None);
        state.set(action);
    } else if sit_down {
        // 그 자리에 앉기: 같은 키를 다시 누르면 일어선다
        state.set(if state.current == Action::SitGround {
            Action::None
        } else {
            Action::SitGround
        });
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
    // 문에 닿으면 단추 없이 드나든다. 누구 집인지는 서버가 안다
    let (into, out) = (
        map.at_house_door(zone, position),
        map.at_home_exit(zone, position),
    );
    if (into || out) && !state.at_door {
        state.window = Window::None;
        requests.push(if into {
            Box::new(|request| ClientMsg::EnterHome {
                request,
                host: None,
            })
        } else {
            Box::new(|request| ClientMsg::LeaveHome { request })
        });
    }
    state.at_door = into || out;
    if interact {
        if state.window != Window::None {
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
                Nearby::Talk(entity) => {
                    requests.push(Box::new(move |request| ClientMsg::Talk { request, entity }));
                    state.window = Window::Talk(entity);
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
        Window::Talk(id) if !talkable.contains(&id) => state.window = Window::None,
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
        (Window::Shop(_), Some(n)) => {
            if let Some(wins) = world.try_resource_mut::<Windows>() {
                wins.shop_key(n);
            }
        }
        (Window::Homes | Window::Talk(_), Some(n)) => chosen.push((window, n)),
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
            Command::Drop { item, count } => {
                let have = world
                    .resource::<WalletView>()
                    .items
                    .iter()
                    .find(|(i, _)| *i == item)
                    .map_or(0, |(_, n)| *n);
                let count = count.min(have);
                if count > 0 {
                    requests.push(Box::new(move |request| ClientMsg::Drop {
                        request,
                        item,
                        count,
                    }));
                }
            }
            Command::Trade { item, count } => {
                if let Window::Shop(shop) = window {
                    requests.push(Box::new(move |request| ClientMsg::Buy {
                        request,
                        shop,
                        item,
                        count: count as u16,
                    }));
                }
            }
            Command::Choose(WinKind::Homes | WinKind::Talk, n) => chosen.push((window, n)),
            Command::Choose(..) => {}
            Command::SaveLook(avatar) => {
                let wins = world.resource_mut::<Windows>();
                let name = wins.draft_name.take().unwrap_or_default();
                wins.shut(WinKind::Look);
                requests.push(Box::new(move |request| ClientMsg::SetLook {
                    request,
                    name,
                    avatar,
                }));
            }
            Command::EditName => {
                if let Some(chat) = world.try_resource_mut::<ChatState>() {
                    chat.open_for(Target::Name);
                }
            }
            Command::Whisper(n) => {
                let to = world
                    .resource::<SocialView>()
                    .friends
                    .get(n)
                    .map(|f| Target::Whisper(f.account, f.name.clone()));
                if let (Some(to), Some(chat)) = (to, world.try_resource_mut::<ChatState>()) {
                    chat.open_for(to);
                }
            }
            Command::WriteNote => {
                if let Some(chat) = world.try_resource_mut::<ChatState>() {
                    chat.open_for(Target::Note);
                }
            }
            Command::Social(op, who) => {
                requests.push(Box::new(move |request| ClientMsg::Social {
                    request,
                    op,
                    who,
                }));
            }
            Command::GiveUp(guide) => {
                requests.push(Box::new(move |request| ClientMsg::GiveUp {
                    request,
                    guide,
                }));
            }
            Command::Close(WinKind::Shop | WinKind::Homes | WinKind::Talk) => {
                world.resource_mut::<ActionState>().window = Window::None;
            }
            Command::Close(_) => {}
        }
    }
    for (window, n) in chosen {
        match window {
            Window::Talk(entity) if n == 0 => {
                requests.push(Box::new(move |request| ClientMsg::Talk { request, entity }));
            }
            Window::Talk(_) if n == 1 => {
                world.resource_mut::<ActionState>().window = Window::None;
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
            Window::Shop(_) | Window::Talk(_) | Window::None => {}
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
    dress_up(world, player, zone);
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
    let length = match state.current {
        Action::Wave | Action::Clap => Some(SHORT_EMOTE_SECS),
        Action::Emote(e) => e.length(),
        _ => None,
    };
    if length.is_some_and(|l| state.elapsed > l) {
        state.set(Action::None);
    }
    // 연못에서 멀어지면 (밀리거나 해서) 낚시를 그만둔다
    if state.current == Action::Fish && nearby != Nearby::Pond {
        state.set(Action::None);
    }
    state.prompt = match (state.window, state.current, nearby) {
        (Window::Shop(_) | Window::Talk(_), ..) => None,
        (_, Action::Fish, _) => Some(match fish_state {
            FishState::Bite => "F 당기기!",
            _ => "찌를 보며 기다리는 중 · 움직이면 그만",
        }),
        (Window::Homes, ..) => Some("숫자 키로 고르기 · F 닫기"),
        (_, Action::Sit(_), _) => Some("F 일어서기"),
        (_, Action::SitGround | Action::Lie, _) => Some("움직이면 일어서기"),
        (_, _, Nearby::Talk(_)) => Some("F 이야기하기"),
        (_, _, Nearby::Shop(_)) => Some("F 점원에게 말 걸기"),
        (_, _, Nearby::Ground(_)) => Some("F 줍기"),
        (_, _, Nearby::HouseDoor) => Some("F 이웃집 놀러 가기"),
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
    // 동작을 하는 동안에는 선 자세에서 시작한다
    if action != Action::None {
        world.resource_mut::<Input>().stance = Stance::Stand;
    }
    if let Some(input) = world.get_mut::<MoveInput>(player) {
        input.action = action;
        if action != Action::None {
            input.stance = Stance::Stand;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use terrive_shared::map::{OUTDOOR, WorldMap};

    /// 집 문에 닿으면 단추 없이 들어가기를 한 번만 청하고, 물러났다 다시 닿으면 또 청한다
    #[test]
    fn touching_a_house_door_asks_once() {
        let map = WorldMap::build();
        let b = map
            .buildings
            .iter()
            .find(|b| b.kind == terrive_shared::map::BuildingKind::House)
            .unwrap();
        let at = |d: f32| {
            Transform::at(terrive_math::Vec3::new(
                b.door_x,
                0.0,
                b.door_z() + b.door_side * d,
            ))
        };
        let mut w = World::new();
        w.insert_resource::<SharedMap>(WorldMap::shared());
        w.insert_resource(ActionState::default());
        w.insert_resource(Input::default());
        w.insert_resource(WalletView::default());
        w.insert_resource(MeView::default());
        w.insert_resource(crate::home::HomeView::default());
        w.insert_resource(crate::play::FishView::default());
        w.insert_resource(crate::play::BallView::default());
        w.insert_resource(crate::race::RaceView::default());
        let me = w.spawn_with((LocalPlayer, at(3.0), InZone(OUTDOOR), MoveInput::default()));
        // 접속하지 않았으므로 청할 때마다 알림이 뜬다
        let mut step = |d: f32| {
            w.resource_mut::<ActionState>().notice = None;
            w.insert(me, at(d));
            player_actions(&mut w, 0.02);
            w.resource::<ActionState>().notice.is_some()
        };
        let asked = [3.0, 0.4, 0.4, 1.3, 0.4].map(&mut step);
        assert_eq!(asked, [false, true, false, false, true]);
    }
}
