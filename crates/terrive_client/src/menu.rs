//! 일시정지 메뉴와 설정 화면.
//!
//! 설정은 꾸미기 화면처럼 세 자리로 나뉜다: 왼쪽에 쪽 목록, 가운데에 묶음마다 모은 줄들, 오른쪽에 고른 줄의
//! 설명과 기본값. 정도를 고르는 것은 가로 막대, 켜고 끄는 것은 스위치, 몇 가지 가운데 고르는 것은 이름이
//! 다 보이는 단추 줄이다. 화면 크기에 맞춰 통째로 키워 그린다.
//! 마우스 없이도 된다: ↑↓ 줄, ←→ 값, Q·E 쪽, Esc 뒤로.

use terrive_platform::Key;
use terrive_render::{Icon, Overlay, Panel, ShapeKind};

use crate::controls::{Bindings, Control, Kind, Opt, reserved};
use crate::graphics::{Graphics, Setting};
use crate::ui;
use crate::windows::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Closed,
    Main,
    Settings,
}

/// 메뉴에서 고른 결과
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuResult {
    None,
    Resume,
    /// 캐릭터 고르기 화면으로
    Characters,
    Quit,
}

/// 설정의 쪽
const TABS: [(&str, &str, Icon); 6] = [
    ("화면", "창 · 밝기 · 프레임", Icon::Sun),
    ("그래픽", "화질 · 빛 · 풍경", Icon::Leaf),
    ("소리", "음악 · 효과음", Icon::Chat),
    ("조작", "마우스 · 움직임", Icon::Mouse),
    ("키 설정", "키보드 바꾸기", Icon::Keyboard),
    ("시점과 안내", "카메라 · 도움말", Icon::Compass),
];
const KEYS_TAB: usize = 4;

/// 바탕으로 삼는 화면 크기. 이보다 크거나 작으면 통째로 늘리고 줄인다
const BASE: (f32, f32) = (1180.0, 700.0);
/// 왼쪽 쪽 목록과 오른쪽 설명의 너비
const SIDE_W: f32 = 196.0;
const INFO_W: f32 = 268.0;
const HEAD_H: f32 = 30.0;

const FEEL: [Opt; 11] = [
    Opt::Sensitivity,
    Opt::Vertical,
    Opt::FpSensitivity,
    Opt::AimSensitivity,
    Opt::InvertY,
    Opt::FaceLook,
    Opt::Crouch,
    Opt::Prone,
    Opt::Lean,
    Opt::Run,
    Opt::Aim,
];
const PLAY: [Opt; 6] = [
    Opt::Fov,
    Opt::Distance,
    Opt::Shoulder,
    Opt::RunView,
    Opt::HeadLook,
    Opt::Hints,
];

/// 설정 한 줄
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    Set(Setting),
    Opt(Opt),
    Key(Control),
}

/// 쪽 안의 묶음: 이름과 줄들
fn sections(tab: usize) -> Vec<(&'static str, Vec<Item>)> {
    let set = |list: &[Setting]| list.iter().copied().map(Item::Set).collect();
    let opt = |list: &[Opt]| list.iter().copied().map(Item::Opt).collect();
    let key = |list: &[Control]| list.iter().copied().map(Item::Key).collect();
    match tab {
        0 => vec![
            ("창", set(&Setting::SCREEN[..2])),
            ("보기", set(&Setting::SCREEN[2..4])),
            ("프레임", set(&Setting::SCREEN[4..])),
        ],
        1 => vec![
            ("한 번에 고르기", set(&Setting::PICTURE[..1])),
            ("해상도", set(&Setting::PICTURE[1..4])),
            ("빛과 그림자", set(&Setting::PICTURE[4..8])),
            ("풍경", set(&Setting::PICTURE[8..])),
        ],
        2 => vec![
            ("전체", set(&Setting::SOUND[..1])),
            ("따로 맞추기", set(&Setting::SOUND[1..])),
        ],
        3 => vec![("마우스", opt(&FEEL[..5])), ("움직임", opt(&FEEL[5..]))],
        KEYS_TAB => vec![
            ("이동", key(&Control::ALL[..7])),
            ("자세", key(&Control::ALL[7..12])),
            ("시점", key(&Control::ALL[12..14])),
            ("어울리기", key(&Control::ALL[14..17])),
            ("창 열기", key(&Control::ALL[17..])),
        ],
        _ => vec![("카메라", opt(&PLAY[..4])), ("보이기", opt(&PLAY[4..]))],
    }
}

fn items(tab: usize) -> Vec<Item> {
    sections(tab).into_iter().flat_map(|s| s.1).collect()
}

/// 이름이 다 보이게 늘어놓을 것들 (막대나 키면 빈 목록)
fn options(item: Item) -> &'static [&'static str] {
    match item {
        Item::Set(s) => s.options(),
        Item::Opt(o) => match o.kind() {
            Kind::Choice(list) => list,
            Kind::Slider(..) => &[],
        },
        Item::Key(_) => &[],
    }
}

