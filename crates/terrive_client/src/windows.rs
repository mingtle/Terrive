//! 창: 가방 · 내 정보 · 사람들 · 수첩 · 가게 · 집.
//!
//! - 창은 제목 줄을 끌어 옮기고, 오른쪽 위 ×로 닫는다. 누른 창이 맨 앞으로 온다.
//!   겹친 창은 층을 나눠 그려 뒤 창의 글자가 앞 창 위로 비치지 않는다.
//! - 가방은 칸(6×4)으로 되어 있다. 물건을 끌어 다른 칸에 놓으면 자리가 바뀌고,
//!   창 밖(세상 위)에 놓으면 발밑 바닥에 내려놓는다 (Shift를 누르고 놓으면 하나만).
//!   우클릭이나 두 번 누르기로 쓴다. 칸 배치와 창 자리는 이 PC에 저장한다.
//! - 창이 열려 있으면 마우스 커서가 풀린다 (오른쪽 버튼을 누른 채 끌면 시점이 돈다).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use terrive_core::ecs::World;
use terrive_platform::MouseButton;
use terrive_render::{Anchor, Icon, Overlay, Panel, Text};
use terrive_shared::avatar::Avatar;
use terrive_shared::components::{InZone, Pose, Transform};
use terrive_shared::items::{self, ItemId, MAX_SLOTS, format_coins};
use terrive_shared::map::{SharedMap, ZoneId, horizontal_distance};
use terrive_shared::protocol::{SocialOp, Whereabouts};
use terrive_shared::season::Season;
use terrive_shared::{daily, guide::Guide, people};

use crate::actions::{ActionState, Window as Context};
use crate::components::{DisplayName, LocalPlayer, NetId, Remote, Resident};
use crate::creator::{self, Edit};
use crate::net::{MeView, SocialView, WalletView};
use crate::{cursor, hud, item_art, ui};

/// 창 종류
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bag,
    Profile,
    People,
    Journal,
    Shop,
    Homes,
    /// 꾸미기 (이름과 외형)
    Look,
    /// 방명록
    Notes,
}

impl Kind {
    const ALL: [Kind; 8] = [
        Kind::Bag,
        Kind::Profile,
        Kind::People,
        Kind::Journal,
        Kind::Shop,
        Kind::Homes,
        Kind::Look,
        Kind::Notes,
    ];

    fn i(self) -> usize {
        self as usize
    }

    /// 저장 파일에 쓰는 이름
    fn key(self) -> &'static str {
        match self {
            Kind::Bag => "bag",
            Kind::Profile => "profile",
            Kind::People => "people",
            Kind::Journal => "journal",
            Kind::Shop => "shop",
            Kind::Homes => "homes",
            Kind::Look => "look",
            Kind::Notes => "notes",
        }
    }

    /// 주변에 따라 열리고 닫히는 창 (가게·집 문 앞)
    fn contextual(self) -> bool {
        matches!(self, Kind::Shop | Kind::Homes)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

/// 마우스로 누를 수 있는 곳
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hot {
    /// 창 안 (누르면 앞으로 올 뿐)
    Body(Kind),
    Title(Kind),
    Close(Kind),
    Slot(usize),
    Row(Kind, usize),
    /// 오른쪽 위 단추: 창 열고 닫기
    Toggle(Kind),
    /// 꾸미기 판
    Edit(Edit),
    /// 꾸미기: 이름 칸, 저장, 안내 건너뛰기
    EditName,
    SaveLook,
    /// 수첩의 쪽
    Tab(Tab),
    /// 부탁(false)·안내(true) 그만두기
    GiveUp(bool),
    /// 친구·초대 단추
    Social(SocialOp, u64),
    /// 친구 목록의 n번째에게 귓속말
    Whisper(usize),
    WriteNote,
    Menu,
    Map,
    UseSelected,
    DropSelected,
    /// 내려놓기 확인 창
    Ask(AskHot),
    /// 확인 창이 떠 있을 때 나머지 화면 (누르면 아무 일 없이 막는다)
    Modal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum AskHot {
    Minus,
    Plus,
    Set(u32),
    Confirm,
    Cancel,
}

/// 내려놓기 전에 묻는 중: 몇 개를 내려놓을지
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ask {
    item: ItemId,
    max: u32,
    count: u32,
    /// 숫자 키로 새로 입력하는 중 (첫 숫자가 값을 바꾼다)
    typing: bool,
}

impl Hot {
    fn window(self) -> Option<Kind> {
        match self {
            Hot::Body(k) | Hot::Title(k) | Hot::Close(k) | Hot::Row(k, _) => Some(k),
            Hot::Slot(_) | Hot::UseSelected | Hot::DropSelected => Some(Kind::Bag),
            Hot::Edit(_) | Hot::EditName | Hot::SaveLook => Some(Kind::Look),
            Hot::Tab(_) | Hot::GiveUp(_) => Some(Kind::Journal),
            Hot::Social(..) | Hot::Whisper(_) => Some(Kind::People),
            Hot::WriteNote => Some(Kind::Notes),
            _ => None,
        }
    }
}

/// 창에서 고른 일 (actions가 서버 요청으로 바꾼다)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    /// 고친 이름과 외형을 서버로
    SaveLook(Avatar),
    /// 이름·귓속말(친구 번호)·방명록 쓰기 시작
    EditName,
    Whisper(usize),
    WriteNote,
    Social(SocialOp, u64),
    GiveUp(bool),
    Use(ItemId),
    /// 바닥에 내려놓기
    Drop {
        item: ItemId,
        count: u32,
    },
    /// 가게·집 창의 n번째 줄
    Choose(Kind, usize),
    Close(Kind),
}

enum Drag {
    Window {
        kind: Kind,
        dx: f32,
        dy: f32,
    },
    Item {
        slot: usize,
        item: ItemId,
        from: (f32, f32),
        moved: bool,
    },
}

/// 수첩의 쪽
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Today,
    Collection,
    Residents,
    Help,
}

impl Tab {
    const ALL: [(Tab, &'static str); 4] = [
        (Tab::Today, "오늘"),
        (Tab::Collection, "도감"),
        (Tab::Residents, "주민"),
        (Tab::Help, "도움말"),
    ];
}

/// 가방 칸 크기와 간격
const SLOT: f32 = 52.0;
const SLOT_GAP: f32 = 6.0;
const COLS: usize = 6;
const PAD: f32 = 18.0;
/// 꾸미기 창 너비
const LOOK_W: f32 = creator::WIDTH + 32.0;
/// 꾸미기 창에서 머리 줄 아래의 높이 (키우기 전)
fn look_tall() -> f32 {
    54.0 + creator::height() + 66.0
}
/// 이만큼 움직여야 끌기로 본다 (px)
const DRAG_START: f32 = 5.0;
/// 두 번 누르기 간격
const DOUBLE_CLICK: Duration = Duration::from_millis(350);

pub struct Windows {
    open: [bool; 8],
    /// 그리는 순서 (뒤 → 앞)
    order: Vec<Kind>,
    /// 옮긴 자리 (없으면 기본 자리)
    pos: [Option<(f32, f32)>; 8],
    pub cursor: (f32, f32),
    drag: Option<Drag>,
    /// 가방 칸마다 든 물건 (같은 물건은 한 칸)
    pub slots: [Option<ItemId>; MAX_SLOTS],
    selected: Option<usize>,
    /// 지난 프레임에 그린 누를 곳 (그린 순서: 뒤에 있을수록 위)
    hots: Vec<(Rect, Hot)>,
    pub commands: Vec<Command>,
    pub menu_requested: bool,
    pub map_requested: bool,
    last_click: Option<(usize, Instant)>,
    /// 물건별 개수 (서버가 알려 준 가방)
    counts: Vec<(ItemId, u32)>,
    /// 내려놓기 확인 창
    ask: Option<Ask>,
    /// 꾸미기 창에서 고르는 중인 외형과 이름 (이름은 고쳤을 때만)
    pub draft: Avatar,
    pub draft_name: Option<String>,
    /// 꾸미기 판의 쪽
    pub look_tab: creator::State,
    pub tab: Tab,
    path: Option<PathBuf>,
    screen: (f32, f32),
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            open: [false; 8],
            order: Kind::ALL.to_vec(),
            pos: [None; 8],
            cursor: (-1.0, -1.0),
            drag: None,
            slots: [None; MAX_SLOTS],
            selected: None,
            hots: Vec::new(),
            commands: Vec::new(),
            menu_requested: false,
            map_requested: false,
            last_click: None,
            counts: Vec::new(),
            ask: None,
            draft: Avatar::default(),
            draft_name: None,
            look_tab: creator::State::default(),
            tab: Tab::Today,
            path: None,
            screen: (1280.0, 720.0),
        }
    }
}

impl Windows {
    /// 이 계정(이 PC의 프로필)의 창 자리와 가방 배치를 읽는다
    pub fn load(profile: &str) -> Self {
        let mut w = Windows {
            path: terrive_platform::os::data_dir().map(|d| d.join(format!("ui_{profile}.txt"))),
            ..Default::default()
        };
        if let Some(text) = w
            .path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
        {
            w.read(&text);
        }
        w
    }

