//! 메인 화면: 첫 화면 → 캐릭터 고르기 → (새 캐릭터 만들기) → 접속.
//!
//! 캐릭터 한 명은 이 PC에 보관한 계정 열쇠 하나다 (identity.rs). 지갑·집·친구가 저마다 따로다.
//! 화면 속 인물은 진짜 엔티티라 게임과 같은 애니메이션으로 서 있고, 고르면 걸어 나온다.

use std::time::Instant;

use terrive_core::ecs::{Entity, World};
use terrive_math::Vec3;
use terrive_platform::{Event, Key, MouseButton};
use terrive_render::{Camera, Icon, Overlay, Panel, ShapeKind};
use terrive_shared::avatar::Avatar;
use terrive_shared::components::{InZone, Motion, Pose, Transform};
use terrive_shared::map::OUTDOOR;
use terrive_shared::people;
use terrive_shared::protocol::{MAX_NAME_CHARS, clean_text};

use crate::components::{CharacterLook, WalkAnim};
use crate::creator::{self, Edit};
use crate::identity::{self, Card, Slot};
use crate::ui;
use crate::windows::Rect;

/// 한 PC에 둘 수 있는 캐릭터 수
pub const MAX_CHARACTERS: usize = 6;
/// 고른 캐릭터가 서는 곳 (광장에서 회사로 가는 길, +z를 본다)
const SPOT: Vec3 = Vec3::new(0.0, 0.0, 14.0);
/// 고른 캐릭터가 나와서 인사하는 시간
const HELLO: f32 = 1.7;
/// 자리로 걸어가는 빠르기 (m/s)
const STEP: f32 = 1.9;
const PANEL_W: f32 = creator::WIDTH + 32.0;
/// 화면을 이 높이로 보고 그린 다음 통째로 키운다
const TALL: f32 = 720.0;
/// 이만큼 기다려도 접속이 안 되면 다른 길을 보여 준다
const SLOW_JOIN: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Main,
    Select,
    Create,
    Joining,
}

/// main.rs가 해 줄 일
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// 이 프로필로 접속
    Join(String),
    /// 접속을 그만둔다
    Leave,
    /// 서버 없이 둘러보기
    Alone,
    Settings,
    Quit,
    /// 한글 입력기를 켜고 끈다
    TextInput(bool),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hot {
    Start,
    Settings,
    Quit,
    Back,
    Pick(usize),
    New,
    Play,
    Delete,
    DeleteYes,
    DeleteNo,
    Name,
    /// 이쪽을 보고 선다 (라디안)
    Turn(f32),
    Edit(Edit),
    Make,
    Alone,
    /// 뒤를 막는다
    Wall,
}

pub struct Title {
    pub screen: Screen,
    slots: Vec<Slot>,
    selected: usize,
    /// 화면에 선 사람들 (slots와 같은 순서, 만들기에서는 하나)
    actors: Vec<Entity>,
    /// 만들고 있는 캐릭터
    pub draft: Avatar,
    pub tab: creator::State,
    name: String,
    preedit: String,
    typing: bool,
    deleting: bool,
    message: Option<String>,
    hots: Vec<(Rect, Hot)>,
    cursor: (f32, f32),
    /// 키보드로 고른 첫 화면 단추
    row: usize,
    /// 인물을 돌려 본 각도
    pub spin: f32,
    dragging: bool,
    /// 바퀴로 당긴 정도
    pub zoom: f32,
    hello: f32,
    /// 화면을 키운 배율
    scale: f32,
    /// 카메라: (바라보는 높이, 거리, 인물을 왼쪽으로 미는 정도)
    view: (f32, f32, f32),
    since: Instant,
    time: f32,
}

impl Title {
    pub fn new(slots: Vec<Slot>) -> Self {
        Self {
            screen: Screen::Main,
            slots,
            selected: 0,
            actors: Vec::new(),
            draft: Avatar::default(),
            tab: creator::State::default(),
            name: String::new(),
            preedit: String::new(),
            typing: false,
            deleting: false,
            message: None,
            hots: Vec::new(),
            cursor: (-1.0, -1.0),
            row: 0,
            spin: 0.0,
            dragging: false,
            zoom: 1.0,
            hello: 0.0,
            scale: 1.0,
            view: (1.25, 5.2, 0.0),
            since: Instant::now(),
            time: 0.0,
        }
    }

    /// 이 PC의 캐릭터들로 (게임에서 돌아왔으면 바로 고르기 화면)
    pub fn open(back: bool) -> Self {
        let mut t = Self::new(identity::characters());
        if back {
            t.screen = Screen::Select;
        }
        t
    }

    fn chosen(&self) -> Option<&Slot> {
        self.slots.get(self.selected)
    }

    // ───────── 입력 ─────────

