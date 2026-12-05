//! 조작 키 설정과 일시정지 메뉴.
//!
//! - 키는 동작(Control)마다 하나씩 바꿀 수 있고, 사용자 데이터 폴더의 `controls.txt`에 저장된다.
//! - 게임 중에는 마우스가 창에 갇혀 움직이기만 해도 시점이 돈다. Esc를 누르면 메뉴가 열리고 커서가 풀린다.
//! - 메뉴: 계속하기 · 조작 키 바꾸기 · 마우스 감도 · 게임 끝내기. 마우스로 누르거나 ↑↓·Enter로 고른다.

use std::path::PathBuf;

use terrive_platform::Key;
use terrive_render::{Anchor, Icon, Overlay, Panel, ShapeKind, Text};

use crate::graphics::{Graphics, Setting};
use crate::ui;

/// 바꿀 수 있는 동작
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    Forward,
    Back,
    Left,
    Right,
    Run,
    Walk,
    Jump,
    SitDown,
    LieDown,
    TurnLeft,
    TurnRight,
    Interact,
    Bag,
    BigMap,
    Profile,
    People,
    Journal,
}

impl Control {
    pub const ALL: [Control; 17] = [
        Control::Forward,
        Control::Back,
        Control::Left,
        Control::Right,
        Control::Run,
        Control::Walk,
        Control::Jump,
        Control::SitDown,
        Control::LieDown,
        Control::TurnLeft,
        Control::TurnRight,
        Control::Interact,
        Control::Bag,
        Control::BigMap,
        Control::Profile,
        Control::People,
        Control::Journal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Control::Forward => "앞으로",
            Control::Back => "뒤로",
            Control::Left => "왼쪽으로",
            Control::Right => "오른쪽으로",
            Control::Run => "달리기",
            Control::Walk => "걷기 (누를 때마다 켜고 끄기)",
            Control::Jump => "점프",
            Control::SitDown => "제자리에 앉기",
            Control::LieDown => "제자리에 엎드리기",
            Control::TurnLeft => "시점 왼쪽으로 돌리기",
            Control::TurnRight => "시점 오른쪽으로 돌리기",
            Control::Interact => "상호작용 (앉기·가게·집·낚시·줍기)",
            Control::Bag => "가방",
            Control::BigMap => "큰 지도",
            Control::Profile => "내 정보",
            Control::People => "사람들",
            Control::Journal => "수첩 (오늘 할 일)",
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
            Control::Walk => "walk",
            Control::Jump => "jump",
            Control::SitDown => "sit_down",
            Control::LieDown => "lie_down",
            Control::TurnLeft => "turn_left",
            Control::TurnRight => "turn_right",
            Control::Interact => "interact",
            Control::Bag => "bag",
            Control::BigMap => "big_map",
            Control::Profile => "profile",
            Control::People => "people",
            Control::Journal => "journal",
        }
    }

    fn default_key(self) -> Key {
        match self {
            Control::Forward => Key::W,
            Control::Back => Key::S,
            Control::Left => Key::A,
            Control::Right => Key::D,
            Control::Run => Key::Shift,
            Control::Walk => Key::Ctrl,
            Control::Jump => Key::Space,
            Control::SitDown => Key::C,
            Control::LieDown => Key::Z,
            Control::TurnLeft => Key::Q,
            Control::TurnRight => Key::E,
            Control::Interact => Key::F,
            Control::Bag => Key::I,
            Control::BigMap => Key::M,
            Control::Profile => Key::P,
            Control::People => Key::O,
            Control::Journal => Key::J,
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
            | Key::F11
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
}

/// 메뉴 화면
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Closed,
    Main,
    Keys,
    Graphics,
}

/// 메뉴에서 고른 결과
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuResult {
    None,
    Resume,
    Quit,
}