    fn read(&mut self, text: &str) {
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let parts: Vec<&str> = v.split(',').map(str::trim).collect();
            match k.trim() {
                "slot" => {
                    if let [i, item] = parts[..]
                        && let (Ok(i), Ok(item)) = (i.parse::<usize>(), item.parse::<ItemId>())
                        && i < MAX_SLOTS
                        && items::item(item).is_some()
                        && !self.slots.contains(&Some(item))
                    {
                        self.slots[i] = Some(item);
                    }
                }
                "window" => {
                    if let [name, x, y] = parts[..]
                        && let Some(kind) = Kind::ALL.into_iter().find(|k| k.key() == name)
                        && let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>())
                        && x.is_finite()
                        && y.is_finite()
                    {
                        self.pos[kind.i()] = Some((x, y));
                    }
                }
                _ => {}
            }
        }
    }

    fn to_text(&self) -> String {
        let mut out = String::from("# Terrive 창 자리와 가방 칸 배치\n");
        for k in Kind::ALL {
            if let Some((x, y)) = self.pos[k.i()] {
                out += &format!("window={},{x:.0},{y:.0}\n", k.key());
            }
        }
        for (i, s) in self.slots.iter().enumerate() {
            if let Some(item) = s {
                out += &format!("slot={i},{item}\n");
            }
        }
        out
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(path, self.to_text()) {
            eprintln!("[ui] 창 배치 저장 실패: {e}");
        }
    }

    pub fn is_open(&self, k: Kind) -> bool {
        self.open[k.i()]
    }

    /// 열린 창이 하나라도 있는지 (커서를 풀어야 하는지)
    pub fn open_count(&self) -> usize {
        self.open.iter().filter(|o| **o).count()
    }

    pub fn any_open(&self) -> bool {
        self.open.iter().any(|o| *o)
    }

    fn front(&mut self, k: Kind) {
        self.order.retain(|o| *o != k);
        self.order.push(k);
    }

    pub fn toggle(&mut self, k: Kind) {
        if self.is_open(k) {
            self.close(k);
        } else {
            self.open[k.i()] = true;
            self.front(k);
        }
    }

    /// 꾸미기 창을 지금 모습에서 시작해 연다
    pub fn open_look(&mut self, now: Avatar) {
        if !self.is_open(Kind::Look) {
            self.draft = now;
            self.draft_name = None;
            self.open[Kind::Look.i()] = true;
            self.front(Kind::Look);
        }
    }

    pub fn shut(&mut self, k: Kind) {
        self.close(k);
    }

    fn close(&mut self, k: Kind) {
        self.open[k.i()] = false;
        if k.contextual() {
            self.commands.push(Command::Close(k));
        }
        if k == Kind::Bag {
            if matches!(self.drag, Some(Drag::Item { .. })) {
                self.drag = None;
            }
            self.selected = None;
        }
        if matches!(self.drag, Some(Drag::Window { kind, .. }) if kind == k) {
            self.drag = None;
        }
    }

    /// Esc: 맨 앞의 열린 창을 닫는다. 닫은 것이 있으면 true
    pub fn close_top(&mut self) -> bool {
        let top = self.order.iter().rev().copied().find(|k| self.is_open(*k));
        match top {
            Some(k) => {
                self.close(k);
                true
            }
            None => false,
        }
    }

    /// 가게·집 창은 주변 상황(ActionState)에 따라 열고 닫는다
    pub fn sync_context(&mut self, ctx: Context) {
        for (k, on) in [
            (Kind::Shop, matches!(ctx, Context::Shop(_))),
            (Kind::Homes, ctx == Context::Homes),
        ] {
            if on && !self.is_open(k) {
                self.open[k.i()] = true;
                self.front(k);
            } else if !on {
                self.open[k.i()] = false;
            }
        }
    }

    /// 가방 칸을 서버가 알려 준 물건에 맞춘다: 없어진 물건은 칸을 비우고, 새 물건은 빈 칸 맨 앞에
    pub fn sync_slots(&mut self, have: &[(ItemId, u32)]) {
        self.counts = have.to_vec();
        // 묻는 중인 물건이 줄었으면 최대 개수를 맞추고, 없어졌으면 창을 닫는다
        if let Some(ask) = &mut self.ask {
            match have.iter().find(|(i, _)| *i == ask.item) {
                Some((_, n)) => {
                    ask.max = *n;
                    ask.count = ask.count.min(*n).max(1);
                }
                None => self.ask = None,
            }
        }
        for s in &mut self.slots {
            if let Some(item) = s
                && !have.iter().any(|(i, _)| i == item)
            {
                *s = None;
            }
        }
        for (item, _) in have {
            if !self.slots.contains(&Some(*item))
                && let Some(free) = self.slots.iter().position(Option::is_none)
            {
                self.slots[free] = Some(*item);
            }
        }
        if let Some(i) = self.selected
            && self.slots[i].is_none()
        {
            self.selected = None;
        }
    }

    /// 지난번에 그린 n번 칸의 가운데 (화면 찍기에서 마우스를 흉내 낼 때)
    pub fn slot_center(&self, n: usize) -> Option<(f32, f32)> {
        self.hots
            .iter()
            .find(|(_, h)| *h == Hot::Slot(n))
            .map(|(r, _)| (r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    /// n번 칸(0부터)의 물건 (숫자 키로 쓰기)
    pub fn slot_item(&self, n: usize) -> Option<ItemId> {
        self.slots.get(n).copied().flatten()
    }

    fn count_of(&self, item: ItemId) -> u32 {
        self.counts
            .iter()
            .find(|(i, _)| *i == item)
            .map_or(0, |(_, n)| *n)
    }

    /// 내려놓기: Shift면 하나를 바로. 여러 개이거나 귀한 물건이면 몇 개를 내려놓을지 묻는다
    fn request_drop(&mut self, item: ItemId, shift: bool) {
        let have = self.count_of(item).max(1);
        if shift || (have == 1 && !item_art::precious(item)) {
            self.commands.push(Command::Drop { item, count: 1 });
        } else {
            self.ask = Some(Ask {
                item,
                max: have,
                // 귀한 물건은 하나부터, 흔한 물건은 전부부터
                count: if item_art::precious(item) { 1 } else { have },
                typing: true,
            });
        }
    }

    /// 내려놓기 확인 창이 떠 있는지 (키 입력을 이 창이 받는다)
    pub fn asking(&self) -> bool {
        self.ask.is_some()
    }

    fn ask_confirm(&mut self) {
        if let Some(a) = self.ask.take() {
            self.commands.push(Command::Drop {
                item: a.item,
                count: a.count.clamp(1, a.max),
            });
        }
    }

    fn ask_adjust(&mut self, by: i64) {
        if let Some(a) = &mut self.ask {
            a.count = (a.count as i64 + by).clamp(1, a.max as i64) as u32;
            a.typing = false;
        }
    }

    /// 확인 창 키: ←→ (↑↓) 개수, 숫자 입력, Enter 내려놓기, Esc 그만두기
    pub fn ask_key(&mut self, key: terrive_platform::Key) {
        use terrive_platform::Key;
        let digit = [
            Key::Digit0,
            Key::Digit1,
            Key::Digit2,
            Key::Digit3,
            Key::Digit4,
            Key::Digit5,
            Key::Digit6,
            Key::Digit7,
            Key::Digit8,
            Key::Digit9,
        ]
        .iter()
        .position(|k| *k == key);
        match key {
            Key::Enter => self.ask_confirm(),
            Key::Escape => self.ask = None,
            Key::Left | Key::Down | Key::A | Key::S => self.ask_adjust(-1),
            Key::Right | Key::Up | Key::D | Key::W => self.ask_adjust(1),
            Key::Backspace => {
                if let Some(a) = &mut self.ask {
                    a.count = (a.count / 10).max(1);
                    a.typing = false;
                }
            }
            _ => {
                if let (Some(d), Some(a)) = (digit, &mut self.ask) {
                    let next = if a.typing {
                        d as u32
                    } else {
                        a.count * 10 + d as u32
                    };
                    a.count = next.clamp(1, a.max);
                    a.typing = false;
                }
            }
        }
    }

    /// 확인 창 위에서 바퀴: 개수를 바꾼다
    pub fn ask_scroll(&mut self, lines: f32) {
        if lines != 0.0 {
            self.ask_adjust(if lines > 0.0 { 1 } else { -1 });
        }
    }

    fn hot_at(&self, at: (f32, f32)) -> Option<Hot> {
        self.hots
            .iter()
            .rev()
            .find(|(r, _)| r.contains(at))
            .map(|(_, h)| *h)
    }

    /// 마우스가 창·단추 위에 있는지 (바퀴로 시점을 당기지 않게)
    pub fn over_ui(&self) -> bool {
        self.hot_at(self.cursor).is_some()
    }

    /// 창 위에서 굴린 바퀴: 꾸미기 창은 장을 넘긴다
    pub fn scroll(&mut self, lines: f32) {
        if self.hot_at(self.cursor).and_then(|h| h.window()) == Some(Kind::Look) {
            self.look_tab.flip(&self.draft, lines);
        }
    }

    pub fn mouse_move(&mut self, x: f32, y: f32) {
        self.cursor = (x, y);
        let edits = self.hots.iter().filter_map(|(r, h)| match h {
            Hot::Edit(e) => Some((*r, *e)),
            _ => None,
        });
        if let Some(e) = self.look_tab.drag(edits, x) {
            creator::apply(e, &mut self.draft, &mut self.look_tab, |_| false);
        }
        match &mut self.drag {
            Some(Drag::Window { kind, dx, dy }) => {
                let (kind, dx, dy) = (*kind, *dx, *dy);
                self.pos[kind.i()] = Some((x - dx, y - dy));
            }
            Some(Drag::Item { from, moved, .. }) => {
                *moved |= ((x - from.0).powi(2) + (y - from.1).powi(2)).sqrt() > DRAG_START;
            }
            None => {}
        }
    }

    /// 마우스 단추. 창이 받아 썼으면 true (세상으로 넘기지 않는다)
    pub fn mouse_button(&mut self, button: MouseButton, pressed: bool, shift: bool) -> bool {
        let at = self.cursor;
        match (button, pressed) {
            (MouseButton::Left, true) => {
                let Some(hot) = self.hot_at(at) else {
                    return false;
                };
                if let Some(k) = hot.window() {
                    self.front(k);
                }
                match hot {
                    Hot::Title(k) => {
                        let (x, y) = self.position(k);
                        self.drag = Some(Drag::Window {
                            kind: k,
                            dx: at.0 - x,
                            dy: at.1 - y,
                        });
                    }
                    Hot::Close(k) => self.close(k),
                    Hot::Slot(i) => match self.slots[i] {
                        Some(item) => {
                            let double = self
                                .last_click
                                .is_some_and(|(s, t)| s == i && t.elapsed() < DOUBLE_CLICK);
                            if double {
                                self.commands.push(Command::Use(item));
                                self.last_click = None;
                            } else {
                                self.last_click = Some((i, Instant::now()));
                            }
                            self.selected = Some(i);
                            self.drag = Some(Drag::Item {
                                slot: i,
                                item,
                                from: at,
                                moved: false,
                            });
                        }
                        None => self.selected = None,
                    },
                    Hot::Row(k, n) => self.commands.push(Command::Choose(k, n)),
                    Hot::Toggle(k) => self.toggle(k),
                    Hot::Edit(e) => {
                        let counts = &self.counts;
                        let has = |i| counts.iter().any(|(k, _)| *k == i);
                        creator::apply(e, &mut self.draft, &mut self.look_tab, has);
                    }
                    Hot::EditName => self.commands.push(Command::EditName),
                    Hot::SaveLook => self.commands.push(Command::SaveLook(self.draft)),
                    Hot::Tab(t) => self.tab = t,
                    Hot::GiveUp(guide) => self.commands.push(Command::GiveUp(guide)),
                    Hot::Social(op, who) => self.commands.push(Command::Social(op, who)),
                    Hot::Whisper(n) => self.commands.push(Command::Whisper(n)),
                    Hot::WriteNote => self.commands.push(Command::WriteNote),
                    Hot::Menu => self.menu_requested = true,
                    Hot::Map => self.map_requested = true,
                    Hot::UseSelected => {
                        if let Some(item) = self.selected.and_then(|i| self.slots[i]) {
                            self.commands.push(Command::Use(item));
                        }
                    }
                    Hot::DropSelected => {
                        if let Some(item) = self.selected.and_then(|i| self.slots[i]) {
                            self.request_drop(item, shift);
                        }
                    }
                    Hot::Ask(a) => match a {
                        AskHot::Minus => self.ask_adjust(-1),
                        AskHot::Plus => self.ask_adjust(1),
                        AskHot::Set(n) => {
                            if let Some(ask) = &mut self.ask {
                                ask.count = n.clamp(1, ask.max);
                                ask.typing = false;
                            }
                        }
                        AskHot::Confirm => self.ask_confirm(),
                        AskHot::Cancel => self.ask = None,
                    },
                    Hot::Body(_) | Hot::Modal => {}
                }
                true
            }
            (MouseButton::Left, false) if self.look_tab.is_grabbing() => {
                self.look_tab.release();
                true
            }
            (MouseButton::Left, false) => match self.drag.take() {
                Some(Drag::Window { .. }) => {
                    self.save();
                    true
                }
                Some(Drag::Item {
                    slot, item, moved, ..
                }) => {
                    if moved {
                        // 끌기는 두 번 누르기로 치지 않는다
                        self.last_click = None;
                        match self.hot_at(at) {
                            Some(Hot::Slot(j)) if j != slot => {
                                self.slots.swap(slot, j);
                                self.selected = Some(j);
                                self.save();
                            }
                            // 다른 창이나 단추 위: 그대로 둔다
                            Some(_) => {}
                            // 세상 위: 바닥에 내려놓는다
                            None => self.request_drop(item, shift),
                        }
                    }
                    true
                }
                None => false,
            },
            (MouseButton::Right, true) => match self.hot_at(at) {
                Some(Hot::Slot(i)) => {
                    if let Some(item) = self.slots[i] {
                        self.selected = Some(i);
                        self.commands.push(Command::Use(item));
                    }
                    true
                }
                Some(Hot::Row(k, n)) => {
                    self.commands.push(Command::Choose(k, n));
                    true
                }
                Some(_) => true,
                None => false,
            },
            _ => false,
        }
    }

    /// 지금 보일 커서 그림 (cursor.rs의 번호)
    pub fn cursor_look(&self) -> usize {
        if self.drag.is_some() {
            return cursor::GRAB;
        }
        match self.hot_at(self.cursor) {
            Some(Hot::Body(_) | Hot::Modal) | None => cursor::ARROW,
            Some(Hot::Slot(i)) if self.slots[i].is_none() => cursor::ARROW,
            Some(_) => cursor::POINT,
        }
    }

    /// 창 크기 (가방·내 정보는 고정, 목록 창은 줄 수에 따라)
    fn size_of(&self, k: Kind, rows: usize) -> (f32, f32) {
        match k {
            Kind::Bag => (
                bag_width(),
                64.0 + 34.0 + grid_height() + 12.0 + 84.0 + 30.0,
            ),
            Kind::Profile => (330.0, 420.0),
            // 사람들·방명록: rows는 줄 높이의 합 (px)
            Kind::People => (390.0, 64.0 + rows as f32 + 16.0),
            Kind::Notes => (360.0, 64.0 + rows as f32 + 16.0),
            Kind::Journal => (400.0, 64.0 + 36.0 + rows as f32 * 48.0 + 14.0),
            Kind::Look => {
                let k = self.look_scale();
                (LOOK_W * k, 64.0 + look_tall() * k)
            }
            Kind::Shop | Kind::Homes => {
                (360.0, 64.0 + 30.0 + greeting(k) + rows as f32 * 40.0 + 34.0)
            }
        }
    }

    /// 꾸미기 창은 화면 높이에 맞춰 키운다
    fn look_scale(&self) -> f32 {
        let (w, h) = self.screen;
        ((h - 80.0) / look_tall())
            .min(w * 0.48 / LOOK_W)
            .clamp(0.7, 3.0)
    }

    /// 창 왼쪽 위 (옮긴 자리, 없으면 기본 자리). 제목 줄이 화면 안에 남게 맞춘다
    fn position(&self, k: Kind) -> (f32, f32) {
        let (sw, sh) = self.screen;
        let (x, y) = self.pos[k.i()].unwrap_or_else(|| {
            let bag = bag_width();
            match k {
                Kind::Bag => (sw - bag - 20.0, 86.0),
                // 말을 거는 상대가 보이게 화면 옆으로. 가방이 열려 있으면 그 왼쪽
                Kind::Shop | Kind::Homes if self.is_open(Kind::Bag) => {
                    (sw - bag - 20.0 - 360.0 - 14.0, 86.0)
                }
                Kind::Shop | Kind::Homes => (sw - 360.0 - 20.0, 86.0),
                Kind::Profile => (sw * 0.5 - 165.0, 110.0),
                Kind::People => (sw * 0.5 + 180.0, 130.0),
                Kind::Journal => (300.0, 96.0),
                Kind::Look => {
                    let (w, h) = self.size_of(Kind::Look, 0);
                    (sw - w - 24.0, ((sh - h) / 2.0).max(8.0))
                }
                Kind::Notes => (sw * 0.5 - 180.0, 120.0),
            }
        });
        (
            x.clamp(-200.0, sw - 120.0),
            y.clamp(4.0, (sh - 60.0).max(4.0)),
        )
    }

    /// 창틀: 카드 + 머리(그림표·제목) + 닫기 단추. 창 왼쪽 위를 돌려준다
    fn frame(
        &mut self,
        out: &mut Overlay,
        k: Kind,
        (w, h): (f32, f32),
        icon: Icon,
        title: &str,
    ) -> (f32, f32) {
        let (x, y) = self.position(k);
        ui::card(out, x, y, w, h);
        ui::card_header(out, icon, title, x, y, w);
        let close = Rect::new(x + w - 40.0, y + 16.0, 26.0, 26.0);
        let hover = close.contains(self.cursor) && self.drag.is_none();
        ui::close_button(out, close.x + 13.0, close.y + 13.0, hover);
        self.hots.push((Rect::new(x, y, w, h), Hot::Body(k)));
        self.hots
            .push((Rect::new(x, y, w - 48.0, 52.0), Hot::Title(k)));
        self.hots.push((close, Hot::Close(k)));
        (x, y)
    }

    fn hovered(&self, r: Rect) -> bool {
        self.drag.is_none() && r.contains(self.cursor)
    }

    /// 창들과 오른쪽 위 단추를 그린다 (지난 프레임 누를 곳은 지우고 새로 모은다)
    pub fn draw(
        &mut self,
        world: &World,
        zone: ZoneId,
        status: &hud::Status,
        screen: (f32, f32),
        out: &mut Overlay,
    ) {
        self.screen = screen;
        self.hots.clear();
        let wallet = world.resource::<WalletView>();
        self.buttons(world, wallet, out);
        if world
            .try_resource::<crate::minimap::MapState>()
            .is_some_and(|m| m.big)
        {
            return;
        }
        for k in self.order.clone() {
            if !self.is_open(k) {
                continue;
            }
            let layer = out.layer();
            match k {
                Kind::Bag => self.bag(wallet, layer),
                Kind::Profile => self.profile(world, status, wallet, layer),
                Kind::People => self.people(world, zone, layer),
                Kind::Journal => self.journal(world, status, wallet, layer),
                Kind::Shop | Kind::Homes => self.context(world, wallet, layer),
                Kind::Look => self.look(world, wallet, layer),
                Kind::Notes => self.notes(world, layer),
            }
        }
        let top = out.layer();
        self.drag_ghost(wallet, top);
        if self.ask.is_some() {
            let layer = out.layer();
            self.ask_dialog(layer);
        }
    }

    /// 내려놓기 확인 창: 가운데 작은 카드 (나머지 화면은 살짝 어둡게 막는다)
    fn ask_dialog(&mut self, out: &mut Overlay) {
        let Some(ask) = self.ask else { return };
        let (sw, sh) = self.screen;
        out.panels
            .push(Panel::new(0.0, 0.0, sw, sh, [0.0, 0.0, 0.0, 0.35]));
        self.hots.push((Rect::new(0.0, 0.0, sw, sh), Hot::Modal));
        let many = ask.max > 1;
        let (w, h) = (340.0, if many { 238.0 } else { 178.0 });
        let (x, y) = ((sw - w) / 2.0, (sh - h) / 2.0 - 30.0);
        ui::card(out, x, y, w, h);
        let mark = out.icon(
            item_art::icon(ask.item),
            x + 34.0,
            y + 34.0,
            30.0,
            item_art::color(ask.item),
        );
        mark.outline = Some(([0.0, 0.0, 0.0, 0.45], 1.2));
        let name = item_art::name(ask.item);
        ui::label_at(out, name, x + 58.0, y + 26.0, 17.0, ui::CREAM, (0.0, 0.5));
        ui::label_at(
            out,
            if many {
                "몇 개를 바닥에 내려놓을까요?"
            } else {
                "정말 바닥에 내려놓을까요?"
            },
            x + 58.0,
            y + 46.0,
            12.0,
            ui::DIM,
            (0.0, 0.5),
        );
        ui::ornament(out, x + 18.0, y + 66.0, w - 36.0, ui::alpha(ui::GOLD, 0.45));
        let mut cy = y + 82.0;
        if many {
            // [-]  12 / 20  [+]
            let mid = x + w / 2.0;
            for (label, hot, bx) in [
                ("-", AskHot::Minus, mid - 92.0),
                ("+", AskHot::Plus, mid + 60.0),
            ] {
                let r = Rect::new(bx, cy, 32.0, 32.0);
                ui::pill(out, label, r.x, r.y, r.w, r.h, self.hovered(r));
                self.hots.push((r, Hot::Ask(hot)));
            }
            out.panels.push(
                Panel::new(mid - 52.0, cy, 104.0, 32.0, ui::alpha(ui::INK, 0.9))
                    .round(8.0)
                    .border(ui::alpha(ui::GOLD, 0.6), 1.0),
            );
            ui::label_at(
                out,
                ask.count.to_string(),
                mid - 6.0,
                cy + 16.0,
                17.0,
                ui::GOLD,
                (1.0, 0.5),
            );
            ui::label_at(
                out,
                format!("/ {}", ask.max),
                mid,
                cy + 16.0,
                12.0,
                ui::DIM,
                (0.0, 0.5),
            );
            cy += 42.0;
            // 빠른 고르기: 하나 · 절반 · 전부
            let presets = [
                ("하나", 1),
                ("절반", ask.max.div_ceil(2)),
                ("전부", ask.max),
            ];
            for (n, (label, value)) in presets.into_iter().enumerate() {
                let r = Rect::new(x + w / 2.0 - 117.0 + n as f32 * 80.0, cy, 74.0, 26.0);
                let on = ask.count == value;
                ui::pill(out, label, r.x, r.y, r.w, r.h, on || self.hovered(r));
                self.hots.push((r, Hot::Ask(AskHot::Set(value))));
            }
            cy += 36.0;
        }
        let note = if item_art::precious(ask.item) {
            "귀한 물건이에요 · 바닥 물건은 누구나 줍고, 10분 뒤 사라져요"
        } else {
            "바닥 물건은 누구나 주울 수 있고, 10분 뒤 사라져요"
        };
        ui::label_at(out, note, x + w / 2.0, cy + 8.0, 11.0, ui::DIM, (0.5, 0.5));
        let by = y + h - 46.0;
        for (n, (label, hot)) in [("내려놓기", AskHot::Confirm), ("그만두기", AskHot::Cancel)]
            .into_iter()
            .enumerate()
        {
            let r = Rect::new(x + w / 2.0 - 124.0 + n as f32 * 128.0, by, 120.0, 30.0);
            ui::pill(out, label, r.x, r.y, r.w, r.h, self.hovered(r));
            self.hots.push((r, Hot::Ask(hot)));
        }
        ui::label_at(
            out,
            "Enter 내려놓기 · Esc 그만두기",
            x + w / 2.0,
            y + h - 8.0,
            10.0,
            ui::alpha(ui::DIM, 0.8),
            (0.5, 0.5),
        );
    }

    /// 오른쪽 위: 코인과 단추들 (메뉴·지도·가방·수첩·사람들·내 정보)
    fn buttons(&mut self, world: &World, wallet: &WalletView, out: &mut Overlay) {
        use crate::controls::Control;
        let bindings = world
            .try_resource::<crate::input::Input>()
            .map(|i| i.bindings.clone())
            .unwrap_or_default();
        let key = |c: Control| bindings.key(c).name().to_string();
        let (w, _) = self.screen;
        let by = 36.0;
        let mut bx = w - 34.0;
        let map_open = world
            .try_resource::<crate::minimap::MapState>()
            .is_some_and(|m| m.big);
        let list = [
            (Icon::Menu, "Esc".to_string(), Hot::Menu, false),
            (Icon::Map, key(Control::BigMap), Hot::Map, map_open),
            (
                Icon::Bag,
                key(Control::Bag),
                Hot::Toggle(Kind::Bag),
                self.is_open(Kind::Bag),
            ),
            (
                Icon::Book,
                key(Control::Journal),
                Hot::Toggle(Kind::Journal),
                self.is_open(Kind::Journal),
            ),
            (
                Icon::People,
                key(Control::People),
                Hot::Toggle(Kind::People),
                self.is_open(Kind::People),
            ),
            (
                Icon::Person,
                key(Control::Profile),
                Hot::Toggle(Kind::Profile),
                self.is_open(Kind::Profile),
            ),
        ];
        for (icon, k, hot, lit) in list {
            let r = Rect::new(bx - 19.0, by - 19.0, 38.0, 46.0);
            let lit = lit || self.hovered(r);
            ui::icon_button(out, icon, bx, by, 17.0, Some(&k), lit);
            self.hots.push((r, hot));
            bx -= 50.0;
        }
        let coins = if wallet.known {
            format_coins(wallet.coins)
        } else {
            "-".to_string()
        };
        let cw = ui::text_width(&coins, 15.0) + 44.0;
        let cx = bx - cw + 12.0;
        out.panels.push(
            Panel::new(cx, by - 14.0, cw, 28.0, ui::alpha(ui::INK, 0.6))
                .round(14.0)
                .border(ui::alpha(ui::CREAM, 0.18), 1.0),
        );
        out.icon(Icon::Coin, cx + 15.0, by, 17.0, [1.0, 0.8, 0.3, 1.0]);
        ui::label_at(out, coins, cx + cw - 12.0, by, 15.0, ui::CREAM, (1.0, 0.5));
    }

    fn bag(&mut self, wallet: &WalletView, out: &mut Overlay) {
        let size = self.size_of(Kind::Bag, 0);
        let (x, y) = self.frame(out, Kind::Bag, size, Icon::Bag, "가방");
        let (w, h) = size;
        let count = |item: ItemId| {
            wallet
                .items
                .iter()
                .find(|(i, _)| *i == item)
                .map_or(0, |(_, n)| *n)
        };
        // 돈과 칸 수
        let ly = y + 64.0 + 12.0;
        out.icon(Icon::Coin, x + PAD + 9.0, ly, 16.0, [1.0, 0.8, 0.3, 1.0]);
        let coins = if wallet.known {
            format!("{} 코인", format_coins(wallet.coins))
        } else {
            "서버에 접속하면 보여요".to_string()
        };
        ui::label_at(out, coins, x + PAD + 24.0, ly, 14.0, ui::CREAM, (0.0, 0.5));
        let used = self.slots.iter().filter(|s| s.is_some()).count();
        ui::label_at(
            out,
            format!("{used} / {MAX_SLOTS}칸"),
            x + w - PAD,
            ly,
            12.0,
            ui::DIM,
            (1.0, 0.5),
        );

        // 칸
        let gy = y + 64.0 + 34.0;
        let dragging_from = match &self.drag {
            Some(Drag::Item { slot, moved, .. }) if *moved => Some(*slot),
            _ => None,
        };
        let dragging = dragging_from.is_some();
        for i in 0..MAX_SLOTS {
            let (c, r) = (i % COLS, i / COLS);
            let sx = x + PAD + c as f32 * (SLOT + SLOT_GAP);
            let sy = gy + r as f32 * (SLOT + SLOT_GAP);
            let rect = Rect::new(sx, sy, SLOT, SLOT);
            let item = self.slots[i];
            let over = rect.contains(self.cursor);
            let target = dragging && over && dragging_from != Some(i);
            let border = if self.selected == Some(i) && !dragging {
                ui::alpha(ui::GOLD, 0.95)
            } else if target {
                ui::alpha(ui::GOLD, 0.9)
            } else if over && item.is_some() && !dragging {
                ui::alpha(ui::GOLD, 0.55)
            } else {
                ui::alpha(ui::CREAM, 0.12)
            };
            let fill = if target {
                [0.03, 0.025, 0.012, 0.85]
            } else {
                ui::alpha(ui::INK, 0.78)
            };
            out.panels.push(
                Panel::new(sx, sy, SLOT, SLOT, fill)
                    .round(9.0)
                    .border(border, 1.0),
            );
            // 칸 위쪽 옅은 빛 (살짝 볼록해 보이게)
            out.panels.push(
                Panel::new(sx + 3.0, sy + 2.0, SLOT - 6.0, 14.0, [1.0, 1.0, 1.0, 0.025]).round(6.0),
            );
            if i < 9 {
                ui::label_at(
                    out,
                    (i + 1).to_string(),
                    sx + 5.0,
                    sy + 4.0,
                    10.0,
                    ui::alpha(ui::DIM, 0.8),
                    (0.0, 0.0),
                );
            }
            if let Some(item) = item {
                let a = if dragging_from == Some(i) { 0.25 } else { 1.0 };
                let mark = out.icon(
                    item_art::icon(item),
                    sx + SLOT / 2.0,
                    sy + SLOT / 2.0 + 1.0,
                    30.0,
                    ui::alpha(item_art::color(item), a),
                );
                mark.outline = Some(([0.0, 0.0, 0.0, 0.45 * a], 1.2));
                let n = count(item);
                if n > 1 {
                    ui::label_at(
                        out,
                        n.to_string(),
                        sx + SLOT - 5.0,
                        sy + SLOT - 3.0,
                        12.0,
                        ui::alpha(ui::CREAM, a),
                        (1.0, 1.0),
                    );
                }
            }
            self.hots.push((rect, Hot::Slot(i)));
        }

        // 고른 물건 자세히
        let dy = gy + grid_height() + 12.0;
        ui::band(out, x + 12.0, dy, w - 24.0, 78.0, 0.8);
        match self.selected.and_then(|i| self.slots[i]) {
            Some(item) => {
                let mark = out.icon(
                    item_art::icon(item),
                    x + 46.0,
                    dy + 39.0,
                    38.0,
                    item_art::color(item),
                );
                mark.outline = Some(([0.0, 0.0, 0.0, 0.45], 1.2));
                let name = item_art::name(item);
                ui::label_at(out, name, x + 78.0, dy + 20.0, 16.0, ui::CREAM, (0.0, 0.5));
                ui::label_at(
                    out,
                    format!("× {}", count(item)),
                    x + 86.0 + ui::text_width(name, 16.0),
                    dy + 20.0,
                    13.0,
                    ui::GOLD,
                    (0.0, 0.5),
                );
                let mut t = Text::new(
                    item_art::describe(item),
                    Anchor::Screen {
                        x: x + 78.0,
                        y: dy + 34.0,
                    },
                    12.0,
                    ui::DIM,
                );
                t.max_width = Some(w - 78.0 - 150.0);
                out.texts.push(t);
                for (n, (label, hot)) in [("쓰기", Hot::UseSelected), ("버리기", Hot::DropSelected)]
                    .into_iter()
                    .enumerate()
                {
                    let r = Rect::new(x + w - 148.0 + n as f32 * 66.0, dy + 25.0, 60.0, 28.0);
                    ui::pill(out, label, r.x, r.y, r.w, r.h, self.hovered(r));
                    self.hots.push((r, hot));
                }
            }
            None => ui::label_at(
                out,
                "칸을 누르면 자세히 볼 수 있어요",
                x + w / 2.0,
                dy + 39.0,
                13.0,
                ui::DIM,
                (0.5, 0.5),
            ),
        }
        ui::label_at(
            out,
            "우클릭 쓰기 · 끌어서 옮기기 · 창 밖에 놓으면 버리기",
            x + w / 2.0,
            y + h - 17.0,
            11.0,
            ui::alpha(ui::DIM, 0.9),
            (0.5, 0.5),
        );
    }

    fn profile(
        &mut self,
        world: &World,
        status: &hud::Status,
        wallet: &WalletView,
        out: &mut Overlay,
    ) {
        let size = self.size_of(Kind::Profile, 0);
        let (x, y) = self.frame(out, Kind::Profile, size, Icon::Person, "내 정보");
        let (w, _) = size;
        let name = world
            .query2::<LocalPlayer, DisplayName>()
            .map(|(_, _, n)| n.0.clone())
            .next()
            .unwrap_or_default();
        // 얼굴 자리: 둥근 금빛 테
        let (ax, ay) = (x + 62.0, y + 108.0);
        ui::shape(
            out,
            terrive_render::ShapeKind::Dot,
            ax,
            ay,
            34.0,
            ui::alpha(ui::INK, 0.9),
        );
        ui::shape(
            out,
            terrive_render::ShapeKind::Ring(2.0 / 34.0),
            ax,
            ay,
            34.0,
            ui::alpha(ui::GOLD, 0.85),
        );
        out.icon(Icon::Person, ax, ay, 40.0, ui::CREAM);
        ui::label_at(out, &name, x + 112.0, y + 96.0, 20.0, ui::CREAM, (0.0, 0.5));
        out.icon(Icon::Pin, x + 119.0, y + 122.0, 13.0, ui::GOLD);
        ui::label_at(
            out,
            status.place,
            x + 130.0,
            y + 122.0,
            13.0,
            ui::DIM,
            (0.0, 0.5),
        );
        let used = wallet.items.len();
        let best = my_best_race(world, &name);
        let work = status
            .work
            .clone()
            .unwrap_or_else(|| "온라인에서 보여요".into());
        let rows: [(Icon, &str, String); 5] = [
            (
                Icon::Coin,
                "코인",
                if wallet.known {
                    format_coins(wallet.coins)
                } else {
                    "-".into()
                },
            ),
            (Icon::Bag, "가방", format!("{used} / {MAX_SLOTS}칸")),
            (Icon::Office, "오늘 근무", work),
            (
                Icon::Flag,
                "달리기 최고 기록",
                best.unwrap_or_else(|| "아직 없어요".into()),
            ),
            (Icon::Chat, "접속", status.network.to_string()),
        ];
        let mut ry = y + 160.0;
        for (icon, label, value) in rows {
            ui::band(out, x + 12.0, ry, w - 24.0, 30.0, 0.8);
            out.icon(icon, x + 30.0, ry + 15.0, 14.0, ui::GOLD);
            ui::label_at(out, label, x + 44.0, ry + 15.0, 13.0, ui::DIM, (0.0, 0.5));
            let mut t = Text::new(
                value,
                Anchor::Screen {
                    x: x + w - 24.0,
                    y: ry + 15.0,
                },
                13.0,
                ui::CREAM,
            );
            t.pivot = (1.0, 0.5);
            t.shadow = Some(ui::SHADOW);
            t.max_width = Some(w - 170.0);
            out.texts.push(t);
            ry += 34.0;
        }
        // 집 점수 (내 집에 있을 때 받은 가구로)
        let home = world.resource::<crate::home::HomeView>();
        let mine = home.zone.is_some_and(|z| crate::home::is_my_home(world, z));
        ui::band(out, x + 12.0, ry, w - 24.0, 30.0, 0.8);
        out.icon(Icon::Home, x + 30.0, ry + 15.0, 14.0, ui::GOLD);
        ui::label_at(out, "내 집", x + 44.0, ry + 15.0, 13.0, ui::DIM, (0.0, 0.5));
        let text = if mine {
            let s = terrive_shared::home::score(&home.pieces);
            format!("{} · {s}점", terrive_shared::home::grade(s))
        } else {
            "집에 들어가면 점수가 보여요".into()
        };
        ui::label_at(
            out,
            text,
            x + w - 24.0,
            ry + 15.0,
            13.0,
            ui::CREAM,
            (1.0, 0.5),
        );
        let r = Rect::new(x + w / 2.0 - 70.0, ry + 40.0, 140.0, 30.0);
        ui::pill(out, "꾸미기", r.x, r.y, r.w, r.h, self.hovered(r));
        self.hots.push((r, Hot::Toggle(Kind::Look)));
    }

    /// 작은 단추. 누를 곳을 등록하고 오른쪽 끝에서 왼쪽으로 놓는다
    fn small_button(&mut self, out: &mut Overlay, label: &str, right: &mut f32, y: f32, hot: Hot) {
        let bw = ui::text_width(label, 13.0) + 20.0;
        let r = Rect::new(*right - bw, y, bw, 24.0);
        ui::pill(out, label, r.x, r.y, r.w, r.h, self.hovered(r));
        self.hots.push((r, hot));
        *right -= bw + 6.0;
    }

    fn people(&mut self, world: &World, zone: ZoneId, out: &mut Overlay) {
        let me = world
            .query2::<LocalPlayer, Transform>()
            .map(|(_, _, t)| t.position)
            .next();
        let social = world.resource::<SocialView>();
        let mut list: Vec<(String, f32, Option<Pose>, Option<u64>)> = world
            .query2::<Remote, Transform>()
            .filter(|(e, _, _)| world.get::<InZone>(*e).copied().unwrap_or_default().0 == zone)
            .map(|(e, _, t)| {
                let name = world
                    .get::<DisplayName>(e)
                    .map_or("...".to_string(), |n| n.0.clone());
                let d = me.map_or(0.0, |m| horizontal_distance(m, t.position));
                // 주민에게는 친구 신청을 하지 않는다
                let id = world
                    .get::<NetId>(e)
                    .filter(|_| !world.has::<Resident>(e))
                    .map(|n| n.0);
                (name, d, world.get::<Pose>(e).copied(), id)
            })
            .collect();
        list.sort_by(|a, b| a.1.total_cmp(&b.1));
        list.truncate(6);
        // 접속한 친구 먼저, 여덟 명까지
        let mut friends: Vec<(usize, &terrive_shared::protocol::FriendView)> =
            social.friends.iter().enumerate().collect();
        friends.sort_by_key(|(_, f)| f.place == Whereabouts::Offline);
        friends.truncate(8);
        let row = 34.0;
        let head = 26.0;
        let height = head
            + social.asks.len() as f32 * row
            + head
            + friends.len().max(1) as f32 * row
            + head
            + list.len().max(1) as f32 * row;
        let size = self.size_of(Kind::People, height as usize);
        let (x, y) = self.frame(out, Kind::People, size, Icon::People, "사람들");
        let (w, _) = size;
        let title = |out: &mut Overlay, text: String, y: f32| {
            ui::label_at(out, text, x + 22.0, y + 13.0, 12.0, ui::GOLD, (0.0, 0.5));
        };
        let empty = |out: &mut Overlay, text: &str, y: f32| {
            ui::label_at(
                out,
                text,
                x + w / 2.0,
                y + row / 2.0,
                13.0,
                ui::DIM,
                (0.5, 0.5),
            );
        };
        let online = match world
            .try_resource::<crate::net::NetClient>()
            .map(|n| &n.state)
        {
            Some(crate::net::NetState::Connected { .. }) => "온라인".to_string(),
            _ => "오프라인".to_string(),
        };
        let mut ry = y + 62.0;
        title(out, online, ry);
        ry += head;
        for a in &social.asks {
            ui::band(out, x + 12.0, ry, w - 24.0, row - 4.0, 1.0);
            let text = if a.invite {
                format!("{}님의 집 초대", a.name)
            } else {
                format!("{}님의 친구 신청", a.name)
            };
            ui::label_at(out, text, x + 26.0, ry + 15.0, 13.0, ui::CREAM, (0.0, 0.5));
            let mut right = x + w - 20.0;
            self.small_button(
                out,
                "거절",
                &mut right,
                ry + 3.0,
                Hot::Social(SocialOp::Decline, a.account),
            );
            let (label, op) = if a.invite {
                ("놀러 가기", SocialOp::AcceptInvite)
            } else {
                ("수락", SocialOp::AcceptFriend)
            };
            self.small_button(out, label, &mut right, ry + 3.0, Hot::Social(op, a.account));
            ry += row;
        }
        title(
            out,
            format!(
                "친구 {} / {}",
                social.friends.len(),
                terrive_shared::profile::MAX_FRIENDS
            ),
            ry,
        );
        ry += head;
        if friends.is_empty() {
            empty(out, "근처 사람에게 친구 신청을 해 보세요", ry);
            ry += row;
        }
        let at_home = crate::home::is_my_home(world, zone);
        for (n, f) in friends {
            ui::band(out, x + 12.0, ry, w - 24.0, row - 4.0, 0.8);
            let on = f.place != Whereabouts::Offline;
            let color = if on { ui::CREAM } else { ui::DIM };
            ui::label_at(out, &f.name, x + 26.0, ry + 15.0, 14.0, color, (0.0, 0.5));
            let place = match f.place {
                Whereabouts::Offline => "접속 안 함",
                Whereabouts::Outside => "바깥",
                Whereabouts::Office => "회사",
                Whereabouts::OwnHome => "자기 집",
                Whereabouts::OtherHome => "놀러 감",
            };
            ui::label_at(
                out,
                place,
                x + 34.0 + ui::text_width(&f.name, 14.0),
                ry + 15.0,
                11.0,
                ui::DIM,
                (0.0, 0.5),
            );
            let mut right = x + w - 20.0;
            self.small_button(
                out,
                "삭제",
                &mut right,
                ry + 3.0,
                Hot::Social(SocialOp::Unfriend, f.account),
            );
            if on {
                self.small_button(out, "귓속말", &mut right, ry + 3.0, Hot::Whisper(n));
                if at_home {
                    self.small_button(
                        out,
                        "초대",
                        &mut right,
                        ry + 3.0,
                        Hot::Social(SocialOp::Invite, f.account),
                    );
                }
            }
            ry += row;
        }
        title(out, format!("이 근처 {}명", list.len()), ry);
        ry += head;
        if list.is_empty() {
            empty(out, "근처에 아무도 없어요", ry);
        }
        for (name, d, pose, id) in list {
            ui::band(out, x + 12.0, ry, w - 24.0, row - 4.0, 0.8);
            ui::label_at(out, &name, x + 26.0, ry + 15.0, 14.0, ui::CREAM, (0.0, 0.5));
            let doing = match pose {
                Some(Pose::Wave) => " · 손 흔드는 중",
                Some(Pose::Clap) => " · 박수 치는 중",
                Some(Pose::Dance) => " · 춤추는 중",
                Some(Pose::Sit | Pose::SitGround) => " · 앉아 있어요",
                Some(Pose::Fish) => " · 낚시 중",
                Some(Pose::Lie) => " · 쉬는 중",
                _ => "",
            };
            ui::label_at(
                out,
                format!("{d:.0}m{doing}"),
                x + 34.0 + ui::text_width(&name, 14.0),
                ry + 15.0,
                11.0,
                ui::DIM,
                (0.0, 0.5),
            );
            let mut right = x + w - 20.0;
            let friend = social.friends.iter().any(|f| f.name == name);
            if let Some(id) = id.filter(|_| !friend) {
                self.small_button(
                    out,
                    "친구 신청",
                    &mut right,
                    ry + 3.0,
                    Hot::Social(SocialOp::AskFriend, id),
                );
            }
            ry += row;
        }
    }

    /// 꾸미기 창: 이름과 외형. 고르는 대로 내 캐릭터에 바로 보인다
    fn look(&mut self, world: &World, wallet: &WalletView, out: &mut Overlay) {
        let size = self.size_of(Kind::Look, 0);
        let (x, y) = self.frame(out, Kind::Look, size, Icon::Person, "꾸미기");
        // 안쪽은 정한 크기로 그린 다음 통째로 키운다
        let (k, w, at) = (self.look_scale(), LOOK_W, (x, y + 64.0));
        let cursor = if self.drag.is_none() {
            ((self.cursor.0 - at.0) / k, (self.cursor.1 - at.1) / k)
        } else {
            (-1.0, -1.0)
        };
        let mut all = Overlay::default();
        let mut hots: Vec<(Rect, Hot)> = Vec::new();
        let name = self.draft_name.clone().unwrap_or_else(|| {
            world
                .query2::<LocalPlayer, DisplayName>()
                .map(|(_, _, n)| n.0.clone())
                .next()
                .unwrap_or_default()
        });
        let r = Rect::new(w - 16.0 - 190.0, 0.0, 190.0, 42.0);
        let genders = creator::genders(&mut all, &self.draft, cursor, r);
        hots.extend(genders.map(|(r, e)| (r, Hot::Edit(e))));
        let r = Rect::new(16.0, 0.0, w - 32.0 - 198.0, 42.0);
        let hover = r.contains(cursor);
        all.panels.push(
            Panel::new(r.x, r.y, r.w, r.h, ui::alpha(ui::INK, 0.85))
                .round(8.0)
                .border(ui::alpha(ui::GOLD, if hover { 0.9 } else { 0.45 }), 1.0),
        );
        ui::label_at(&mut all, "이름", 30.0, 21.0, 14.5, ui::DIM, (0.0, 0.5));
        ui::label_at(&mut all, name, 78.0, 21.0, 17.0, ui::CREAM, (0.0, 0.5));
        let ask = "눌러서 고치기";
        ui::label_at(
            &mut all,
            ask,
            r.x + r.w - 12.0,
            21.0,
            13.0,
            ui::DIM,
            (1.0, 0.5),
        );
        hots.push((r, Hot::EditName));

        let has = |i: ItemId| wallet.items.iter().any(|(k, _)| *k == i);
        let edits = creator::draw(
            &mut all,
            &self.draft,
            &self.look_tab,
            has,
            cursor,
            (16.0, 54.0),
            creator::WIDTH,
        );
        hots.extend(edits.into_iter().map(|(r, e)| (r, Hot::Edit(e))));
        let ry = 54.0 + creator::height();
        ui::label_at(
            &mut all,
            creator::hint(&self.draft, has)
                .unwrap_or("오른쪽 버튼을 누른 채 끌면 돌려 볼 수 있어요"),
            w / 2.0,
            ry + 8.0,
            12.5,
            ui::DIM,
            (0.5, 0.5),
        );
        let first = world.resource::<MeView>().progress.guide == Guide::Look;
        let r = Rect::new(w / 2.0 - 110.0, ry + 20.0, 220.0, 38.0);
        let label = if first {
            "이대로 시작"
        } else {
            "이대로 하기"
        };
        ui::pill(&mut all, label, r.x, r.y, r.w, r.h, r.contains(cursor));
        hots.push((r, Hot::SaveLook));
        ui::place(out, all, k, at);
        self.hots.extend(hots.into_iter().map(|(r, h)| {
            let r = Rect::new(at.0 + r.x * k, at.1 + r.y * k, r.w * k, r.h * k);
            (r, h)
        }));
    }

    /// 방명록: 지금 있는 집에 손님들이 남긴 글
    fn notes(&mut self, world: &World, out: &mut Overlay) {
        let home = world.resource::<crate::home::HomeView>();
        let zone = crate::systems::current_zone(world);
        let notes = world
            .resource::<SocialView>()
            .notes
            .as_ref()
            .filter(|(z, _)| *z == zone)
            .map(|(_, n)| n.clone())
            .unwrap_or_default();
        let mine = crate::home::is_my_home(world, zone);
        let row = 48.0;
        let rows = 30.0 + notes.len().max(1) as f32 * row + 40.0;
        let size = self.size_of(Kind::Notes, rows as usize);
        let title = if home.owner.is_empty() {
            "방명록".to_string()
        } else {
            format!("{}님 집 방명록", home.owner)
        };
        let (x, y) = self.frame(out, Kind::Notes, size, Icon::Book, &title);
        let (w, h) = size;
        let score = terrive_shared::home::score(&home.pieces);
        ui::label_at(
            out,
            format!(
                "꾸미기 점수 {score}점 · {}",
                terrive_shared::home::grade(score)
            ),
            x + 22.0,
            y + 76.0,
            13.0,
            ui::GOLD,
            (0.0, 0.5),
        );
        let mut ry = y + 94.0;
        if notes.is_empty() {
            ui::label_at(
                out,
                "아직 아무도 글을 남기지 않았어요",
                x + w / 2.0,
                ry + 22.0,
                13.0,
                ui::DIM,
                (0.5, 0.5),
            );
        }
        for (name, text) in &notes {
            ui::band(out, x + 12.0, ry, w - 24.0, 44.0, 0.8);
            ui::label_at(out, name, x + 26.0, ry + 12.0, 12.0, ui::GOLD, (0.0, 0.5));
            let mut t = Text::new(
                text.clone(),
                Anchor::Screen {
                    x: x + 26.0,
                    y: ry + 21.0,
                },
                12.0,
                ui::CREAM,
            );
            t.max_width = Some(w - 52.0);
            out.texts.push(t);
            ry += row;
        }
        if mine {
            ui::label_at(
                out,
                "친구를 초대하면 글을 남겨 줄 거예요",
                x + w / 2.0,
                y + h - 26.0,
                12.0,
                ui::DIM,
                (0.5, 0.5),
            );
        } else {
            let r = Rect::new(x + w / 2.0 - 70.0, y + h - 44.0, 140.0, 30.0);
            ui::pill(out, "글 남기기", r.x, r.y, r.w, r.h, self.hovered(r));
            self.hots.push((r, Hot::WriteNote));
        }
    }

    fn journal(
        &mut self,
        world: &World,
        status: &hud::Status,
        wallet: &WalletView,
        out: &mut Overlay,
    ) {
        let me = &world.resource::<MeView>().progress;
        let season = Season::of(status.day);
        let mut give_up: Vec<(usize, bool)> = Vec::new();
        let rows = match self.tab {
            Tab::Today => {
                let mut rows = Vec::new();
                if me.guide != Guide::Done {
                    let (head, detail) = me.guide.text();
                    give_up.push((rows.len(), true));
                    rows.push((Icon::Compass, format!("처음 안내: {head}"), detail.into()));
                }
                match me.favour {
                    Some(f) => {
                        give_up.push((rows.len(), false));
                        rows.push((
                            Icon::Hand,
                            f.text(),
                            format!("부탁 · 사례 {}코인", format_coins(f.reward)),
                        ));
                    }
                    None => rows.push((
                        Icon::Hand,
                        "받은 부탁이 없어요".into(),
                        "주민에게 F로 말을 걸면 부탁을 해요".into(),
                    )),
                }
                for (i, task) in daily::tasks_of(me.daily.day).into_iter().enumerate() {
                    let done = me.daily.done(i);
                    rows.push((
                        if done { Icon::Flag } else { Icon::Clock },
                        task.text().into(),
                        if done {
                            "완료!".into()
                        } else {
                            format!(
                                "{} / {} · {}코인",
                                me.daily.progress[i],
                                task.goal(),
                                daily::TASK_REWARD
                            )
                        },
                    ));
                }
                rows.push((
                    Icon::Sun,
                    format!("연속 {}일", me.daily.streak),
                    format!(
                        "셋을 다 하면 {}코인 더, 날마다 이어 하면 점점 늘어요 · 자정에 새로",
                        daily::ALL_REWARD
                    ),
                ));
                rows
            }
            Tab::Collection => {
                let kinds = me.collection.iter().filter(|n| **n > 0).count();
                let next = daily::MILESTONES.iter().find(|(n, _)| *n > kinds);
                vec![(
                    Icon::Book,
                    format!("{kinds} / {} 종류", daily::COLLECTION.len()),
                    match next {
                        Some((n, coins)) => {
                            format!("{n}종류를 모으면 {}코인", format_coins(*coins))
                        }
                        None => "모두 모았어요!".into(),
                    },
                )]
            }
            Tab::Residents => people::ALL
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let hearts = people::hearts(me.affinity[i]);
                    let (_, doing) = people::plan(i, status.hour);
                    (
                        Icon::Person,
                        format!("{} · {}", r.name, r.job),
                        format!("친한 정도 {hearts} / {} · 지금 {doing}", people::MAX_HEARTS),
                    )
                })
                .collect(),
            Tab::Help => self.help_rows(world, status, wallet),
        };
        // 도감은 줄 대신 칸으로
        let cells = if self.tab == Tab::Collection {
            daily::COLLECTION.len()
        } else {
            0
        };
        let size = self.size_of(Kind::Journal, rows.len() + cells.div_ceil(4) * 2);
        let (x, y) = self.frame(out, Kind::Journal, size, Icon::Book, "수첩");
        let (w, _) = size;
        let tw = (w - 28.0) / Tab::ALL.len() as f32;
        for (n, (tab, label)) in Tab::ALL.into_iter().enumerate() {
            let r = Rect::new(x + 14.0 + n as f32 * tw, y + 62.0, tw - 6.0, 26.0);
            let on = self.tab == tab || self.hovered(r);
            ui::pill(out, label, r.x, r.y, r.w, r.h, on);
            self.hots.push((r, Hot::Tab(tab)));
        }
        let mut ry = y + 98.0;
        for (n, (icon, title, detail)) in rows.into_iter().enumerate() {
            ui::band(out, x + 12.0, ry, w - 24.0, 44.0, 0.75);
            out.icon(icon, x + 32.0, ry + 22.0, 20.0, ui::GOLD);
            ui::label_at(out, title, x + 52.0, ry + 13.0, 14.0, ui::CREAM, (0.0, 0.5));
            let stop = give_up.iter().find(|(i, _)| *i == n).map(|(_, g)| *g);
            let mut t = Text::new(
                detail,
                Anchor::Screen {
                    x: x + 52.0,
                    y: ry + 22.0,
                },
                11.5,
                ui::DIM,
            );
            t.max_width = Some(w - if stop.is_some() { 160.0 } else { 76.0 });
            out.texts.push(t);
            if let Some(guide) = stop {
                let mut right = x + w - 20.0;
                let label = if guide {
                    "건너뛰기"
                } else {
                    "그만두기"
                };
                self.small_button(out, label, &mut right, ry + 16.0, Hot::GiveUp(guide));
            }
            ry += 48.0;
        }
        let cw = (w - 28.0) / 4.0;
        for (n, item) in daily::COLLECTION.iter().take(cells).enumerate() {
            let (cx, cy) = (x + 14.0 + (n % 4) as f32 * cw, ry + (n / 4) as f32 * 96.0);
            let got = me.collection[n];
            out.panels.push(
                Panel::new(cx, cy, cw - 6.0, 90.0, ui::alpha(ui::INK, 0.7))
                    .round(9.0)
                    .border(ui::alpha(ui::GOLD, if got > 0 { 0.6 } else { 0.12 }), 1.0),
            );
            let mid = cx + cw / 2.0 - 3.0;
            let color = if got > 0 {
                item_art::color(*item)
            } else {
                ui::alpha(ui::DIM, 0.35)
            };
            out.icon(item_art::icon(*item), mid, cy + 32.0, 30.0, color);
            let name = if got > 0 {
                item_art::name(*item)
            } else {
                "???"
            };
            ui::label_at(out, name, mid, cy + 60.0, 12.0, ui::CREAM, (0.5, 0.5));
            // 못 잡은 계절 물고기는 언제 나오는지만 알려 준다
            let only = Season::ALL.into_iter().find(|s| s.fish() == *item);
            let hint = match (got, only) {
                (0, Some(s)) if s == season => "지금 잡혀요".to_string(),
                (0, Some(s)) => format!("{}에 잡혀요", s.name()),
                (0, None) => String::new(),
                (n, _) => format!("{n}번"),
            };
            ui::label_at(out, hint, mid, cy + 77.0, 11.0, ui::DIM, (0.5, 0.5));
        }
    }

    /// 수첩의 도움말 쪽: 마을에서 할 수 있는 일
    fn help_rows(
        &self,
        world: &World,
        status: &hud::Status,
        wallet: &WalletView,
    ) -> Vec<(Icon, String, String)> {
        let minutes = (status.hour.fract() * 60.0) as u32;
        let mut rows: Vec<(Icon, String, String)> = vec![(
            Icon::Clock,
            format!(
                "{}일차 {:02}:{:02}",
                status.day + 1,
                status.hour as u32,
                minutes
            ),
            format!("날씨 {}", status.weather),
        )];
        rows.push((
            Icon::Office,
            "회사 근무".into(),
            status
                .work
                .clone()
                .unwrap_or_else(|| "9:00~18:00 · 회사 책상에 앉으면 일해요".into()),
        ));
        for line in &status.play {
            let (head, rest) = line.split_once(" · ").unwrap_or((line.as_str(), ""));
            rows.push((Icon::Sun, head.to_string(), rest.to_string()));
        }
        let has_rod = wallet.items.iter().any(|(i, _)| *i == items::FISHING_ROD);
        rows.push((
            Icon::Fish,
            "낚시".into(),
            if has_rod {
                "연못가에서 F로 드리우고, 찌가 들어가면 F".into()
            } else {
                "낚시터 매점에서 낚싯대를 사요".into()
            },
        ));
        rows.push((
            Icon::Leaf,
            "텃밭".into(),
            "씨앗 가게에서 씨앗 → 내 집 화분에 심고 물 주기".into(),
        ));
        let name = world
            .query2::<LocalPlayer, DisplayName>()
            .map(|(_, _, n)| n.0.clone())
            .next()
            .unwrap_or_default();
        rows.push((
            Icon::Flag,
            "달리기 경주".into(),
            match my_best_race(world, &name) {
                Some(b) => format!("내 최고 기록 {b} · 공원 출발 깃발에서 F"),
                None => "공원 출발 깃발에서 F로 출발".into(),
            },
        ));
        rows.push((
            Icon::Hand,
            "나눠 주기".into(),
            "가방에서 물건을 끌어 바닥에 놓으면 누구나 주울 수 있어요".into(),
        ));
        rows
    }

    /// 가게·집 창: 줄을 누르거나 숫자 키로 고른다
    fn context(&mut self, world: &World, wallet: &WalletView, out: &mut Overlay) {
        let ctx = world.resource::<ActionState>().window;
        let (kind, icon, title, rows, hint): (Kind, Icon, String, Vec<(String, String)>, &str) =
            match ctx {
                Context::Shop(i) => {
                    let Some(shop) = world.resource::<SharedMap>().shop(i) else {
                        return;
                    };
                    let rows = (0..shop.rows())
                        .filter_map(|n| shop.row(n))
                        .map(|(item, price, buying)| {
                            let name = item_art::name(item);
                            let have = wallet
                                .items
                                .iter()
                                .find(|(i, _)| *i == item)
                                .map_or(0, |(_, c)| *c);
                            let verb = if buying { "사기" } else { "팔기" };
                            (
                                format!("{verb} {name}"),
                                format!("{} 코인 · 가진 것 {have}", format_coins(price)),
                            )
                        })
                        .collect();
                    (
                        Kind::Shop,
                        Icon::Shop,
                        format!("{} · 점원 {}", shop.name, shop.keeper.name),
                        rows,
                        "누르거나 숫자 키로 사고팔기 · 멀어지면 닫혀요",
                    )
                }
                Context::Homes => {
                    let mut rows = vec![("내 집".to_string(), String::new())];
                    let neighbors = &world.resource::<crate::home::HomeView>().neighbors;
                    rows.extend(
                        neighbors
                            .iter()
                            .take(8)
                            .map(|(_, name)| (format!("{name}님의 집"), "놀러 가기".into())),
                    );
                    (
                        Kind::Homes,
                        Icon::Home,
                        "집".to_string(),
                        rows,
                        if neighbors.is_empty() {
                            "지금 집에 있는 이웃이 없어요"
                        } else {
                            "누르거나 숫자 키로 고르기"
                        },
                    )
                }
                Context::None => return,
            };
        let size = self.size_of(kind, rows.len());
        let (x, y) = self.frame(out, kind, size, icon, &title);
        let (w, h) = size;
        if kind == Kind::Shop {
            if let Context::Shop(i) = ctx
                && let Some(shop) = world.resource::<SharedMap>().shop(i)
            {
                let says = format!("“{}”", shop.keeper.hello);
                ui::label_at(out, says, x + 18.0, y + 72.0, 13.0, ui::CREAM, (0.0, 0.5));
            }
            let y = y + greeting(kind);
            out.icon(Icon::Coin, x + 26.0, y + 76.0, 14.0, [1.0, 0.8, 0.3, 1.0]);
            let coins = if wallet.known {
                format!("가진 돈 {} 코인", format_coins(wallet.coins))
            } else {
                "서버에 접속하면 살 수 있어요".to_string()
            };
            ui::label_at(out, coins, x + 40.0, y + 76.0, 12.0, ui::DIM, (0.0, 0.5));
        }
        let row_h = 40.0;
        for (n, (main, side)) in rows.iter().enumerate() {
            let ry = y + 94.0 + greeting(kind) + n as f32 * row_h;
            let r = Rect::new(x + 14.0, ry + 3.0, w - 28.0, row_h - 6.0);
            let hover = self.hovered(r);
            if hover {
                out.panels.push(
                    Panel::new(r.x, r.y, r.w, r.h, ui::alpha(ui::GOLD, 0.1))
                        .round(8.0)
                        .border(ui::alpha(ui::GOLD, 0.7), 1.0),
                );
            } else {
                ui::band(out, r.x, r.y, r.w, r.h, 0.8);
            }
            ui::keycap(
                out,
                &(n + 1).to_string(),
                x + 22.0,
                ry + row_h / 2.0 - 9.0,
                12.0,
            );
            ui::label_at(
                out,
                main,
                x + 52.0,
                ry + row_h / 2.0,
                15.0,
                if hover { ui::GOLD } else { ui::CREAM },
                (0.0, 0.5),
            );
            if !side.is_empty() {
                ui::label_at(
                    out,
                    side,
                    x + w - 24.0,
                    ry + row_h / 2.0,
                    12.0,
                    ui::GOLD,
                    (1.0, 0.5),
                );
            }
            self.hots.push((r, Hot::Row(kind, n)));
        }
        ui::label_at(
            out,
            hint,
            x + w / 2.0,
            y + h - 18.0,
            12.0,
            ui::DIM,
            (0.5, 0.5),
        );
    }

    /// 끄는 물건 (커서를 따라)과, 세상 위일 때 "놓으면 버리기" 안내. 칸 위에 멈추면 물건 이름
    fn drag_ghost(&mut self, wallet: &WalletView, out: &mut Overlay) {
        let (cx, cy) = self.cursor;
        match &self.drag {
            Some(Drag::Item { item, moved, .. }) if *moved => {
                let item = *item;
                let mark = out.icon(
                    item_art::icon(item),
                    cx,
                    cy,
                    38.0,
                    ui::alpha(item_art::color(item), 0.95),
                );
                mark.outline = Some(([0.0, 0.0, 0.0, 0.55], 1.5));
                if self.hot_at(self.cursor).is_none() {
                    let text = "놓으면 바닥에 내려놓기 · Shift 하나만";
                    let tw = ui::text_width(text, 12.0) + 44.0;
                    out.panels.push(
                        Panel::new(cx + 18.0, cy + 18.0, tw, 26.0, ui::alpha(ui::INK, 0.88))
                            .round(13.0)
                            .border(ui::alpha(ui::GOLD, 0.6), 1.0),
                    );
                    out.icon(Icon::Drop, cx + 33.0, cy + 31.0, 13.0, ui::GOLD);
                    ui::label_at(out, text, cx + 44.0, cy + 31.0, 12.0, ui::CREAM, (0.0, 0.5));
                }
            }
            None => {
                // 칸 위에 멈춘 물건의 이름표
                if let Some(Hot::Slot(i)) = self.hot_at(self.cursor)
                    && let Some(item) = self.slots[i]
                {
                    let n = wallet
                        .items
                        .iter()
                        .find(|(it, _)| *it == item)
                        .map_or(0, |(_, c)| *c);
                    let text = format!("{} × {n}", item_art::name(item));
                    let tw = ui::text_width(&text, 13.0) + 22.0;
                    let (sw, _) = self.screen;
                    let tx = (cx + 16.0).min(sw - tw - 4.0);
                    out.panels.push(
                        Panel::new(tx, cy + 18.0, tw, 26.0, ui::alpha(ui::INK, 0.92))
                            .round(8.0)
                            .border(ui::alpha(ui::GOLD, 0.5), 1.0),
                    );
                    ui::label_at(out, text, tx + 11.0, cy + 31.0, 13.0, ui::CREAM, (0.0, 0.5));
                }
            }
            _ => {}
        }
    }
}