    /// 입력 하나를 처리하고, 바깥에서 해 줄 일을 돌려준다
    pub fn event(&mut self, event: &Event) -> Option<Request> {
        match event {
            Event::CursorMoved { x, y } => {
                let (x, y) = (x / self.scale, y / self.scale);
                if self.dragging {
                    self.spin += (x - self.cursor.0) * 0.012;
                }
                self.cursor = (x, y);
                let edits = self.hots.iter().filter_map(|(r, h)| match h {
                    Hot::Edit(e) => Some((*r, *e)),
                    _ => None,
                });
                if let Some(e) = self.tab.drag(edits, x) {
                    creator::apply(e, &mut self.draft, &mut self.tab, |_| false);
                }
                // 첫 화면: 마우스를 움직이면 그 단추가 골라진다 (키보드와 같은 표시)
                let over = self.hots.iter().find(|(r, _)| r.contains(self.cursor));
                match over.map(|(_, h)| *h) {
                    Some(Hot::Start) => self.row = 0,
                    Some(Hot::Settings) => self.row = 1,
                    Some(Hot::Quit) => self.row = 2,
                    _ => {}
                }
                None
            }
            Event::MouseButton { button, pressed } => {
                if !pressed {
                    self.dragging = false;
                    self.tab.release();
                    return None;
                }
                let hot = self
                    .hots
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(self.cursor))
                    .map(|(_, h)| *h);
                match hot {
                    Some(h) if *button == MouseButton::Left => self.press(h),
                    Some(_) => None,
                    None => {
                        self.dragging = matches!(self.screen, Screen::Select | Screen::Create);
                        self.stop_typing()
                    }
                }
            }
            Event::Scroll { lines } => {
                // 판 위에서는 장을 넘기고, 밖에서는 가까이·멀리
                let over = self.hots.iter().any(|(r, _)| r.contains(self.cursor));
                if self.screen == Screen::Create && over {
                    self.tab.flip(&self.draft, *lines);
                    return None;
                }
                self.zoom = (self.zoom * 0.92f32.powf(*lines)).clamp(0.6, 1.8);
                None
            }
            Event::Text(t) if self.typing => {
                for c in t.chars().filter(|c| !c.is_control()) {
                    if self.name.chars().count() < MAX_NAME_CHARS {
                        self.name.push(c);
                    }
                }
                self.preedit.clear();
                None
            }
            Event::Preedit(t) if self.typing => {
                self.preedit = t.clone();
                None
            }
            Event::Key { key, pressed: true } => self.key(*key),
            _ => None,
        }
    }

    fn stop_typing(&mut self) -> Option<Request> {
        if !self.typing {
            return None;
        }
        self.typing = false;
        self.preedit.clear();
        Some(Request::TextInput(false))
    }

    fn key(&mut self, key: Key) -> Option<Request> {
        if self.typing {
            return match key {
                Key::Backspace if self.preedit.is_empty() => {
                    self.name.pop();
                    None
                }
                Key::Enter | Key::Escape => self.stop_typing(),
                _ => None,
            };
        }
        if self.deleting {
            return match key {
                Key::Escape => self.press(Hot::DeleteNo),
                _ => None,
            };
        }
        match (self.screen, key) {
            (Screen::Main, Key::Up | Key::W) => self.row = (self.row + 2) % 3,
            (Screen::Main, Key::Down | Key::S) => self.row = (self.row + 1) % 3,
            (Screen::Main, Key::Enter | Key::Space) => {
                return self.press([Hot::Start, Hot::Settings, Hot::Quit][self.row]);
            }
            (Screen::Select, Key::Up | Key::Left | Key::W | Key::A) if !self.slots.is_empty() => {
                let n = self.slots.len();
                self.pick((self.selected + n - 1) % n);
            }
            (Screen::Select, Key::Down | Key::Right | Key::S | Key::D)
                if !self.slots.is_empty() =>
            {
                self.pick((self.selected + 1) % self.slots.len());
            }
            (Screen::Select, Key::Enter) => return self.press(Hot::Play),
            (Screen::Select | Screen::Create | Screen::Joining, Key::Escape) => {
                return self.press(Hot::Back);
            }
            _ => {}
        }
        None
    }

    fn pick(&mut self, i: usize) {
        if i != self.selected {
            self.selected = i;
            self.hello = HELLO;
            self.spin = 0.0;
        }
        self.message = None;
    }

    fn begin_create(&mut self) -> Option<Request> {
        self.screen = Screen::Create;
        self.draft = Avatar::default();
        self.tab = creator::State::default();
        self.name.clear();
        self.message = None;
        self.spin = 0.0;
        self.zoom = 1.0;
        self.typing = true;
        Some(Request::TextInput(true))
    }

    fn press(&mut self, hot: Hot) -> Option<Request> {
        // 이름 칸 밖을 누르면 글쓰기를 마친다
        let typed = if hot == Hot::Name {
            None
        } else {
            self.stop_typing()
        };
        match hot {
            Hot::Start => {
                if self.slots.is_empty() {
                    return self.begin_create();
                }
                self.screen = Screen::Select;
                self.hello = HELLO;
            }
            Hot::Settings => return Some(Request::Settings),
            Hot::Quit => return Some(Request::Quit),
            Hot::Back => {
                self.message = None;
                self.spin = 0.0;
                self.zoom = 1.0;
                let from = self.screen;
                self.screen = match from {
                    Screen::Create if !self.slots.is_empty() => Screen::Select,
                    Screen::Joining => Screen::Select,
                    _ => Screen::Main,
                };
                if from == Screen::Joining {
                    return Some(Request::Leave);
                }
            }
            Hot::Pick(i) => {
                if i == self.selected && self.since.elapsed().as_secs_f32() < 0.35 {
                    return self.press(Hot::Play);
                }
                self.since = Instant::now();
                self.pick(i);
            }
            Hot::New => return self.begin_create(),
            Hot::Play => {
                if let Some(slot) = self.chosen() {
                    let profile = slot.profile.clone();
                    self.join();
                    return Some(Request::Join(profile));
                }
            }
            Hot::Delete => self.deleting = self.chosen().is_some(),
            Hot::DeleteNo => self.deleting = false,
            Hot::DeleteYes => {
                self.deleting = false;
                if let Some(slot) = self.chosen() {
                    if let Err(e) = identity::retire(&slot.profile) {
                        self.message = Some(format!("지우지 못했어요: {e}"));
                        return None;
                    }
                    self.slots.remove(self.selected);
                    self.selected = 0;
                    if self.slots.is_empty() {
                        self.screen = Screen::Main;
                    }
                }
            }
            Hot::Name => {
                self.typing = true;
                return Some(Request::TextInput(true));
            }
            Hot::Turn(to) => self.spin = to,
            Hot::Edit(e) => {
                creator::apply(e, &mut self.draft, &mut self.tab, |_| false);
                if matches!(e, Edit::Tab(_)) {
                    self.zoom = 1.0;
                }
            }
            Hot::Make => {
                let name = clean_text(&self.name, MAX_NAME_CHARS);
                if let Some(problem) = name_problem(&name, &self.slots) {
                    self.message = Some(problem);
                    return typed;
                }
                let card = Card {
                    name,
                    look: self.draft.allowed(|_| false),
                    played: identity::now(),
                    ..Default::default()
                };
                match identity::create(&card) {
                    Ok(profile) => {
                        self.slots.insert(
                            0,
                            Slot {
                                profile: profile.clone(),
                                card: Some(card),
                            },
                        );
                        self.selected = 0;
                        self.join();
                        return Some(Request::Join(profile));
                    }
                    Err(e) => self.message = Some(format!("만들지 못했어요: {e}")),
                }
            }
            Hot::Alone => return Some(Request::Alone),
            Hot::Wall => {}
        }
        typed
    }

    fn join(&mut self) {
        self.screen = Screen::Joining;
        self.since = Instant::now();
        self.message = None;
        self.spin = 0.0;
        self.zoom = 1.0;
        self.hello = HELLO;
    }

    /// 접속하지 못한 까닭을 보여 준다
    pub fn fail(&mut self, why: String) {
        self.message = Some(why);
    }

    // ───────── 인물 ─────────

    /// 화면에 설 사람들의 외형
    fn cast(&self) -> Vec<Avatar> {
        match self.screen {
            Screen::Create => vec![self.draft],
            _ if self.slots.is_empty() => vec![Avatar::default()],
            _ => self
                .slots
                .iter()
                .map(|s| s.card.as_ref().map_or(Avatar::default(), |c| c.look))
                .collect(),
        }
    }

    /// 인물이 설 자리: 고른 사람은 앞 가운데, 나머지는 뒤로 비켜선다
    fn place(&self, i: usize) -> Vec3 {
        if self.screen == Screen::Create || i == self.selected {
            return SPOT;
        }
        let k = if i < self.selected { i } else { i - 1 };
        let side = if k % 2 == 0 { -1.0 } else { 1.0 };
        let far = (k / 2) as f32;
        SPOT + Vec3::new(side * (0.95 + far * 0.75), 0.0, -1.5 - far * 0.55)
    }

    /// 인물을 자리로 걷게 하고 카메라를 옮긴다
    pub fn update(&mut self, world: &mut World, dt: f32) {
        self.time += dt;
        self.hello = (self.hello - dt).max(0.0);
        let cast = self.cast();
        while self.actors.len() > cast.len() {
            let e = self.actors.pop().expect("비어 있지 않다");
            world.despawn(e);
        }
        while self.actors.len() < cast.len() {
            let at = self.place(self.actors.len());
            self.actors.push(world.spawn_with((
                Transform::at(at),
                Motion {
                    on_ground: true,
                    ..Default::default()
                },
                WalkAnim {
                    clock: self.actors.len() as f32 * 1.7,
                    ..Default::default()
                },
                Pose::Stand,
                InZone(OUTDOOR),
            )));
        }
        for (i, avatar) in cast.into_iter().enumerate() {
            let e = self.actors[i];
            world.insert(e, CharacterLook::from_avatar(avatar));
            let front = self.screen == Screen::Create || i == self.selected;
            let goal = self.place(i);
            let Some(t) = world.get_mut::<Transform>(e) else {
                continue;
            };
            let gap = goal - t.position;
            let walking = gap.length() > STEP * dt + 0.01;
            let want = if walking {
                t.position += gap.normalize() * (STEP * dt);
                gap.x.atan2(gap.z)
            } else {
                t.position = goal;
                if front { self.spin } else { 0.0 }
            };
            // 가까운 쪽으로 부드럽게 돈다
            let turn = (want - t.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            let quick = if self.dragging {
                1.0
            } else {
                1.0 - (-9.0 * dt).exp()
            };
            t.yaw += turn * quick;
            if let Some(m) = world.get_mut::<Motion>(e) {
                m.ground_speed = if walking { STEP } else { 0.0 };
            }
            let wave = front && !walking && self.hello > 0.0 && self.screen != Screen::Create;
            world.insert(e, if wave { Pose::Wave } else { Pose::Stand });
        }
        let goal = match self.screen {
            Screen::Main => (1.45, 5.4, -0.2),
            Screen::Select => (0.98, 4.3 * self.zoom, 0.16),
            Screen::Joining => (1.15, 2.6, 0.0),
            Screen::Create => {
                let (h, d) = creator::view(&self.tab, &self.draft);
                (h, d * 1.12 * self.zoom, 0.245)
            }
        };
        let k = 1.0 - (-5.0 * dt).exp();
        let v = &mut self.view;
        v.0 += (goal.0 - v.0) * k;
        v.1 += (goal.1 - v.1) * k;
        v.2 += (goal.2 - v.2) * k;
    }

    /// 화면의 인물을 치운다 (게임으로 들어갈 때)
    pub fn clear(&mut self, world: &mut World) {
        for e in self.actors.drain(..) {
            world.despawn(e);
        }
    }

    pub fn camera(&self) -> Camera {
        let (height, dist, shift) = self.view;
        // 첫 화면은 아주 천천히 좌우로 흐른다
        let drift = if self.screen == Screen::Main {
            0.1
        } else {
            0.03
        };
        let yaw = (self.time * 0.12).sin() * drift;
        let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let back = Vec3::new(yaw.sin(), 0.0, yaw.cos());
        // 인물이 화면 왼쪽에 오도록 카메라를 오른쪽으로
        let target = SPOT + Vec3::Y * height + right * (shift * dist * 1.25);
        Camera {
            position: target + back * dist + Vec3::Y * (dist * 0.045),
            target,
            fov_y: 0.72,
        }
    }

    // ───────── 그리기 ─────────

    fn button(&mut self, out: &mut Overlay, label: &str, r: Rect, hot: Hot) {
        let hover = r.contains(self.cursor);
        ui::pill(out, label, r.x, r.y, r.w, r.h, hover);
        self.hots.push((r, hot));
    }

    /// 가장 중요한 단추: 금색으로 채운다
    fn big_button(&mut self, out: &mut Overlay, label: &str, r: Rect, hot: Hot) {
        let hover = r.contains(self.cursor);
        out.panels.push(
            Panel::new(
                r.x,
                r.y,
                r.w,
                r.h,
                ui::alpha(ui::GOLD, if hover { 1.0 } else { 0.86 }),
            )
            .round(r.h / 2.0)
            .shadow(0.9)
            .border([1.0, 0.95, 0.8, if hover { 0.9 } else { 0.35 }], 1.5),
        );
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        ui::label_at(
            out,
            label,
            cx,
            cy,
            18.0,
            [0.03, 0.022, 0.012, 1.0],
            (0.5, 0.5),
        );
        self.hots.push((r, hot));
    }

    pub fn draw(&mut self, screen: &mut Overlay, (w, h): (f32, f32), server: &str) {
        self.hots.clear();
        self.scale = (h / TALL).min(w / 1000.0).clamp(0.6, 4.0);
        let (w, h) = (w / self.scale, h / self.scale);
        let mut all = Overlay::default();
        let out = &mut all;
        match self.screen {
            Screen::Main => self.draw_main(out, w, h, server),
            Screen::Select => self.draw_select(out, w, h),
            Screen::Create => self.draw_create(out, w, h),
            Screen::Joining => self.draw_joining(out, w, h),
        }
        if self.deleting {
            let layer = out.layer();
            self.draw_delete(layer, w, h);
        }
        ui::place(screen, all, self.scale, (0.0, 0.0));
    }

    fn draw_main(&mut self, out: &mut Overlay, w: f32, h: f32, server: &str) {
        // 왼쪽을 어둡게 해서 글자가 읽히게
        out.panels.push(
            Panel::new(0.0, 0.0, w * 0.62, h, [0.004, 0.006, 0.014, 0.82]).fade(1.0, 0.72, 0.0),
        );
        let x = (w * 0.085).max(44.0);
        let y = h * 0.24;
        let mut logo = terrive_render::Text::new(
            "Terrive",
            terrive_render::Anchor::Screen { x, y },
            84.0,
            ui::CREAM,
        );
        logo.shadow = Some([0.0, 0.0, 0.0, 0.6]);
        out.texts.push(logo);
        ui::ornament(out, x + 2.0, y + 112.0, 330.0, ui::alpha(ui::GOLD, 0.75));
        ui::label(
            out,
            "일하고, 살고, 노는 작은 마을의 하루",
            x + 4.0,
            y + 128.0,
            16.0,
            ui::alpha(ui::CREAM, 0.85),
        );
        let labels = [
            (Icon::Play, "게임 시작", Hot::Start),
            (Icon::Gear, "설정", Hot::Settings),
            (Icon::Power, "끝내기", Hot::Quit),
        ];
        let mut by = y + 190.0;
        for (i, (icon, label, hot)) in labels.into_iter().enumerate() {
            let r = Rect::new(x, by, 290.0, 50.0);
            let on = self.row == i;
            out.panels.push(
                Panel::new(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    if on {
                        ui::alpha(ui::GOLD, 0.24)
                    } else {
                        ui::alpha(ui::INK, 0.55)
                    },
                )
                .round(10.0)
                .border(
                    if on {
                        ui::alpha(ui::GOLD, 0.95)
                    } else {
                        ui::alpha(ui::CREAM, 0.14)
                    },
                    if on { 1.8 } else { 1.0 },
                ),
            );
            let color = if on { ui::GOLD } else { ui::CREAM };
            out.icon(icon, r.x + 30.0, r.y + 25.0, 22.0, color);
            ui::label_at(out, label, r.x + 58.0, r.y + 25.0, 18.0, color, (0.0, 0.5));
            self.hots.push((r, hot));
            by += 60.0;
        }
        let info = format!("서버 {server} · v{}", env!("CARGO_PKG_VERSION"));
        ui::label_at(out, info, x, h - 26.0, 12.0, ui::DIM, (0.0, 0.5));
        tip(out, "방향키로 고르고 Enter", w - 100.0, h - 26.0);
    }

    fn header(&mut self, out: &mut Overlay, w: f32, title: &str) {
        out.panels.push(
            Panel::new(0.0, 0.0, w * 0.5, 84.0, [0.004, 0.006, 0.014, 0.7]).fade(1.0, 0.8, 0.0),
        );
        self.button(out, "< 뒤로", Rect::new(24.0, 26.0, 84.0, 32.0), Hot::Back);
        ui::label_at(out, title, 128.0, 42.0, 25.0, ui::CREAM, (0.0, 0.5));
    }

    fn draw_select(&mut self, out: &mut Overlay, w: f32, h: f32) {
        self.header(out, w, "누구로 시작할까요?");
        let (pw, row_h) = (360.0, 74.0);
        let x = w - pw - 28.0;
        let full = self.slots.len() >= MAX_CHARACTERS;
        let ph = 66.0 + self.slots.len() as f32 * (row_h + 8.0) + 62.0;
        let y = ((h - ph) / 2.0).max(16.0);
        ui::card(out, x, y, pw, ph);
        ui::card_header(out, Icon::People, "내 캐릭터", x, y, pw);
        let count = format!("{} / {MAX_CHARACTERS}", self.slots.len());
        ui::label_at(
            out,
            count,
            x + pw - 24.0,
            y + 30.0,
            13.0,
            ui::DIM,
            (1.0, 0.5),
        );
        let mut ry = y + 66.0;
        let today = identity::day_of(identity::now());
        for i in 0..self.slots.len() {
            let r = Rect::new(x + 14.0, ry, pw - 28.0, row_h);
            let on = i == self.selected;
            let hover = r.contains(self.cursor);
            out.panels.push(
                Panel::new(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    if on {
                        ui::alpha(ui::GOLD, 0.16)
                    } else {
                        ui::alpha(ui::CREAM, if hover { 0.09 } else { 0.035 })
                    },
                )
                .round(10.0)
                .border(
                    if on {
                        ui::GOLD
                    } else {
                        ui::alpha(ui::CREAM, 0.12)
                    },
                    if on { 1.8 } else { 1.0 },
                ),
            );
            let card = self.slots[i].card.clone();
            let look = card.as_ref().map(|c| CharacterLook::from_avatar(c.look));
            // 머리색과 옷색으로 그린 작은 얼굴표
            let (cx, cy) = (r.x + 36.0, r.y + r.h / 2.0);
            let tone = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
            ui::shape(out, ShapeKind::Dot, cx, cy, 23.0, ui::alpha(ui::INK, 0.9));
            if let Some(l) = &look {
                ui::shape(out, ShapeKind::Dot, cx, cy - 2.0, 15.0, tone(l.hair));
                ui::shape(
                    out,
                    ShapeKind::Dot,
                    cx,
                    cy + 3.0,
                    10.0,
                    tone(l.skin.map(|v| v * 0.8)),
                );
            } else {
                ui::label_at(out, "?", cx, cy, 20.0, ui::DIM, (0.5, 0.5));
            }
            let (name, line) = match &card {
                Some(c) => (
                    c.name.clone(),
                    if c.day == 0 {
                        "아직 마을에 가 보지 않았어요".to_string()
                    } else {
                        format!("{} · 마을 {}일차", coins(c.coins), c.day)
                    },
                ),
                None => (
                    "예전 캐릭터".to_string(),
                    "접속하면 모습이 보여요".to_string(),
                ),
            };
            let color = if on { ui::GOLD } else { ui::CREAM };
            ui::label_at(out, name, r.x + 72.0, r.y + 25.0, 17.0, color, (0.0, 0.5));
            ui::label_at(out, line, r.x + 72.0, r.y + 49.0, 12.5, ui::DIM, (0.0, 0.5));
            if let Some(c) = card.filter(|c| c.day > 0) {
                let ago = today.saturating_sub(identity::day_of(c.played));
                let when = match ago {
                    0 => "오늘".to_string(),
                    1 => "어제".to_string(),
                    n => format!("{n}일 전"),
                };
                let at = (r.x + r.w - 14.0, r.y + 25.0);
                ui::label_at(out, when, at.0, at.1, 12.0, ui::DIM, (1.0, 0.5));
            }
            self.hots.push((r, Hot::Pick(i)));
            ry += row_h + 8.0;
        }
        if full {
            ui::label_at(
                out,
                "캐릭터 칸이 가득 찼어요",
                x + pw / 2.0,
                ry + 22.0,
                13.0,
                ui::DIM,
                (0.5, 0.5),
            );
        } else {
            let r = Rect::new(x + 14.0, ry + 4.0, pw - 28.0, 40.0);
            self.button(out, "+ 새 캐릭터 만들기", r, Hot::New);
        }
        // 인물 아래: 이름과 시작 단추
        let cx = w * 0.5 - w * 0.13;
        if self.chosen().is_some() {
            let r = Rect::new(cx - 130.0, h - 92.0, 260.0, 54.0);
            self.big_button(out, "이 캐릭터로 시작", r, Hot::Play);
            let d = Rect::new(24.0, h - 60.0, 110.0, 32.0);
            self.button(out, "캐릭터 지우기", d, Hot::Delete);
        }
        tip(out, "끌면 돌아가요 · 바퀴로 가까이", cx, h - 20.0);
        self.draw_message(out, cx, h - 116.0);
    }

    fn draw_message(&self, out: &mut Overlay, cx: f32, y: f32) {
        if let Some(m) = &self.message {
            let tw = ui::text_width(m, 14.0) + 36.0;
            out.panels.push(
                Panel::new(
                    cx - tw / 2.0,
                    y - 17.0,
                    tw,
                    34.0,
                    [0.10, 0.016, 0.012, 0.92],
                )
                .round(17.0)
                .border([0.95, 0.4, 0.3, 0.6], 1.0),
            );
            ui::label_at(out, m.clone(), cx, y, 14.0, ui::CREAM, (0.5, 0.5));
        }
    }

    fn draw_create(&mut self, out: &mut Overlay, w: f32, h: f32) {
        self.header(out, w, "새 캐릭터 만들기");
        let inner = PANEL_W - 32.0;
        let tall = creator::height();
        let ph = 14.0 + 42.0 + 10.0 + tall + 72.0;
        let x = w - PANEL_W - 24.0;
        let y = ((h - ph) / 2.0).max(8.0);
        ui::card(out, x, y, PANEL_W, ph);
        self.hots.push((Rect::new(x, y, PANEL_W, ph), Hot::Wall));
        // 이름
        let r = Rect::new(x + inner + 16.0 - 190.0, y + 14.0, 190.0, 42.0);
        let genders = creator::genders(out, &self.draft, self.cursor, r);
        self.hots.extend(genders.map(|(r, e)| (r, Hot::Edit(e))));
        let r = Rect::new(x + 16.0, y + 14.0, inner - 198.0, 42.0);
        out.panels.push(
            Panel::new(r.x, r.y, r.w, r.h, ui::alpha(ui::INK, 0.9))
                .round(8.0)
                .border(
                    ui::alpha(ui::GOLD, if self.typing { 1.0 } else { 0.4 }),
                    if self.typing { 1.8 } else { 1.0 },
                ),
        );
        let cy = r.y + 21.0;
        ui::label_at(out, "이름", r.x + 14.0, cy, 14.5, ui::DIM, (0.0, 0.5));
        let text = format!("{}{}", self.name, self.preedit);
        let at = r.x + 62.0;
        if text.is_empty() && !self.typing {
            let ask = "눌러서 이름을 적어 주세요";
            ui::label_at(out, ask, at, cy, 15.0, ui::DIM, (0.0, 0.5));
        } else {
            let wide = ui::text_width(&text, 17.0);
            ui::label_at(out, text, at, cy, 17.0, ui::CREAM, (0.0, 0.5));
            if self.typing && self.time.fract() < 0.55 {
                out.panels
                    .push(Panel::new(at + wide + 2.0, cy - 10.0, 2.0, 20.0, ui::GOLD));
            }
        }
        let count = format!("{} / {MAX_NAME_CHARS}", self.name.chars().count());
        ui::label_at(out, count, r.x + r.w - 12.0, cy, 11.0, ui::DIM, (1.0, 0.5));
        self.hots.push((r, Hot::Name));
        // 꾸미기 판
        let top = y + 66.0;
        let cursor = if self.dragging {
            (-1.0, -1.0)
        } else {
            self.cursor
        };
        let at = (x + 16.0, top);
        let hots = creator::draw(out, &self.draft, &self.tab, |_| false, cursor, at, inner);
        self.hots
            .extend(hots.into_iter().map(|(r, e)| (r, Hot::Edit(e))));
        let by = top + tall + 4.0;
        if let Some(tip) = creator::hint(&self.draft, |_| false) {
            ui::label_at(
                out,
                tip,
                x + PANEL_W / 2.0,
                by + 4.0,
                12.5,
                ui::GOLD,
                (0.5, 0.5),
            );
        }
        let r = Rect::new(x + PANEL_W / 2.0 - 120.0, by + 16.0, 240.0, 44.0);
        self.big_button(out, "이 모습으로 시작", r, Hot::Make);
        let cx = (w - PANEL_W) / 2.0;
        for (i, (name, to)) in [("앞", 0.0), ("옆", 1.45), ("뒤", std::f32::consts::PI)]
            .into_iter()
            .enumerate()
        {
            let r = Rect::new(cx - 113.0 + i as f32 * 78.0, h - 76.0, 70.0, 32.0);
            self.button(out, name, r, Hot::Turn(to));
        }
        tip(
            out,
            "끌어서 돌리기 · 휠로 가까이 보기 · 나중에도 바꿀 수 있어요",
            cx,
            h - 20.0,
        );
        self.draw_message(out, cx, h - 104.0);
    }

    fn draw_joining(&mut self, out: &mut Overlay, w: f32, h: f32) {
        let (cx, y) = (w / 2.0, h * 0.72);
        let waited = self.since.elapsed().as_secs_f32();
        let name = self
            .chosen()
            .and_then(|s| s.card.as_ref())
            .map_or("내 캐릭터".to_string(), |c| c.name.clone());
        let stuck = self.message.is_some() || waited > SLOW_JOIN;
        let ph = if stuck { 180.0 } else { 122.0 };
        ui::card(out, cx - 230.0, y - 36.0, 460.0, ph);
        ui::label_at(out, name, cx, y, 26.0, ui::CREAM, (0.5, 0.5));
        let line = match &self.message {
            Some(m) => m.clone(),
            None if waited > SLOW_JOIN => {
                "서버가 대답하지 않아요. 계속 두드려 보고 있어요".to_string()
            }
            None => "마을로 들어가는 중".to_string(),
        };
        ui::label_at(out, line, cx, y + 34.0, 15.0, ui::GOLD, (0.5, 0.5));
        if self.message.is_none() {
            for k in 0..3 {
                let up = ((waited * 5.0 - k as f32 * 0.7).sin()).max(0.0);
                let dot = (cx + (k as f32 - 1.0) * 16.0, y + 64.0 - up * 7.0);
                ui::shape(out, ShapeKind::Dot, dot.0, dot.1, 3.5, ui::GOLD);
            }
        }
        if stuck {
            let y = y + 92.0;
            let back = Rect::new(cx - 206.0, y, 200.0, 40.0);
            self.button(out, "캐릭터 고르기로", back, Hot::Back);
            let alone = Rect::new(cx + 6.0, y, 200.0, 40.0);
            self.button(out, "혼자 둘러보기", alone, Hot::Alone);
        }
    }

    fn draw_delete(&mut self, out: &mut Overlay, w: f32, h: f32) {
        out.panels
            .push(Panel::new(0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.5]));
        self.hots.push((Rect::new(0.0, 0.0, w, h), Hot::Wall));
        let (pw, ph) = (440.0, 190.0);
        let (x, y) = ((w - pw) / 2.0, (h - ph) / 2.0);
        ui::card(out, x, y, pw, ph);
        let name = self
            .chosen()
            .and_then(|s| s.card.as_ref())
            .map_or("예전 캐릭터".to_string(), |c| c.name.clone());
        let cx = x + pw / 2.0;
        ui::label_at(
            out,
            format!("{name} 캐릭터를 지울까요?"),
            cx,
            y + 42.0,
            19.0,
            ui::CREAM,
            (0.5, 0.5),
        );
        for (i, line) in [
            "이 캐릭터의 코인, 집, 친구도 더는 쓸 수 없어요.",
            "접속 열쇠는 profiles_removed 폴더에 남겨 둘게요.",
        ]
        .into_iter()
        .enumerate()
        {
            let ly = y + 76.0 + i as f32 * 22.0;
            ui::label_at(out, line, cx, ly, 13.0, ui::DIM, (0.5, 0.5));
        }
        let by = y + ph - 54.0;
        self.button(
            out,
            "그대로 두기",
            Rect::new(cx - 156.0, by, 150.0, 36.0),
            Hot::DeleteNo,
        );
        self.button(
            out,
            "지우기",
            Rect::new(cx + 6.0, by, 150.0, 36.0),
            Hot::DeleteYes,
        );
    }
}