/// 너비에 맞춰 낱말 사이에서 줄을 바꾼다
fn wrap(text: &str, size: f32, w: f32) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in text.split(' ') {
        let line = out.last_mut().expect("한 줄은 있다");
        let next = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || ui::text_width(&next, size) <= w {
            *line = next;
        } else {
            out.push(word.to_string());
        }
    }
    out
}

/// 누를 수 있는 곳
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hot {
    /// 첫 화면의 칸
    Tile(usize),
    Tab(usize),
    Row(usize),
    /// 앞·다음 값 (막대 양쪽의 빼기·더하기)
    Step(usize, i32),
    /// 늘어놓은 것 가운데 하나
    Pick(usize, usize),
    /// 이 줄만 기본값으로
    ResetOne(usize),
    /// 가로 막대 (줄, 막대가 시작하는 x, 길이)
    Bar(usize, f32, f32),
    Reset,
    Back,
}

/// 첫 화면의 칸
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tile {
    Resume,
    Settings,
    Characters,
    Quit,
}

/// 일시정지 메뉴 상태
#[derive(Debug, Default)]
pub struct Menu {
    pub page: Page,
    pub selected: usize,
    pub tab: usize,
    /// 키 바꾸기에서 새 키를 기다리는 중
    pub waiting: bool,
    cursor: (f32, f32),
    /// 메인 화면에서 연 설정 (게임으로 돌아가는 항목이 없다)
    pub on_title: bool,
    /// 마지막으로 그린 누를 곳들
    hots: Vec<(Rect, Hot)>,
    /// 끌고 있는 막대 (줄, 시작 x, 길이)
    drag: Option<(usize, f32, f32)>,
    /// 화질 설정 (메뉴에서 바꾸면 저장한다)
    pub graphics: Graphics,
    /// 지금 쓰는 MSAA (설정과 다르면 "다시 켜면 적용")
    pub msaa_now: u32,
    /// 바뀐 것을 파일에 적는다 (그림 찍기·시험에서는 끈다)
    keep: bool,
}

impl Menu {
    pub fn with_graphics(graphics: Graphics) -> Self {
        Self {
            graphics,
            keep: true,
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
        self.drag = None;
    }

    pub fn open_settings(&mut self, tab: usize) {
        self.page = Page::Settings;
        self.tab = tab.min(TABS.len() - 1);
        self.selected = 0;
        self.waiting = false;
        self.drag = None;
    }

    fn tiles(&self) -> &'static [Tile] {
        const ALL: [Tile; 4] = [Tile::Resume, Tile::Settings, Tile::Characters, Tile::Quit];
        if self.on_title { &ALL[..2] } else { &ALL }
    }

    fn save(&self, b: &Bindings) {
        if self.keep {
            self.graphics.save();
            b.save();
        }
    }

    /// Esc: 키 기다리기 취소 → 한 단계 뒤로 → 닫기
    pub fn back(&mut self) -> MenuResult {
        self.drag = None;
        if self.waiting {
            self.waiting = false;
        } else if self.page == Page::Settings && !self.on_title {
            self.page = Page::Main;
            self.selected = 1;
        } else {
            self.page = Page::Closed;
            return MenuResult::Resume;
        }
        MenuResult::None
    }

    fn hot(&self) -> Option<Hot> {
        self.hots
            .iter()
            .rev()
            .find(|(r, _)| r.contains(self.cursor))
            .map(|(_, h)| *h)
    }

    pub fn cursor_moved(&mut self, x: f32, y: f32, bindings: &mut Bindings) {
        self.cursor = (x, y);
        if self.waiting {
            return;
        }
        if let Some(bar) = self.drag {
            self.pull(bar, bindings);
            return;
        }
        if let Some(
            Hot::Tile(i) | Hot::Row(i) | Hot::Step(i, _) | Hot::Bar(i, ..) | Hot::Pick(i, _),
        ) = self.hot()
        {
            self.selected = i;
        }
    }

    /// 막대를 커서 자리까지 끈다
    fn pull(&mut self, (row, x, w): (usize, f32, f32), b: &mut Bindings) {
        let k = ((self.cursor.0 - x) / w).clamp(0.0, 1.0);
        let list = items(self.tab);
        match list.get(row) {
            Some(Item::Set(s)) => {
                if let Some((lo, hi, _)) = s.slides() {
                    self.graphics.put(*s, lo + (hi - lo) * k);
                }
            }
            Some(Item::Opt(o)) => {
                if let Kind::Slider(lo, hi, _) = o.kind() {
                    b.put(*o, lo + (hi - lo) * k);
                }
            }
            _ => {}
        }
    }

