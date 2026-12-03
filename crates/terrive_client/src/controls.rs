//! 조작 키 설정과 일시정지 메뉴.
//!
//! - 키는 동작(Control)마다 하나씩 바꿀 수 있고, 사용자 데이터 폴더의 `controls.txt`에 저장된다.
//! - 게임 중에는 마우스가 창에 갇혀 움직이기만 해도 시점이 돈다. Esc를 누르면 메뉴가 열리고 커서가 풀린다.
//! - 메뉴: 계속하기 · 조작 키 바꾸기 · 마우스 감도 · 게임 끝내기. 마우스로 누르거나 ↑↓·Enter로 고른다.

use std::path::PathBuf;

use terrive_platform::Key;
use terrive_render::{Anchor, Overlay, Panel, Text};

/// 바꿀 수 있는 동작
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    Forward,
    Back,
    Left,
    Right,
    Run,
    Jump,
    TurnLeft,
    TurnRight,
    Interact,
    Bag,
    BigMap,
}

impl Control {
    pub const ALL: [Control; 11] = [
        Control::Forward,
        Control::Back,
        Control::Left,
        Control::Right,
        Control::Run,
        Control::Jump,
        Control::TurnLeft,
        Control::TurnRight,
        Control::Interact,
        Control::Bag,
        Control::BigMap,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Control::Forward => "앞으로",
            Control::Back => "뒤로",
            Control::Left => "왼쪽으로",
            Control::Right => "오른쪽으로",
            Control::Run => "달리기",
            Control::Jump => "점프",
            Control::TurnLeft => "시점 왼쪽으로 돌리기",
            Control::TurnRight => "시점 오른쪽으로 돌리기",
            Control::Interact => "상호작용 (앉기·가게·집·낚시)",
            Control::Bag => "가방",
            Control::BigMap => "큰 지도",
        }
    }

    /// 설정 파일에 쓰는 이름
    fn key_name(self) -> &'static str {
        match self {
            Control::Forward => "forward",
            Control::Back => "back",
            Control::Left => "left",
            Control::Right => "right",
            Control::Run => "run",
            Control::Jump => "jump",
            Control::TurnLeft => "turn_left",
            Control::TurnRight => "turn_right",
            Control::Interact => "interact",
            Control::Bag => "bag",
            Control::BigMap => "big_map",
        }
    }

    fn default_key(self) -> Key {
        match self {
            Control::Forward => Key::W,
            Control::Back => Key::S,
            Control::Left => Key::A,
            Control::Right => Key::D,
            Control::Run => Key::Shift,
            Control::Jump => Key::Space,
            Control::TurnLeft => Key::Q,
            Control::TurnRight => Key::E,
            Control::Interact => Key::F,
            Control::Bag => Key::I,
            Control::BigMap => Key::M,
        }
    }
}

/// 메뉴가 쓰지 못하게 막은 키 (메뉴·채팅·감정 표현·가게 번호에 쓰인다)
pub fn reserved(key: Key) -> bool {
    matches!(
        key,
        Key::Escape
            | Key::Enter
            | Key::Backspace
            | Key::F3
            | Key::Other
            | Key::Digit0
            | Key::Digit1
            | Key::Digit2
            | Key::Digit3
            | Key::Digit4
            | Key::Digit5
            | Key::Digit6
            | Key::Digit7
            | Key::Digit8
            | Key::Digit9
    )
}

/// 동작별 키와 마우스 감도
#[derive(Debug, Clone, PartialEq)]
pub struct Bindings {
    keys: [Key; Control::ALL.len()],
    /// 마우스 감도 (1 = 기본)
    pub sensitivity: f32,
    /// 마우스 위아래 뒤집기
    pub invert_y: bool,
}

impl Default for Bindings {
    fn default() -> Self {
        Self {
            keys: Control::ALL.map(|c| c.default_key()),
            sensitivity: 1.0,
            invert_y: false,
        }
    }
}

impl Bindings {
    pub fn key(&self, c: Control) -> Key {
        self.keys[c as usize]
    }

    /// 키를 바꾼다. 다른 동작이 같은 키를 쓰고 있으면 서로 맞바꾼다.
    pub fn set(&mut self, c: Control, key: Key) {
        let old = self.keys[c as usize];
        if let Some(other) = self.keys.iter().position(|k| *k == key) {
            self.keys[other] = old;
        }
        self.keys[c as usize] = key;
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# Terrive 조작 설정 (게임 안 메뉴에서 바꿀 수 있다)\n");
        for c in Control::ALL {
            out += &format!("{}={}\n", c.key_name(), self.key(c).name());
        }
        out += &format!("sensitivity={:.2}\n", self.sensitivity);
        out += &format!("invert_y={}\n", self.invert_y);
        out
    }