/// 밝은 배경 위의 작은 안내 글: 옅은 어둠을 깐다
fn tip(out: &mut Overlay, text: &str, cx: f32, y: f32) {
    let w = ui::text_width(text, 12.0) + 28.0;
    out.panels
        .push(Panel::new(cx - w / 2.0, y - 12.0, w, 24.0, ui::alpha(ui::INK, 0.62)).round(12.0));
    ui::label_at(out, text, cx, y, 12.0, ui::CREAM, (0.5, 0.5));
}

fn coins(n: i64) -> String {
    terrive_shared::items::format_coins(n) + "코인"
}

/// 쓸 수 없는 이름이면 그 까닭
fn name_problem(name: &str, slots: &[Slot]) -> Option<String> {
    if name.is_empty() {
        return Some("이름을 적어 주세요".into());
    }
    if people::ALL.iter().any(|r| r.name == name) {
        return Some(format!("{name}은(는) 마을 주민의 이름이에요"));
    }
    if slots
        .iter()
        .any(|s| s.card.as_ref().is_some_and(|c| c.name == name))
    {
        return Some("같은 이름의 캐릭터가 이미 있어요".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(name: &str) -> Slot {
        Slot {
            profile: name.into(),
            card: Some(Card {
                name: name.into(),
                ..Default::default()
            }),
        }
    }

    fn key(t: &mut Title, key: Key) -> Option<Request> {
        t.event(&Event::Key { key, pressed: true })
    }

    #[test]
    fn choosing_a_character_joins_with_it() {
        let mut t = Title::new(vec![slot("민트"), slot("도토리")]);
        assert_eq!(key(&mut t, Key::Enter), None);
        assert_eq!(t.screen, Screen::Select);
        key(&mut t, Key::Down);
        let join = key(&mut t, Key::Enter);
        assert_eq!(join, Some(Request::Join("도토리".into())));
        assert_eq!(t.screen, Screen::Joining);
        assert_eq!(key(&mut t, Key::Escape), Some(Request::Leave));
        assert_eq!(t.screen, Screen::Select);
    }

    #[test]
    fn first_time_goes_straight_to_the_creator() {
        let mut t = Title::new(Vec::new());
        assert_eq!(key(&mut t, Key::Enter), Some(Request::TextInput(true)));
        assert_eq!(t.screen, Screen::Create);
        t.event(&Event::Text("바람과함께걷는아주긴이름이에요".into()));
        assert_eq!(t.name.chars().count(), MAX_NAME_CHARS);
        assert_eq!(key(&mut t, Key::Escape), Some(Request::TextInput(false)));
        assert_eq!(t.screen, Screen::Create, "글쓰기만 마친다");
        key(&mut t, Key::Escape);
        assert_eq!(t.screen, Screen::Main);
    }

    #[test]
    fn names_are_checked_before_making() {
        let slots = [slot("민트")];
        assert!(name_problem("", &slots).is_some());
        assert!(name_problem(people::ALL[0].name, &slots).is_some());
        assert!(name_problem("민트", &slots).is_some());
        assert!(name_problem("구름", &slots).is_none());
    }

    #[test]
    fn everyone_has_their_own_place() {
        let mut t = Title::new((0..MAX_CHARACTERS).map(|i| slot(&i.to_string())).collect());
        for s in 0..MAX_CHARACTERS {
            t.selected = s;
            for a in 0..MAX_CHARACTERS {
                for b in 0..a {
                    assert!((t.place(a) - t.place(b)).length() > 0.6);
                }
            }
        }
    }
}