/// 점원의 인사말이 차지하는 높이
fn greeting(k: Kind) -> f32 {
    if k == Kind::Shop { 28.0 } else { 0.0 }
}

fn bag_width() -> f32 {
    PAD * 2.0 + COLS as f32 * SLOT + (COLS - 1) as f32 * SLOT_GAP
}

fn grid_height() -> f32 {
    let rows = MAX_SLOTS.div_ceil(COLS);
    rows as f32 * SLOT + (rows - 1) as f32 * SLOT_GAP
}

/// 순위표에 있는 내 기록 ("1:02.50")
fn my_best_race(world: &World, name: &str) -> Option<String> {
    let board = &world.try_resource::<crate::race::RaceView>()?.board;
    let ms = board.iter().find(|(n, _)| n == name)?.1;
    Some(format!(
        "{}:{:02}.{:02}",
        ms / 60_000,
        ms / 1000 % 60,
        ms / 10 % 100
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bag_open() -> Windows {
        let mut w = Windows::default();
        w.toggle(Kind::Bag);
        w.sync_slots(&[(items::COFFEE, 2), (items::COOKIE, 1)]);
        // 그린 것처럼 누를 곳을 채운다
        let (x, y) = w.position(Kind::Bag);
        let size = w.size_of(Kind::Bag, 0);
        w.hots
            .push((Rect::new(x, y, size.0, size.1), Hot::Body(Kind::Bag)));
        for i in 0..MAX_SLOTS {
            let (c, r) = (i % COLS, i / COLS);
            let sx = x + PAD + c as f32 * (SLOT + SLOT_GAP);
            let sy = y + 98.0 + r as f32 * (SLOT + SLOT_GAP);
            w.hots.push((Rect::new(sx, sy, SLOT, SLOT), Hot::Slot(i)));
        }
        w
    }

    fn slot_center(w: &Windows, i: usize) -> (f32, f32) {
        w.hots
            .iter()
            .find(|(_, h)| *h == Hot::Slot(i))
            .map(|(r, _)| (r.x + r.w / 2.0, r.y + r.h / 2.0))
            .unwrap()
    }

    fn drag(w: &mut Windows, from: (f32, f32), to: (f32, f32), shift: bool) {
        w.mouse_move(from.0, from.1);
        assert!(w.mouse_button(MouseButton::Left, true, shift));
        w.mouse_move((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        w.mouse_move(to.0, to.1);
        w.mouse_button(MouseButton::Left, false, shift);
    }

    #[test]
    fn new_items_fill_the_first_free_slots_and_gone_items_leave() {
        let mut w = bag_open();
        assert_eq!(w.slots[0], Some(items::COFFEE));
        assert_eq!(w.slots[1], Some(items::COOKIE));
        w.sync_slots(&[(items::COOKIE, 1)]);
        assert_eq!(w.slots[0], None);
        w.sync_slots(&[(items::COOKIE, 1), (items::TOMATO, 3)]);
        assert_eq!(w.slots[0], Some(items::TOMATO), "빈 칸 맨 앞");
    }

    #[test]
    fn dragging_swaps_slots_and_dropping_outside_puts_it_on_the_ground() {
        let mut w = bag_open();
        let (a, far) = (slot_center(&w, 0), slot_center(&w, 7));
        drag(&mut w, a, far, false);
        assert_eq!(w.slots[7], Some(items::COFFEE));
        assert_eq!(w.slots[0], None);
        assert!(w.commands.is_empty());

        // 창 밖으로 끌면 바닥에 내려놓기 (Shift면 하나만)
        let from = slot_center(&w, 7);
        drag(&mut w, from, (5.0, 600.0), true);
        assert_eq!(
            w.commands,
            vec![Command::Drop {
                item: items::COFFEE,
                count: 1
            }]
        );
        // Shift 없이 놓으면 몇 개를 내려놓을지 묻는다 (커피 2개: 처음엔 전부)
        w.commands.clear();
        drag(&mut w, from, (5.0, 600.0), false);
        assert!(w.asking() && w.commands.is_empty());
        w.ask_key(terrive_platform::Key::Left);
        w.ask_key(terrive_platform::Key::Enter);
        assert_eq!(
            w.commands,
            vec![Command::Drop {
                item: items::COFFEE,
                count: 1
            }]
        );
        assert!(!w.asking());
        // 창 안의 빈 곳에 놓으면 아무 일도 없다
        w.commands.clear();
        w.last_click = None;
        let body = w.hots[0].0;
        drag(&mut w, from, (body.x + 4.0, body.y + 4.0), false);
        assert!(w.commands.is_empty());
        assert_eq!(w.slots[7], Some(items::COFFEE));
    }

    #[test]
    fn right_click_uses_and_clicks_on_the_world_pass_through() {
        let mut w = bag_open();
        let c = slot_center(&w, 1);
        w.mouse_move(c.0, c.1);
        assert!(w.mouse_button(MouseButton::Right, true, false));
        assert_eq!(w.commands, vec![Command::Use(items::COOKIE)]);
        w.mouse_move(3.0, 700.0);
        assert!(!w.mouse_button(MouseButton::Left, true, false));
        assert!(!w.mouse_button(MouseButton::Right, true, false));
    }

    #[test]
    fn layout_is_saved_and_read_back() {
        let mut w = bag_open();
        w.slots.swap(0, 5);
        w.pos[Kind::People.i()] = Some((120.0, 64.0));
        let mut back = Windows::default();
        back.read(&w.to_text());
        assert_eq!(back.slots, w.slots);
        assert_eq!(back.pos[Kind::People.i()], Some((120.0, 64.0)));
        // 망가진 줄은 건너뛴다
        back.read("slot=99,1\nslot=x\nwindow=bag,nan,3\n");
        assert_eq!(back.slots, w.slots);
    }

    #[test]
    fn esc_closes_the_front_window_first() {
        let mut w = Windows::default();
        w.toggle(Kind::Bag);
        w.toggle(Kind::Journal);
        assert!(w.close_top());
        assert!(w.is_open(Kind::Bag) && !w.is_open(Kind::Journal));
        assert!(w.close_top());
        assert!(!w.any_open());
        assert!(!w.close_top());
    }

    #[test]
    fn asking_how_many_to_drop() {
        let mut w = bag_open();
        w.sync_slots(&[
            (items::COOKIE, 12),
            (items::GOLDEN_CARP, 1),
            (items::COFFEE, 1),
        ]);
        // 흔한 물건 하나는 묻지 않는다
        w.request_drop(items::COFFEE, false);
        assert_eq!(
            w.commands.pop(),
            Some(Command::Drop {
                item: items::COFFEE,
                count: 1
            })
        );
        // 귀한 물건은 하나여도 묻는다
        w.request_drop(items::GOLDEN_CARP, false);
        assert!(w.asking());
        w.ask_key(terrive_platform::Key::Escape);
        assert!(!w.asking() && w.commands.is_empty());
        // 숫자로 입력: 12개 중 7개, 넘치면 최대
        w.request_drop(items::COOKIE, false);
        w.ask_key(terrive_platform::Key::Digit7);
        w.ask_key(terrive_platform::Key::Enter);
        assert_eq!(
            w.commands.pop(),
            Some(Command::Drop {
                item: items::COOKIE,
                count: 7
            })
        );
        w.request_drop(items::COOKIE, false);
        w.ask_key(terrive_platform::Key::Digit9);
        w.ask_key(terrive_platform::Key::Digit9);
        w.ask_key(terrive_platform::Key::Enter);
        assert_eq!(
            w.commands.pop(),
            Some(Command::Drop {
                item: items::COOKIE,
                count: 12
            })
        );
        // 묻는 동안 다 써 버리면 창이 닫힌다
        w.request_drop(items::COOKIE, false);
        w.sync_slots(&[(items::GOLDEN_CARP, 1)]);
        assert!(!w.asking());
    }
}