    /// 읽을 수 없는 줄은 건너뛰고 기본값을 쓴다
    pub fn from_text(text: &str) -> Bindings {
        let mut b = Bindings::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            if k == "sensitivity" {
                if let Ok(s) = v.parse::<f32>() {
                    b.sensitivity = s.clamp(0.2, 4.0);
                }
            } else if k == "invert_y" {
                b.invert_y = v == "true";
            } else if let (Some(c), Some(key)) = (
                Control::ALL.into_iter().find(|c| c.key_name() == k),
                Key::from_name(v),
            ) && !reserved(key)
            {
                b.set(c, key);
            }
        }
        b
    }

    fn path() -> Option<PathBuf> {
        terrive_platform::os::data_dir().map(|d| d.join("controls.txt"))
    }

    pub fn load() -> Bindings {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| Bindings::from_text(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, self.to_text()) {
            eprintln!("[controls] 저장 실패: {e}");
        }
    }

    /// 화면 아래 조작 안내
    pub fn hint(&self) -> String {
        let k = |c| self.key(c).name();
        format!(
            "{}{}{}{} 이동 · {} 달리기 · {} 점프 · 마우스 시점 · Enter 채팅 · 1 손 흔들기 · 2 박수 · 3 춤 · {} 상호작용 · {} 가방 · {} 지도 · Esc 메뉴",
            k(Control::Forward),
            k(Control::Left),
            k(Control::Back),
            k(Control::Right),
            k(Control::Run),
            k(Control::Jump),
            k(Control::Interact),
            k(Control::Bag),
            k(Control::BigMap),
        )
    }
}

/// 메뉴 화면
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Closed,
    Main,
    Keys,
}

/// 메뉴에서 고른 결과
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuResult {
    None,
    Resume,
    Quit,
}

const MAIN_ITEMS: [&str; 5] = [
    "계속하기",
    "조작 키 바꾸기",
    "마우스 감도",
    "마우스 위아래 뒤집기",
    "게임 끝내기",
];

/// 일시정지 메뉴 상태
#[derive(Debug, Default)]
pub struct Menu {
    pub page: Page,
    pub selected: usize,
    /// 키 바꾸기에서 새 키를 기다리는 중
    pub waiting: bool,
    cursor: (f32, f32),
    /// 마지막으로 그린 항목 자리 (마우스로 고르기)
    rows: Vec<(f32, f32, f32, f32)>,
}

impl Menu {
    pub fn is_open(&self) -> bool {
        self.page != Page::Closed
    }

    pub fn open(&mut self) {
        self.page = Page::Main;
        self.selected = 0;
        self.waiting = false;
    }

    fn item_count(&self) -> usize {
        match self.page {
            Page::Closed => 0,
            Page::Main => MAIN_ITEMS.len(),
            // 동작들 + 기본값으로 + 돌아가기
            Page::Keys => Control::ALL.len() + 2,
        }
    }

    /// Esc: 키 기다리기 취소 → 한 단계 뒤로 → 닫기
    pub fn back(&mut self) -> MenuResult {
        if self.waiting {
            self.waiting = false;
        } else if self.page == Page::Keys {
            self.page = Page::Main;
            self.selected = 1;
        } else {
            self.page = Page::Closed;
            return MenuResult::Resume;
        }
        MenuResult::None
    }

    pub fn cursor_moved(&mut self, x: f32, y: f32) {
        self.cursor = (x, y);
        if self.waiting {
            return;
        }
        if let Some(i) = self.row_at(x, y) {
            self.selected = i;
        }
    }

    fn row_at(&self, x: f32, y: f32) -> Option<usize> {
        self.rows
            .iter()
            .position(|(rx, ry, w, h)| x >= *rx && x <= rx + w && y >= *ry && y <= ry + h)
    }

    pub fn click(&mut self, bindings: &mut Bindings) -> MenuResult {
        let (x, y) = self.cursor;
        match self.row_at(x, y) {
            Some(i) => {
                self.selected = i;
                self.activate(bindings, 0)
            }
            None => MenuResult::None,
        }
    }

