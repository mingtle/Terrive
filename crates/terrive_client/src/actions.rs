//! 내 캐릭터의 동작: 감정 표현(1 손 흔들기, 2 박수, 3 춤)과 상호작용(F 앉기/일어서기).
//! 동작은 입력(MoveInput)에 실려 예측·서버 판정을 거친다. 움직이거나 뛰면 끝난다.

use terrive_core::ecs::World;
use terrive_platform::Key;
use terrive_shared::components::{Action, InZone, Pose, Transform};
use terrive_shared::map::{SEAT_REACH, SharedMap, horizontal_distance};

use crate::components::{LocalPlayer, Remote};
use crate::input::Input;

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

    let (moving, keys) = {
        let input = world.resource::<Input>();
        let moving = [Key::W, Key::A, Key::S, Key::D, Key::Space]
            .iter()
            .any(|k| input.held(*k));
        let keys = [Key::Digit1, Key::Digit2, Key::Digit3, Key::F].map(|k| input.pressed(k));
        (moving, keys)
    };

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
    }
    let [wave, clap, dance, interact] = keys;
    let toggle = |state: &mut ActionState, a: Action| {
        let next = if state.current == a { Action::None } else { a };
        state.set(next);
    };
    if wave {
        toggle(state, Action::Wave);
    }
    if clap {
        toggle(state, Action::Clap);
    }
    if dance {
        toggle(state, Action::Dance);
    }
    let sitting = matches!(state.current, Action::Sit(_));
    if interact {
        if sitting {
            state.set(Action::None);
        } else if let Some(seat) = free_seat {
            state.set(Action::Sit(seat));
        } else {
            state.notify("가까이에 빈 자리가 없어요");
        }
    }
    if matches!(state.current, Action::Wave | Action::Clap) && state.elapsed > SHORT_EMOTE_SECS {
        state.set(Action::None);
    }
    state.prompt = match (matches!(state.current, Action::Sit(_)), free_seat) {
        (true, _) => Some("F 일어서기"),
        (false, Some(_)) => Some("F 앉기"),
        _ => None,
    };
    let action = state.current;
    if let Some(input) = world.get_mut::<terrive_shared::components::MoveInput>(player) {
        input.action = action;
    }
}