    pub fn press(&mut self, bindings: &mut Bindings) -> MenuResult {
        if self.waiting {
            self.waiting = false;
            return MenuResult::None;
        }
        match self.hot() {
            Some(Hot::Tile(i)) => {
                self.selected = i;
                return self.enter();
            }
            Some(Hot::Tab(t)) => self.open_settings(t),
            Some(Hot::Row(i)) => {
                self.selected = i;
                if self.tab == KEYS_TAB {
                    self.waiting = true;
                }
            }
            Some(Hot::Step(i, d)) => {
                self.selected = i;
                self.step(d, bindings);
            }
            Some(Hot::Pick(i, n)) => {
                self.selected = i;
                match items(self.tab).get(i) {
                    Some(Item::Set(s)) => self.graphics.choose(*s, n),
                    Some(Item::Opt(o)) => bindings.put(*o, n as f32),
                    _ => {}
                }
                self.save(bindings);
            }
            Some(Hot::ResetOne(i)) => {
                match items(self.tab).get(i) {
                    Some(Item::Set(s)) => self.graphics.reset(*s),
                    Some(Item::Opt(o)) => bindings.reset(*o),
                    Some(Item::Key(c)) => bindings.set(*c, Bindings::default().key(*c)),
                    None => {}
                }
                self.save(bindings);
            }
            Some(Hot::Bar(i, x, w)) => {
                self.selected = i;
                self.drag = Some((i, x, w));
                self.pull((i, x, w), bindings);
            }
            Some(Hot::Reset) => self.reset(bindings),
            Some(Hot::Back) => return self.back(),
            None => {}
        }
        MenuResult::None
    }

    /// 마우스를 뗐다: 끌던 막대를 놓고 저장한다
    pub fn release(&mut self, bindings: &Bindings) {
        if self.drag.take().is_some() {
            self.save(bindings);
        }
    }

    fn enter(&mut self) -> MenuResult {
        match self.tiles().get(self.selected) {
            Some(Tile::Resume) => {
                self.page = Page::Closed;
                MenuResult::Resume
            }
            Some(Tile::Settings) => {
                self.open_settings(self.tab);
                MenuResult::None
            }
            Some(Tile::Characters) => {
                self.page = Page::Closed;
                MenuResult::Characters
            }
            Some(Tile::Quit) => MenuResult::Quit,
            None => MenuResult::None,
        }
    }

    /// 고른 줄의 값을 앞(-1)·다음(+1)으로
    fn step(&mut self, dir: i32, b: &mut Bindings) {
        match items(self.tab).get(self.selected) {
            Some(Item::Set(s)) => self.graphics.step(*s, dir),
            Some(Item::Opt(o)) => {
                let v = match o.kind() {
                    Kind::Slider(lo, hi, step) => {
                        // 한 번에 막대의 1/20쯤 (칸의 배수로)
                        let jump = ((hi - lo) / 20.0 / step).round().max(1.0) * step;
                        b.get(*o) + jump * dir as f32
                    }
                    Kind::Choice(list) => (b.get(*o) + dir as f32).rem_euclid(list.len() as f32),
                };
                b.put(*o, v);
            }
            _ => return,
        }
        self.save(b);
    }

    /// 보고 있는 쪽만 기본값으로
    fn reset(&mut self, b: &mut Bindings) {
        if self.tab == KEYS_TAB {
            b.reset_keys();
        }
        for item in items(self.tab) {
            match item {
                Item::Set(s) => self.graphics.reset(s),
                Item::Opt(o) => b.reset(o),
                Item::Key(_) => {}
            }
        }
        self.save(b);
    }

    /// 키 입력. 메뉴가 열려 있으면 모든 키를 메뉴가 받는다.
    pub fn key(&mut self, key: Key, bindings: &mut Bindings) -> MenuResult {
        if self.waiting {
            if key == Key::Escape {
                self.waiting = false;
            } else if !reserved(key)
                && let Some(Item::Key(c)) = items(self.tab).get(self.selected)
            {
                bindings.set(*c, key);
                self.save(bindings);
                self.waiting = false;
            }
            return MenuResult::None;
        }
        if key == Key::Escape {
            return self.back();
        }
        if self.page == Page::Main {
            let n = self.tiles().len();
            match key {
                Key::Left | Key::A | Key::Up | Key::W => {
                    self.selected = (self.selected + n - 1) % n
                }
                Key::Right | Key::D | Key::Down | Key::S => self.selected = (self.selected + 1) % n,
                Key::Enter | Key::Space => return self.enter(),
                _ => {}
            }
            return MenuResult::None;
        }
        let n = items(self.tab).len();
        match key {
            Key::Q => self.open_settings((self.tab + TABS.len() - 1) % TABS.len()),
            Key::E | Key::Tab => self.open_settings((self.tab + 1) % TABS.len()),
            Key::Up | Key::W => self.selected = (self.selected + n - 1) % n,
            Key::Down | Key::S => self.selected = (self.selected + 1) % n,
            Key::Enter | Key::Space if self.tab == KEYS_TAB => self.waiting = true,
            Key::Left | Key::A => self.step(-1, bindings),
            Key::Right | Key::D | Key::Enter | Key::Space => self.step(1, bindings),
            _ => {}
        }
        MenuResult::None
    }

