use std::collections::HashSet;

use terrive_platform::{Event, Key, MouseButton};

/// 현재 눌린 키와 이번 프레임의 마우스 이동량
#[derive(Default)]
pub struct Input {
    held: HashSet<Key>,
    pressed_this_frame: HashSet<Key>,
    pub right_mouse: bool,
    pub mouse_delta: (f32, f32),
    pub scroll: f32,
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
