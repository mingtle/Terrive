//! 내 캐릭터의 동작과 상호작용.
//! - 감정 표현(1 손 흔들기, 2 박수, 3 춤), 앉기(F): 입력(MoveInput)에 실려 예측·서버 판정을 거친다.
//! - 가게(F로 열기)와 가방(I): 창이 열려 있으면 숫자 키로 사거나 쓴다. 서버에 요청으로 보낸다.
//!
//! 움직이거나 뛰면 동작이 끝나고 창이 닫힌다.

use terrive_core::ecs::World;
use terrive_platform::Key;
use terrive_shared::components::{Action, InZone, MoveInput, Pose, Transform};
use terrive_shared::map::{SEAT_REACH, SharedMap, horizontal_distance};
use terrive_shared::protocol::ClientMsg;

use crate::components::{LocalPlayer, Remote};
use crate::input::Input;
use crate::net::{NetClient, WalletView};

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
    Bag,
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
    let (moving, digit, keys) = {
        let input = world.resource::<Input>();
        let moving = [Key::W, Key::A, Key::S, Key::D, Key::Space]
            .iter()
            .any(|k| input.held(*k));
        let digit = DIGITS.iter().position(|k| input.pressed(*k));
        let keys = [Key::F, Key::I].map(|k| input.pressed(k));
        (moving, digit, keys)
    };
    let [interact, bag] = keys;

    // 창에서 고른 것 → 서버 요청
    let mut request: Option<Box<dyn FnOnce(u32) -> ClientMsg>> = None;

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
        state.window = Window::None;
    }
    if bag {
        state.window = if state.window == Window::Bag {
            Window::None
        } else {
            Window::Bag
        };
    }
    if interact {
        if let Window::Shop(_) = state.window {
            state.window = Window::None;
        } else if let Some(shop) = shop_here {
            state.window = Window::Shop(shop);
        } else if matches!(state.current, Action::Sit(_)) {
            state.set(Action::None);
        } else if let Some(seat) = free_seat {
            state.set(Action::Sit(seat));
        } else {
            state.notify("가까이에 쓸 수 있는 것이 없어요");
        }
    }
    // 가게에서 멀어지면 닫는다
    if let Window::Shop(i) = state.window
        && shop_here != Some(i)
    {
        state.window = Window::None;
    }

    match (state.window, digit) {
        (Window::Shop(shop), Some(n)) => {
            if let Some(&(item, _)) = map.shop(shop).and_then(|s| s.stock.get(n)) {
                request = Some(Box::new(move |request| ClientMsg::Buy {
                    request,
                    shop,
                    item,
                }));
            }
        }
        (Window::Bag, Some(n)) => {
            let item = world.resource::<WalletView>().items.get(n).map(|(i, _)| *i);
            if let Some(item) = item {
                request = Some(Box::new(move |request| ClientMsg::UseItem {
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

    if let Some(make) = request {
        match world
            .try_resource_mut::<NetClient>()
            .filter(|n| n.connected())
        {
            Some(net) => net.request(make),
            None => world
                .resource_mut::<ActionState>()
                .notify("서버에 접속해 있을 때만 사고팔 수 있어요"),
        }
    }

    let state = world.resource_mut::<ActionState>();
    if matches!(state.current, Action::Wave | Action::Clap) && state.elapsed > SHORT_EMOTE_SECS {
        state.set(Action::None);
    }
    state.prompt = match (state.window, shop_here, state.current, free_seat) {
        (Window::Shop(_), ..) => Some("1~3 사기 · F 닫기"),
        (Window::Bag, ..) => Some("숫자 키로 쓰기 · I 닫기"),
        (_, Some(_), ..) => Some("F 가게"),
        (_, _, Action::Sit(_), _) => Some("F 일어서기"),
        (_, _, _, Some(_)) => Some("F 앉기"),
        _ => None,
    };
    let action = state.current;
    if let Some(input) = world.get_mut::<MoveInput>(player) {
        input.action = action;
    }
}