    /// 메뉴를 화면에 그린다
    pub fn draw(&mut self, bindings: &Bindings, screen: (f32, f32), out: &mut Overlay) {
        self.hots.clear();
        if !self.is_open() {
            return;
        }
        // 메뉴 위로 이름표·안내 글이 비치지 않게 다른 화면 글은 지운다
        out.clear();
        let k = (screen.0 / BASE.0).min(screen.1 / BASE.1).clamp(0.4, 4.0);
        let size = (screen.0 / k, screen.1 / k);
        let real = self.cursor;
        self.cursor = (real.0 / k, real.1 / k);
        let mut all = Overlay::default();
        if self.page == Page::Main {
            self.draw_main(size, &mut all);
        } else {
            self.draw_settings(bindings, size, &mut all);
        }
        self.cursor = real;
        ui::place(out, all, k, (0.0, 0.0));
        for (r, hot) in &mut self.hots {
            *r = Rect::new(r.x * k, r.y * k, r.w * k, r.h * k);
            if let Hot::Bar(_, x, w) = hot {
                (*x, *w) = (*x * k, *w * k);
            }
        }
    }

    /// 첫 화면: 왼쪽에 제목, 오른쪽에 큰 그림표 칸들
    fn draw_main(&mut self, (w, h): (f32, f32), out: &mut Overlay) {
        out.panels
            .push(Panel::new(0.0, 0.0, w, h, [0.0, 0.002, 0.006, 0.93]).fade(1.0, 0.85, 0.75));
        let tx = (w * 0.08).max(48.0);
        let ty = h * 0.34;
        let (title, note) = if self.on_title {
            ("설정", "마을에 가기 전에 편하게 맞춰 두세요.")
        } else {
            ("일시정지", "잠깐 쉬어 가는 중이에요. 세상은 계속 흘러가요.")
        };
        ui::label(out, title, tx, ty, 34.0, ui::CREAM);
        ui::ornament(out, tx, ty + 56.0, 260.0, ui::alpha(ui::GOLD, 0.6));
        ui::label(out, "Terrive", tx + 2.0, ty + 70.0, 15.0, ui::GOLD);
        ui::label(out, note, tx + 2.0, ty + 96.0, 13.0, ui::DIM);

        let list = self.tiles();
        let gap = 16.0;
        let tile = 140.0f32.min((w * 0.5 - 60.0) / 4.0);
        let grid_w = tile * list.len() as f32 + gap * (list.len() as f32 - 1.0);
        let gx = (w * 0.54).max(tx + 320.0).min(w - grid_w - 40.0);
        let y = h / 2.0 - tile / 2.0;
        for (i, t) in list.iter().enumerate() {
            let (icon, name) = match t {
                Tile::Resume if self.on_title => (Icon::Play, "돌아가기"),
                Tile::Resume => (Icon::Play, "계속하기"),
                Tile::Settings => (Icon::Gear, "설정"),
                Tile::Characters => (Icon::People, "캐릭터 고르기"),
                Tile::Quit => (Icon::Power, "게임 끝내기"),
            };
            let x = gx + i as f32 * (tile + gap);
            self.hots.push((Rect::new(x, y, tile, tile), Hot::Tile(i)));
            let on = i == self.selected;
            out.panels.push(
                Panel::new(
                    x,
                    y,
                    tile,
                    tile,
                    ui::alpha(ui::INK, if on { 0.92 } else { 0.7 }),
                )
                .round(12.0)
                .shadow(0.8)
                .border(
                    if on {
                        ui::alpha(ui::GOLD, 0.95)
                    } else {
                        [1.0, 1.0, 1.0, 0.1]
                    },
                    if on { 2.0 } else { 1.0 },
                ),
            );
            let accent = if *t == Tile::Quit {
                [0.95, 0.32, 0.26, 1.0]
            } else if on {
                ui::GOLD
            } else {
                ui::CREAM
            };
            let (cx, cy) = (x + tile / 2.0, y + tile * 0.42);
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
            out.icon(icon, cx, cy, tile * 0.24, accent);
            ui::label_at(out, name, cx, y + tile * 0.8, 14.0, accent, (0.5, 0.5));
        }
        ui::label_at(
            out,
            "방향키 고르기 · Enter 실행 · Esc 돌아가기",
            w / 2.0,
            h - 34.0,
            13.0,
            ui::DIM,
            (0.5, 0.5),
        );
    }