    /// 키 입력. 메뉴가 열려 있으면 모든 키를 메뉴가 받는다.
    pub fn key(&mut self, key: Key, bindings: &mut Bindings) -> MenuResult {
        if self.waiting {
            if key == Key::Escape {
                self.waiting = false;
            } else if !reserved(key) {
                let c = Control::ALL[self.selected];
                bindings.set(c, key);
                bindings.save();
                self.waiting = false;
            }
            return MenuResult::None;
        }
        let n = self.item_count();
        match key {
            Key::Escape => self.back(),
            Key::Up | Key::W => {
                self.selected = (self.selected + n - 1) % n;
                MenuResult::None
            }
            Key::Down | Key::S => {
                self.selected = (self.selected + 1) % n;
                MenuResult::None
            }
            Key::Left | Key::A => self.activate(bindings, -1),
            Key::Right | Key::D => self.activate(bindings, 1),
            Key::Enter | Key::Space => self.activate(bindings, 0),
            _ => MenuResult::None,
        }
    }

    /// 고른 항목을 실행한다. `step`은 감도 같은 값을 줄이거나(-1) 늘린다(+1).
    fn activate(&mut self, bindings: &mut Bindings, step: i32) -> MenuResult {
        match self.page {
            Page::Closed => MenuResult::None,
            Page::Main => match self.selected {
                0 if step == 0 => {
                    self.page = Page::Closed;
                    MenuResult::Resume
                }
                1 if step == 0 => {
                    self.page = Page::Keys;
                    self.selected = 0;
                    MenuResult::None
                }
                2 => {
                    let d = if step == 0 { 1 } else { step };
                    let mut s = bindings.sensitivity + d as f32 * 0.1;
                    if step == 0 && s > 3.0 {
                        s = 0.3;
                    }
                    bindings.sensitivity = (s.clamp(0.2, 4.0) * 10.0).round() / 10.0;
                    bindings.save();
                    MenuResult::None
                }
                3 => {
                    bindings.invert_y = !bindings.invert_y;
                    bindings.save();
                    MenuResult::None
                }
                4 if step == 0 => MenuResult::Quit,
                _ => MenuResult::None,
            },
            Page::Keys => {
                if step != 0 {
                    return MenuResult::None;
                }
                let n = Control::ALL.len();
                if self.selected < n {
                    self.waiting = true;
                } else if self.selected == n {
                    *bindings = Bindings {
                        sensitivity: bindings.sensitivity,
                        invert_y: bindings.invert_y,
                        ..Bindings::default()
                    };
                    bindings.save();
                } else {
                    self.page = Page::Main;
                    self.selected = 1;
                }
                MenuResult::None
            }
        }
    }

