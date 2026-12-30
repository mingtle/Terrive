use std::collections::HashSet;

use terrive_platform::{Event, Key, MouseButton};

use terrive_shared::components::{Action, Stance};

use crate::controls::{Bindings, Control};
use crate::wheel::Wheel;

/// 현재 눌린 키와 이번 프레임의 마우스 이동량
#[derive(Default)]
pub struct Input {
    held: HashSet<Key>,
    pressed_this_frame: HashSet<Key>,
    /// 동작별 키 설정
    pub bindings: Bindings,
    /// 마우스가 창에 갇혀 있어 움직이기만 해도 시점이 도는지
    pub captured: bool,
    pub right_mouse: bool,
    pub mouse_delta: (f32, f32),
    pub scroll: f32,
    /// 지금 하려는 몸 자세
    pub stance: Stance,
    /// 기울이기 (-1 왼쪽, 1 오른쪽)
    pub lean: i8,
    pub auto_run: bool,
    /// '눌러서 바꾸기'로 켜 둔 달리기·어깨 시점
    pub run_on: bool,
    pub aim_on: bool,
    /// 누르고 있는 이동 키 (앞뒤, 좌우)
    pub steer: (f32, f32),
    /// 문을 지날 때 누르고 있던 이동 키: 바꿀 때까지 앞으로 걷는다
    pub carry_on: Option<(f32, f32)>,
    right_pressed: bool,
    pub wheel: Wheel,
    /// 감정 표현 바퀴에서 막 고른 것
    pub chosen: Option<Action>,
}

impl Input {
    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Key { key, pressed: true } => {
                if self.held.insert(key) {
                    self.pressed_this_frame.insert(key);
                }
            }
            Event::Key {
                key,
                pressed: false,
            } => {
                self.held.remove(&key);
            }
            Event::MouseButton {
                button: MouseButton::Right,
                pressed,
            } => {
                self.right_pressed |= pressed && !self.right_mouse;
                self.right_mouse = pressed;
            }
            Event::MouseMotion { dx, dy } => {
                self.mouse_delta.0 += dx;
                self.mouse_delta.1 += dy;
            }
            Event::Scroll { lines } => self.scroll += lines,
            _ => {}
        }
    }

    /// 동작 키가 눌려 있는지
    pub fn control_held(&self, c: Control) -> bool {
        self.held(self.bindings.key(c))
    }

    /// 동작 키가 이번 프레임에 새로 눌렸는지
    pub fn control_pressed(&self, c: Control) -> bool {
        self.pressed(self.bindings.key(c))
    }

    pub fn held(&self, key: Key) -> bool {
        self.held.contains(&key)
    }

    /// 이번 프레임에 새로 눌렸는지
    pub fn pressed(&self, key: Key) -> bool {
        self.pressed_this_frame.contains(&key)
    }

    /// 마우스 오른쪽 단추를 이번 프레임에 새로 눌렀는지
    pub fn right_pressed(&self) -> bool {
        self.right_pressed
    }

    /// 모든 키를 놓은 것으로 (채팅창을 열 때)
    pub fn release_all(&mut self) {
        self.held.clear();
        self.pressed_this_frame.clear();
        self.right_mouse = false;
        self.wheel.open = false;
        self.auto_run = false;
    }

    /// 프레임 끝에 호출
    pub fn end_frame(&mut self) {
        self.pressed_this_frame.clear();
        self.mouse_delta = (0.0, 0.0);
        self.scroll = 0.0;
        self.right_pressed = false;
    }
}