const MAIN_ITEMS: [&str; 6] = [
    "계속하기",
    "조작 키 바꾸기",
    "화면 · 화질",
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
    /// 화질 설정 (메뉴에서 바꾸면 저장한다)
    pub graphics: Graphics,
    /// 지금 쓰는 MSAA (설정과 다르면 "다시 켜면 적용")
    pub msaa_now: u32,
}

impl Menu {
    pub fn with_graphics(graphics: Graphics) -> Self {
        Self {
            graphics,
            ..Default::default()
        }
    }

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
            Page::Graphics => Setting::ALL.len() + 2,
        }
    }

    /// Esc: 키 기다리기 취소 → 한 단계 뒤로 → 닫기
    pub fn back(&mut self) -> MenuResult {
        if self.waiting {
            self.waiting = false;
        } else if self.page == Page::Keys {
            self.page = Page::Main;
            self.selected = 1;
        } else if self.page == Page::Graphics {
            self.page = Page::Main;
            self.selected = 2;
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
                2 if step == 0 => {
                    self.page = Page::Graphics;
                    self.selected = 0;
                    MenuResult::None
                }
                3 => {
                    let d = if step == 0 { 1 } else { step };
                    let mut s = bindings.sensitivity + d as f32 * 0.1;
                    if step == 0 && s > 3.0 {
                        s = 0.3;
                    }
                    bindings.sensitivity = (s.clamp(0.2, 4.0) * 10.0).round() / 10.0;
                    bindings.save();
                    MenuResult::None
                }
                4 => {
                    bindings.invert_y = !bindings.invert_y;
                    bindings.save();
                    MenuResult::None
                }
                5 if step == 0 => MenuResult::Quit,
                _ => MenuResult::None,
            },
            Page::Graphics => {
                let n = Setting::ALL.len();
                if self.selected < n {
                    self.graphics.step(
                        Setting::ALL[self.selected],
                        if step == 0 { 1 } else { step },
                    );
                    self.graphics.save();
                } else if step != 0 {
                } else if self.selected == n {
                    self.graphics = Graphics {
                        fps_cap: self.graphics.fps_cap,
                        ..Graphics::default()
                    };
                    self.graphics.save();
                } else {
                    self.page = Page::Main;
                    self.selected = 2;
                }
                MenuResult::None
            }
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
        let items: Vec<(String, String)> = match self.page {
            Page::Closed => Vec::new(),
            Page::Main => MAIN_ITEMS
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let value = match i {
                        2 => self.graphics.value(Setting::Preset, self.msaa_now),
                        3 => format!("◀  {:.1}  ▶", bindings.sensitivity),
                        4 => (if bindings.invert_y {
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
            Page::Graphics => Setting::ALL
                .iter()
                .map(|s| {
                    (
                        s.label().to_string(),
                        format!("◀  {}  ▶", self.graphics.value(*s, self.msaa_now)),
                    )
                })
                .chain([
                    ("기본값으로 되돌리기".to_string(), String::new()),
                    ("돌아가기".to_string(), String::new()),
                ])
                .collect(),
        };
        if self.page == Page::Main {
            self.draw_main(&items, w, h, out);
        } else {
            self.draw_keys(&items, w, h, out);
        }
    }

    /// 첫 화면: 왼쪽에 제목, 오른쪽에 큰 그림표 칸들
    fn draw_main(&mut self, items: &[(String, String)], w: f32, h: f32, out: &mut Overlay) {
        // 왼쪽이 더 짙은 바탕
        out.panels
            .push(Panel::new(0.0, 0.0, w, h, [0.0, 0.002, 0.006, 0.93]).fade(1.0, 0.85, 0.75));
        let tx = (w * 0.08).max(48.0);
        let ty = h * 0.34;
        ui::label(out, "일시정지", tx, ty, 34.0, ui::CREAM);
        ui::ornament(out, tx, ty + 56.0, 260.0, ui::alpha(ui::GOLD, 0.6));
        ui::label(out, "Terrive", tx + 2.0, ty + 70.0, 15.0, ui::GOLD);
        ui::label(
            out,
            "잠깐 쉬어 가는 중이에요. 세상은 계속 흘러가요.",
            tx + 2.0,
            ty + 96.0,
            13.0,
            ui::DIM,
        );
        let icons = [
            Icon::Play,
            Icon::Keyboard,
            Icon::Gear,
            Icon::Mouse,
            Icon::Swap,
            Icon::Power,
        ];
        // 오른쪽에 칸 (한 줄에 3개, 다음 줄 2개)
        let tile = 132.0f32.min((w * 0.5 - 60.0) / 3.0);
        let gap = 16.0;
        let grid_w = tile * 3.0 + gap * 2.0;
        let gx = (w * 0.56).max(tx + 320.0).min(w - grid_w - 30.0);
        let gy = h / 2.0 - tile - gap / 2.0;
        for (i, (label, value)) in items.iter().enumerate() {
            let (col, row) = (i % 3, i / 3);
            let x = gx + col as f32 * (tile + gap);
            let y = gy + row as f32 * (tile + gap);
            self.rows.push((x, y, tile, tile));
            let selected = i == self.selected;
            let quit = i == MAIN_ITEMS.len() - 1;
            let mut card = Panel::new(
                x,
                y,
                tile,
                tile,
                ui::alpha(ui::INK, if selected { 0.92 } else { 0.7 }),
            )
            .round(12.0)
            .shadow(0.8);
            card = card.border(
                if selected {
                    ui::alpha(ui::GOLD, 0.95)
                } else {
                    [1.0, 1.0, 1.0, 0.1]
                },
                if selected { 2.0 } else { 1.0 },
            );
            out.panels.push(card);
            let accent = if quit {
                [0.95, 0.32, 0.26, 1.0]
            } else if selected {
                ui::GOLD
            } else {
                ui::CREAM
            };
            let (cx, cy) = (x + tile / 2.0, y + tile * 0.4);
            ui::shape(
                out,
                ShapeKind::Dot,
                cx,
                cy,
                tile * 0.22,
                ui::alpha(accent, 0.1),
            );
            ui::shape(
                out,
                ShapeKind::Ring(0.05),
                cx,
                cy,
                tile * 0.22,
                ui::alpha(accent, 0.5),
            );
            out.icon(icons[i], cx, cy, tile * 0.24, accent);
            // 이름이 길면 줄을 나눈다
            let name = label
                .replace("마우스 위아래 뒤집기", "위아래 뒤집기")
                .replace("조작 키 바꾸기", "조작 키");
            ui::label_at(out, name, cx, y + tile * 0.74, 14.0, accent, (0.5, 0.5));
            if !value.is_empty() {
                ui::label_at(
                    out,
                    value.clone(),
                    cx,
                    y + tile * 0.89,
                    12.0,
                    ui::alpha(ui::GOLD, 0.9),
                    (0.5, 0.5),
                );
            }
        }
        // 아래 안내
        let help = "방향키 고르기 · Enter 실행 · ←→ 값 바꾸기 · Esc 돌아가기";
        ui::label_at(out, help, w / 2.0, h - 34.0, 13.0, ui::DIM, (0.5, 0.5));
    }

    /// 키 바꾸기: 두 칸 목록 카드
    fn draw_keys(&mut self, items: &[(String, String)], w: f32, h: f32, out: &mut Overlay) {
        out.panels
            .push(Panel::new(0.0, 0.0, w, h, [0.0, 0.002, 0.006, 0.85]));
        let fixed = 2;
        let list = items.len() - fixed;
        let row_h = 36.0;
        let per_col = list.div_ceil(2);
        let gap = 14.0;
        let panel_w = 820.0f32.min(w - 32.0);
        let col_w = (panel_w - 48.0 - gap) / 2.0;
        let head = 70.0;
        let panel_h = head + row_h * per_col as f32 + 58.0 + 14.0;
        let x0 = (w - panel_w) / 2.0;
        let y0 = ((h - panel_h) / 2.0).max(12.0);
        ui::card(out, x0, y0, panel_w, panel_h);
        let graphics = self.page == Page::Graphics;
        let (icon, title) = if graphics {
            (Icon::Gear, "화면 · 화질")
        } else {
            (Icon::Keyboard, "조작 키 바꾸기")
        };
        let hh = ui::card_header(out, icon, title, x0, y0, panel_w);
        let sub = if graphics {
            "←→ 또는 Enter로 바꾸기 · F11·Alt+Enter 전체 화면 · 화질을 낮추면 가벼워요"
        } else if self.waiting {
            "바꿀 키를 누르세요 · Esc 취소"
        } else {
            "고른 뒤 Enter · 같은 키를 쓰던 동작과는 서로 바뀌어요"
        };
        ui::label_at(
            out,
            sub,
            x0 + panel_w - 24.0,
            y0 + 30.0,
            12.0,
            ui::DIM,
            (1.0, 0.5),
        );
        for (i, (label, value)) in items.iter().enumerate() {
            let selected = i == self.selected;
            let (rx, ry, rw, rh) = if i < list {
                let (c, r) = (i / per_col, i % per_col);
                (
                    x0 + 24.0 + c as f32 * (col_w + gap),
                    y0 + hh + 6.0 + r as f32 * row_h,
                    col_w,
                    row_h - 4.0,
                )
            } else {
                let k = i - list;
                let bw = 200.0;
                let bx = x0 + panel_w / 2.0 - bw - gap / 2.0 + k as f32 * (bw + gap);
                (bx, y0 + hh + 6.0 + per_col as f32 * row_h + 12.0, bw, 36.0)
            };
            self.rows.push((rx, ry, rw, rh));
            if i < list {
                if selected {
                    out.panels.push(
                        Panel::new(rx, ry, rw, rh, ui::alpha(ui::GOLD, 0.12))
                            .round(6.0)
                            .border(ui::alpha(ui::GOLD, 0.8), 1.0),
                    );
                } else {
                    ui::band(out, rx, ry, rw, rh, 0.7);
                }
                ui::bullet(out, rx + 12.0, ry + rh / 2.0);
                let color = if selected { ui::GOLD } else { ui::CREAM };
                ui::label_at(
                    out,
                    label.clone(),
                    rx + 24.0,
                    ry + rh / 2.0,
                    14.0,
                    color,
                    (0.0, 0.5),
                );
                if graphics {
                    ui::label_at(
                        out,
                        value.clone(),
                        rx + rw - 12.0,
                        ry + rh / 2.0,
                        12.0,
                        if selected {
                            ui::GOLD
                        } else {
                            ui::alpha(ui::CREAM, 0.85)
                        },
                        (1.0, 0.5),
                    );
                } else if self.waiting && selected {
                    ui::label_at(
                        out,
                        value.clone(),
                        rx + rw - 12.0,
                        ry + rh / 2.0,
                        12.0,
                        ui::GOLD,
                        (1.0, 0.5),
                    );
                } else {
                    let kw = ui::text_width(value, 12.0) + 12.0 * 0.9;
                    ui::keycap(
                        out,
                        value,
                        rx + rw - 10.0 - kw.max(18.6),
                        ry + rh / 2.0 - 9.3,
                        12.0,
                    );
                }
            } else {
                out.panels.push(
                    Panel::new(
                        rx,
                        ry,
                        rw,
                        rh,
                        ui::alpha(
                            if selected { ui::GOLD } else { ui::CREAM },
                            if selected { 0.9 } else { 0.1 },
                        ),
                    )
                    .round(18.0)
                    .border(ui::alpha(ui::GOLD, 0.5), 1.0),
                );
                let color = if selected { ui::INK } else { ui::CREAM };
                let mut t = Text::new(
                    label.clone(),
                    Anchor::Screen {
                        x: rx + rw / 2.0,
                        y: ry + rh / 2.0,
                    },
                    14.0,
                    color,
                );
                t.pivot = (0.5, 0.5);
                out.texts.push(t);
            }
        }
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