    /// 설정: 왼쪽에 쪽 목록, 가운데에 줄들, 오른쪽에 설명
    fn draw_settings(&mut self, b: &Bindings, (w, h): (f32, f32), out: &mut Overlay) {
        out.panels
            .push(Panel::new(0.0, 0.0, w, h, [0.0, 0.002, 0.006, 0.86]));
        let pw = 1240.0f32.min(w - 32.0);
        let ph = 700.0f32.min(h - 20.0);
        let (x0, y0) = ((w - pw) / 2.0, (h - ph) / 2.0);
        ui::card(out, x0, y0, pw, ph);

        // 왼쪽: 쪽 목록
        out.panels.push(
            Panel::new(
                x0 + 1.0,
                y0 + 1.0,
                SIDE_W + 22.0,
                ph - 2.0,
                [0.03, 0.034, 0.05, 0.55],
            )
            .round(13.0),
        );
        out.icon(Icon::Gear, x0 + 34.0, y0 + 40.0, 26.0, ui::GOLD);
        ui::label_at(
            out,
            "설정",
            x0 + 58.0,
            y0 + 40.0,
            24.0,
            ui::CREAM,
            (0.0, 0.5),
        );
        for (i, (name, about, icon)) in TABS.iter().enumerate() {
            let r = Rect::new(x0 + 14.0, y0 + 80.0 + i as f32 * 66.0, SIDE_W - 4.0, 58.0);
            let on = i == self.tab;
            let hover = r.contains(self.cursor);
            if on || hover {
                out.panels.push(
                    Panel::new(
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        ui::alpha(ui::GOLD, if on { 0.14 } else { 0.05 }),
                    )
                    .round(10.0),
                );
            }
            if on {
                out.panels
                    .push(Panel::new(r.x, r.y + 13.0, 3.5, r.h - 26.0, ui::GOLD).round(1.7));
            }
            let color = if on { ui::GOLD } else { ui::CREAM };
            let cy = r.y + r.h / 2.0;
            out.icon(*icon, r.x + 30.0, cy, 24.0, color);
            ui::label_at(out, *name, r.x + 56.0, cy - 9.0, 17.0, color, (0.0, 0.5));
            ui::label_at(
                out,
                *about,
                r.x + 56.0,
                cy + 12.0,
                12.0,
                ui::DIM,
                (0.0, 0.5),
            );
            self.hots.push((r, Hot::Tab(i)));
        }
        let r = Rect::new(x0 + 18.0, y0 + ph - 60.0, SIDE_W - 12.0, 40.0);
        ui::pill(out, "돌아가기", r.x, r.y, r.w, r.h, r.contains(self.cursor));
        self.hots.push((r, Hot::Back));

        // 가운데: 묶음마다 모은 줄들
        let left = x0 + SIDE_W + 42.0;
        let cw = pw - SIDE_W - INFO_W - 82.0;
        ui::label_at(
            out,
            TABS[self.tab].0,
            left,
            y0 + 40.0,
            22.0,
            ui::CREAM,
            (0.0, 0.5),
        );
        let r = Rect::new(left + cw - 140.0, y0 + 24.0, 140.0, 32.0);
        ui::pill(
            out,
            "모두 기본값으로",
            r.x,
            r.y,
            r.w,
            r.h,
            r.contains(self.cursor),
        );
        self.hots.push((r, Hot::Reset));
        let top = y0 + 70.0;
        let room = ph - 70.0 - 18.0;
        let list = sections(self.tab);
        let two = self.tab == KEYS_TAB;
        // 키는 두 단으로: 이동·자세와 나머지
        let split = if two { 2 } else { list.len() };
        let fit = |s: &[(&str, Vec<Item>)]| {
            let rows: usize = s.iter().map(|g| g.1.len()).sum();
            (room - s.len() as f32 * (HEAD_H + 8.0)) / rows.max(1) as f32
        };
        let row_h = fit(&list[..split]).min(fit(&list[split..])).min(48.0);
        let col = if two { (cw - 18.0) / 2.0 } else { cw };
        let mut i = 0;
        let mut y = top;
        for (n, (name, rows)) in list.iter().enumerate() {
            if n == split {
                y = top;
            }
            let x = if n >= split { left + col + 18.0 } else { left };
            ui::shape(out, ShapeKind::Diamond, x + 5.0, y + 15.0, 4.0, ui::GOLD);
            ui::label_at(out, *name, x + 16.0, y + 15.0, 14.0, ui::GOLD, (0.0, 0.5));
            let from = x + 26.0 + ui::text_width(name, 14.0);
            out.panels.push(
                Panel::new(
                    from,
                    y + 14.5,
                    x + col - from,
                    1.0,
                    ui::alpha(ui::GOLD, 0.35),
                )
                .fade(1.0, 1.0, 0.0),
            );
            y += HEAD_H;
            for item in rows {
                let r = Rect::new(x, y, col, row_h - 4.0);
                self.draw_row(i, *item, r, b, out);
                i += 1;
                y += row_h;
            }
            y += 8.0;
        }

        // 오른쪽: 고른 줄의 설명
        let x = x0 + pw - INFO_W - 20.0;
        out.panels.push(
            Panel::new(x, y0 + 20.0, INFO_W, ph - 40.0, [0.03, 0.034, 0.05, 0.7])
                .round(12.0)
                .border(ui::alpha(ui::CREAM, 0.08), 1.0),
        );
        if let Some(item) = items(self.tab).get(self.selected) {
            self.draw_info(*item, b, (x + 22.0, y0 + 48.0, INFO_W - 44.0), out);
        }
        let fy = y0 + ph - 108.0;
        for (k, (key, what)) in [
            ("Q  E", "다른 쪽"),
            ("↑  ↓", "줄 고르기"),
            ("←  →", "값 바꾸기"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = fy + k as f32 * 25.0;
            ui::keycap(out, key, x + 22.0, y - 8.0, 11.0);
            ui::label_at(out, what, x + 84.0, y, 12.5, ui::DIM, (0.0, 0.5));
        }
    }

    /// 고른 줄의 이름, 설명, 지금 값과 기본값, 부담
    fn draw_info(
        &mut self,
        item: Item,
        b: &Bindings,
        (x, y, w): (f32, f32, f32),
        out: &mut Overlay,
    ) {
        let (first, plain) = (Graphics::default(), Bindings::default());
        let (label, help, now, base) = match item {
            Item::Set(s) => (
                s.label(),
                s.help(),
                self.graphics.value(s, self.msaa_now),
                first.value(s, first.msaa),
            ),
            Item::Opt(o) => (o.label(), o.help(), b.value(o), plain.value(o)),
            Item::Key(c) => (
                c.label(),
                if self.waiting {
                    "바꿀 키를 누르세요. Esc를 누르면 그대로 둬요."
                } else {
                    "줄을 누르고 새 키를 누르면 바뀌어요. 그 키를 쓰던 동작과는 서로 바뀌어요."
                },
                b.key(c).name().to_string(),
                plain.key(c).name().to_string(),
            ),
        };
        let mut y = y;
        for line in wrap(label, 19.0, w) {
            ui::label_at(out, line, x, y, 19.0, ui::CREAM, (0.0, 0.5));
            y += 26.0;
        }
        ui::ornament(out, x, y - 4.0, w, ui::alpha(ui::GOLD, 0.45));
        y += 20.0;
        for line in wrap(help, 14.5, w) {
            let color = ui::alpha(ui::CREAM, 0.82);
            ui::label_at(out, line, x, y, 14.5, color, (0.0, 0.5));
            y += 23.0;
        }
        y += 16.0;
        if let Item::Set(s) = item
            && let Some(load) = s.load()
        {
            ui::label_at(out, "그래픽 카드 부담", x, y, 13.0, ui::DIM, (0.0, 0.5));
            y += 20.0;
            for k in 0..3u8 {
                let color = match (k < load, load) {
                    (false, _) => ui::alpha(ui::CREAM, 0.12),
                    (_, 1) => [0.42, 0.85, 0.50, 1.0],
                    (_, 2) => ui::GOLD,
                    _ => [0.95, 0.42, 0.30, 1.0],
                };
                let r = (x + k as f32 * 40.0, y - 4.0);
                out.panels
                    .push(Panel::new(r.0, r.1, 34.0, 8.0, color).round(4.0));
            }
            let word = ["가벼움", "보통", "큼"][load as usize - 1];
            ui::label_at(out, word, x + 128.0, y, 13.0, ui::CREAM, (0.0, 0.5));
            y += 32.0;
        }
        let changed = now != base;
        for (name, value, color) in [
            ("지금", &now, if changed { ui::GOLD } else { ui::CREAM }),
            ("기본값", &base, ui::CREAM),
        ] {
            ui::label_at(out, name, x, y, 13.0, ui::DIM, (0.0, 0.5));
            let lines = wrap(value, 14.0, w - 60.0);
            for line in lines {
                ui::label_at(out, line, x + w, y, 14.0, color, (1.0, 0.5));
                y += 20.0;
            }
            y += 6.0;
        }
        if changed {
            let r = Rect::new(x, y + 6.0, w, 34.0);
            let hover = r.contains(self.cursor);
            ui::pill(out, "이것만 기본값으로", r.x, r.y, r.w, r.h, hover);
            self.hots.push((r, Hot::ResetOne(self.selected)));
        }
    }

    fn draw_row(&mut self, i: usize, item: Item, r: Rect, b: &Bindings, out: &mut Overlay) {
        let on = i == self.selected;
        self.hots.push((r, Hot::Row(i)));
        let row = if on {
            Panel::new(r.x, r.y, r.w, r.h, ui::alpha(ui::GOLD, 0.1))
                .border(ui::alpha(ui::GOLD, 0.55), 1.0)
        } else {
            Panel::new(r.x, r.y, r.w, r.h, ui::alpha(ui::CREAM, 0.035))
        };
        out.panels.push(row.round(9.0));
        let cy = r.y + r.h / 2.0;
        let color = if on { ui::GOLD } else { ui::CREAM };
        let label = match item {
            Item::Set(s) => s.label(),
            Item::Opt(o) => o.label(),
            Item::Key(c) => c.label(),
        };
        ui::label_at(out, label, r.x + 16.0, cy, 15.0, color, (0.0, 0.5));
        // 오른쪽 자리: 키, 막대, 스위치, 단추 줄
        let wide = (r.w * 0.58).min(400.0);
        let x = r.x + r.w - wide - 10.0;
        if let Item::Key(c) = item {
            let text = if self.waiting && on {
                "새 키를 누르세요…"
            } else {
                b.key(c).name()
            };
            let kw = (ui::text_width(text, 14.0) + 14.0 * 0.9).max(21.7);
            ui::keycap(out, text, r.x + r.w - 12.0 - kw, cy - 10.8, 14.0);
            return;
        }
        let range = match item {
            Item::Set(s) => s
                .slides()
                .map(|(lo, hi, _)| (self.graphics.amount(s) - lo) / (hi - lo)),
            Item::Opt(o) => match o.kind() {
                Kind::Slider(lo, hi, _) => Some((b.get(o) - lo) / (hi - lo)),
                Kind::Choice(_) => None,
            },
            Item::Key(_) => None,
        };
        if let Some(k) = range {
            let value = match item {
                Item::Set(s) => self.graphics.value(s, self.msaa_now),
                Item::Opt(o) => b.value(o),
                Item::Key(_) => String::new(),
            };
            let end = x + wide;
            let (bx, bw) = (x + 44.0, wide - 44.0 - 102.0);
            self.hots.push((
                Rect::new(bx - 10.0, r.y, bw + 20.0, r.h),
                Hot::Bar(i, bx, bw),
            ));
            for (sign, cx, by) in [("-", x + 15.0, -1), ("+", end - 73.0, 1)] {
                let s = Rect::new(cx - 14.0, cy - 14.0, 28.0, 28.0);
                let hover = s.contains(self.cursor);
                let edge = ui::alpha(ui::CREAM, if hover { 0.6 } else { 0.14 });
                out.panels.push(
                    Panel::new(s.x, s.y, s.w, s.h, [0.03, 0.034, 0.05, 0.9])
                        .round(14.0)
                        .border(edge, 1.0),
                );
                let color = if hover { ui::GOLD } else { ui::CREAM };
                ui::label_at(out, sign, cx, cy, 17.0, color, (0.5, 0.5));
                self.hots.push((s, Hot::Step(i, by)));
            }
            ui::bar(out, bx, cy, bw, k, on);
            ui::label_at(out, value, end - 4.0, cy, 15.0, color, (1.0, 0.5));
            return;
        }
        let list = options(item);
        let now = match item {
            Item::Set(s) => self.graphics.option(s),
            Item::Opt(o) => Some(b.get(o) as usize),
            Item::Key(_) => None,
        };
        if list == ["끔", "켬"] {
            // 스위치
            let lit = now == Some(1);
            let s = Rect::new(r.x + r.w - 64.0, cy - 13.0, 52.0, 26.0);
            let (fill, edge) = if lit {
                (ui::alpha(ui::GOLD, 0.85), ui::GOLD)
            } else {
                (ui::alpha(ui::CREAM, 0.1), ui::alpha(ui::CREAM, 0.3))
            };
            out.panels.push(
                Panel::new(s.x, s.y, s.w, s.h, fill)
                    .round(13.0)
                    .border(edge, 1.0),
            );
            let kx = if lit { s.x + s.w - 13.0 } else { s.x + 13.0 };
            let knob = if lit { ui::INK } else { ui::CREAM };
            ui::shape(out, ShapeKind::Dot, kx, cy, 9.0, knob);
            let word = if lit { "켬" } else { "끔" };
            let color = if lit { ui::GOLD } else { ui::DIM };
            ui::label_at(out, word, s.x - 12.0, cy, 14.5, color, (1.0, 0.5));
            let hit = Rect::new(s.x - 50.0, r.y, r.x + r.w - s.x + 50.0, r.h);
            self.hots.push((hit, Hot::Pick(i, !lit as usize)));
            return;
        }
        // 이름이 다 보이는 단추 줄
        let h = (r.h - 6.0).min(34.0);
        out.panels.push(
            Panel::new(x, cy - h / 2.0, wide, h, [0.02, 0.023, 0.035, 0.9])
                .round(8.0)
                .border(ui::alpha(ui::CREAM, 0.1), 1.0),
        );
        let cell = wide / list.len() as f32;
        for (n, name) in list.iter().enumerate() {
            let s = Rect::new(x + n as f32 * cell, cy - h / 2.0, cell, h);
            let lit = now == Some(n);
            if lit {
                out.panels.push(
                    Panel::new(
                        s.x + 2.0,
                        s.y + 2.0,
                        s.w - 4.0,
                        s.h - 4.0,
                        ui::alpha(ui::GOLD, 0.2),
                    )
                    .round(6.5)
                    .border(ui::alpha(ui::GOLD, 0.9), 1.2),
                );
            }
            let mut size = 14.0;
            while ui::text_width(name, size) > cell - 10.0 && size > 9.0 {
                size -= 0.5;
            }
            let color = match (lit, s.contains(self.cursor)) {
                (true, _) => ui::GOLD,
                (_, true) => ui::CREAM,
                _ => ui::alpha(ui::CREAM, 0.66),
            };
            let cx = s.x + s.w / 2.0;
            ui::label_at(out, *name, cx, cy, size, color, (0.5, 0.5));
            self.hots.push((s, Hot::Pick(i, n)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (f32, f32) = (1280.0, 720.0);

    fn drawn(m: &mut Menu, b: &Bindings) {
        m.draw(b, SCREEN, &mut Overlay::default());
    }

    #[test]
    fn rebinds_with_keyboard() {
        let mut b = Bindings::default();
        let mut m = Menu::default();
        m.open();
        m.key(Key::Right, &mut b);
        m.key(Key::Enter, &mut b);
        assert_eq!(m.page, Page::Settings);
        for _ in 0..KEYS_TAB {
            m.key(Key::E, &mut b);
        }
        m.key(Key::Enter, &mut b); // 앞으로
        assert!(m.waiting);
        m.key(Key::Enter, &mut b);
        assert!(m.waiting, "예약된 키는 받지 않는다");
        m.key(Key::Y, &mut b);
        assert_eq!(b.key(Control::Forward), Key::Y);
        m.key(Key::Enter, &mut b);
        assert_eq!(m.key(Key::Escape, &mut b), MenuResult::None);
        assert!(!m.waiting);
        m.key(Key::Escape, &mut b);
        assert_eq!(m.page, Page::Main);
        assert_eq!(m.key(Key::Escape, &mut b), MenuResult::Resume);
        assert!(!m.is_open());
    }

    /// 막대를 누른 채 끌면 끝에서 끝까지 바뀐다
    #[test]
    fn bars_follow_the_cursor() {
        let mut b = Bindings::default();
        let mut m = Menu::default();
        for tab in 0..TABS.len() {
            m.open_settings(tab);
            drawn(&mut m, &b);
            let bars: Vec<_> = m
                .hots
                .iter()
                .filter_map(|(r, h)| match h {
                    Hot::Bar(i, x, w) => Some((*i, *x, *w, r.y + r.h / 2.0)),
                    _ => None,
                })
                .collect();
            for (i, x, w, y) in bars {
                let item = items(tab)[i];
                let read = |m: &Menu, b: &Bindings| match item {
                    Item::Set(s) => (m.graphics.amount(s), s.slides().unwrap()),
                    Item::Opt(o) => match o.kind() {
                        Kind::Slider(lo, hi, st) => (b.get(o), (lo, hi, st)),
                        _ => unreachable!(),
                    },
                    Item::Key(_) => unreachable!(),
                };
                m.cursor_moved(x + w * 0.5, y, &mut b);
                m.press(&mut b);
                m.cursor_moved(x + w + 90.0, y + 200.0, &mut b);
                let (v, (lo, hi, _)) = read(&m, &b);
                assert!((v - hi).abs() < 1e-3, "{item:?} {v}");
                m.cursor_moved(x - 90.0, y, &mut b);
                m.release(&b);
                m.cursor_moved(x + w, y, &mut b);
                assert!((read(&m, &b).0 - lo).abs() < 1e-3, "놓은 뒤에는 그대로");
            }
        }
    }

    /// 쪽마다 모든 줄이 카드 안에 있고 서로 겹치지 않으며, 작은 화면에서도 그렇다
    #[test]
    fn rows_fit_on_small_screens() {
        let b = Bindings::default();
        let mut m = Menu::default();
        for tab in 0..TABS.len() {
            m.open_settings(tab);
            for screen in [(1280.0, 720.0), (1024.0, 600.0), (2560.0, 1440.0)] {
                m.draw(&b, screen, &mut Overlay::default());
                let rows: Vec<Rect> = m
                    .hots
                    .iter()
                    .filter(|(_, h)| matches!(h, Hot::Row(_)))
                    .map(|(r, _)| *r)
                    .collect();
                assert_eq!(rows.len(), items(tab).len());
                for (i, r) in rows.iter().enumerate() {
                    assert!(r.x >= 0.0 && r.x + r.w <= screen.0 && r.y + r.h < screen.1);
                    for o in &rows[i + 1..] {
                        let apart = r.x + r.w <= o.x || r.y + r.h <= o.y || o.y + o.h <= r.y;
                        assert!(apart, "{tab} {r:?} {o:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn reset_only_touches_this_page() {
        let mut b = Bindings::default();
        let mut m = Menu::default();
        b.put(Opt::Sensitivity, 2.0);
        b.put(Opt::Fov, 80.0);
        m.open_settings(3);
        m.reset(&mut b);
        assert_eq!(b.get(Opt::Sensitivity), 1.0);
        assert_eq!(b.get(Opt::Fov), 80.0);
    }

    /// 단추 줄과 스위치를 누르면 그 값이 되고, 한 줄만 되돌릴 수 있다
    #[test]
    fn choices_are_picked_directly() {
        let mut b = Bindings::default();
        let mut m = Menu::default();
        for tab in 0..TABS.len() {
            m.open_settings(tab);
            drawn(&mut m, &b);
            for (r, hot) in m.hots.clone() {
                let Hot::Pick(i, n) = hot else { continue };
                m.cursor_moved(r.x + r.w / 2.0, r.y + r.h / 2.0, &mut b);
                m.press(&mut b);
                let now = match items(tab)[i] {
                    Item::Set(s) => m.graphics.option(s),
                    Item::Opt(o) => Some(b.get(o) as usize),
                    Item::Key(_) => None,
                };
                assert_eq!(now, Some(n), "{:?}", items(tab)[i]);
            }
        }
        m.open_settings(3);
        b.put(Opt::Sensitivity, 2.0);
        b.put(Opt::Vertical, 2.0);
        drawn(&mut m, &b);
        let (r, _) = *m.hots.iter().find(|h| h.1 == Hot::ResetOne(0)).unwrap();
        m.cursor_moved(r.x + 5.0, r.y + 5.0, &mut b);
        m.press(&mut b);
        assert_eq!((b.get(Opt::Sensitivity), b.get(Opt::Vertical)), (1.0, 2.0));
    }
}