    /// 메뉴를 화면에 그린다
    pub fn draw(&mut self, bindings: &Bindings, screen: (f32, f32), out: &mut Overlay) {
        self.rows.clear();
        if !self.is_open() {
            return;
        }
        let (w, h) = screen;
        // 메뉴 위로 이름표·안내 글이 비치지 않게 다른 화면 글은 지운다
        out.clear();
        // 뒤 화면을 어둡게
        out.panels.push(Panel {
            x: 0.0,
            y: 0.0,
            width: w,
            height: h,
            color: [0.0, 0.0, 0.0, 0.55],
        });
        let items: Vec<(String, String)> = match self.page {
            Page::Closed => Vec::new(),
            Page::Main => MAIN_ITEMS
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let value = match i {
                        2 => format!("◀ {:.1} ▶", bindings.sensitivity),
                        3 => (if bindings.invert_y {
                            "켜짐"
                        } else {
                            "꺼짐"
                        })
                        .to_string(),
                        _ => String::new(),
                    };
                    (s.to_string(), value)
                })
                .collect(),
            Page::Keys => Control::ALL
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let key = if self.waiting && i == self.selected {
                        "새 키를 누르세요…".to_string()
                    } else {
                        bindings.key(*c).name().to_string()
                    };
                    (c.label().to_string(), key)
                })
                .chain([
                    ("기본값으로 되돌리기".to_string(), String::new()),
                    ("돌아가기".to_string(), String::new()),
                ])
                .collect(),
        };
        let title = match self.page {
            Page::Keys => "조작 키 바꾸기",
            _ => "메뉴",
        };
        let row_h = 40.0;
        let panel_w = 520.0f32.min(w - 40.0);
        let panel_h = 90.0 + row_h * items.len() as f32 + 40.0;
        let x0 = (w - panel_w) / 2.0;
        let y0 = ((h - panel_h) / 2.0).max(10.0);
        out.panels.push(Panel {
            x: x0,
            y: y0,
            width: panel_w,
            height: panel_h,
            color: [0.02, 0.025, 0.035, 0.97],
        });
        out.panels.push(Panel {
            x: x0,
            y: y0,
            width: panel_w,
            height: 4.0,
            color: [0.95, 0.72, 0.30, 1.0],
        });
        let mut t = Text::new(
            title,
            Anchor::Screen {
                x: x0 + 28.0,
                y: y0 + 26.0,
            },
            26.0,
            [1.0, 0.95, 0.85, 1.0],
        );
        t.pivot = (0.0, 0.0);
        out.texts.push(t);
        for (i, (label, value)) in items.iter().enumerate() {
            let y = y0 + 80.0 + i as f32 * row_h;
            let rx = x0 + 16.0;
            let rw = panel_w - 32.0;
            self.rows.push((rx, y, rw, row_h - 4.0));
            if i == self.selected {
                out.panels.push(Panel {
                    x: rx,
                    y,
                    width: rw,
                    height: row_h - 4.0,
                    color: [0.95, 0.72, 0.30, 0.22],
                });
            }
            let color = if i == self.selected {
                [1.0, 0.92, 0.70, 1.0]
            } else {
                [0.88, 0.88, 0.9, 1.0]
            };
            let mut l = Text::new(
                label.clone(),
                Anchor::Screen {
                    x: rx + 14.0,
                    y: y + 8.0,
                },
                19.0,
                color,
            );
            l.pivot = (0.0, 0.0);
            out.texts.push(l);
            if !value.is_empty() {
                let mut v = Text::new(
                    value.clone(),
                    Anchor::Screen {
                        x: rx + rw - 14.0,
                        y: y + 8.0,
                    },
                    19.0,
                    [0.95, 0.80, 0.45, 1.0],
                );
                v.pivot = (1.0, 0.0);
                out.texts.push(v);
            }
        }
        let help = match self.page {
            Page::Keys if self.waiting => "바꿀 키를 누르세요 (Esc 취소)",
            Page::Keys => {
                "고른 뒤 Enter나 클릭 → 새 키 누르기 · 같은 키를 쓰던 동작과는 서로 바뀝니다"
            }
            _ => "↑↓ 고르기 · Enter/클릭 실행 · ←→ 값 바꾸기 · Esc 닫기",
        };
        let mut hint = Text::new(
            help,
            Anchor::Screen {
                x: x0 + panel_w / 2.0,
                y: y0 + panel_h - 30.0,
            },
            15.0,
            [0.7, 0.72, 0.76, 1.0],
        );
        hint.pivot = (0.5, 0.0);
        out.texts.push(hint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_round_trip() {
        let mut b = Bindings::default();
        b.set(Control::Jump, Key::C);
        b.sensitivity = 1.7;
        b.invert_y = true;
        assert_eq!(Bindings::from_text(&b.to_text()), b);
    }

    #[test]
    fn taking_a_used_key_swaps() {
        let mut b = Bindings::default();
        b.set(Control::Forward, Key::S);
        assert_eq!(b.key(Control::Forward), Key::S);
        assert_eq!(b.key(Control::Back), Key::W);
    }

    #[test]
    fn broken_lines_fall_back_to_defaults() {
        let b = Bindings::from_text("jump=Enter\nforward=???\nsensitivity=abc\n");
        assert_eq!(b, Bindings::default());
    }

    #[test]
    fn menu_rebinds_with_keyboard() {
        let mut b = Bindings::default();
        let mut m = Menu::default();
        m.open();
        m.key(Key::Down, &mut b);
        m.key(Key::Enter, &mut b); // 조작 키 바꾸기
        assert_eq!(m.page, Page::Keys);
        m.key(Key::Enter, &mut b); // 앞으로
        assert!(m.waiting);
        // 저장 파일을 건드리지 않게 예약 키로 시험하고, 바꾸기는 set으로 확인한다
        m.key(Key::Enter, &mut b);
        assert!(m.waiting, "예약된 키는 받지 않는다");
        assert_eq!(m.key(Key::Escape, &mut b), MenuResult::None);
        assert!(!m.waiting);
        m.key(Key::Escape, &mut b);
        assert_eq!(m.page, Page::Main);
        assert_eq!(m.key(Key::Escape, &mut b), MenuResult::Resume);
        assert!(!m.is_open());
    }
}
