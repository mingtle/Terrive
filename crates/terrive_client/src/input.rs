use std::collections::HashSet;

use terrive_platform::{Event, Key, MouseButton};

use crate::controls::{Bindings, Control};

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
    /// 걷기 키로 켠 천천히 걷기
    pub walk_mode: bool,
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
            } => self.right_mouse = pressed,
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

    /// 모든 키를 놓은 것으로 (채팅창을 열 때)
    pub fn release_all(&mut self) {
        self.held.clear();
        self.pressed_this_frame.clear();
    }

    /// 프레임 끝에 호출
    pub fn end_frame(&mut self) {
        self.pressed_this_frame.clear();
        self.mouse_delta = (0.0, 0.0);
        self.scroll = 0.0;
    }
}
