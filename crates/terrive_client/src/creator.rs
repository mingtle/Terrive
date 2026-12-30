//! 꾸미기 판: 추천 모습과 쪽(얼굴·눈·화장·머리·옷·장신구·체형)마다 고르는 단추·막대·색.
//! 캐릭터 만들기 화면과 게임 안의 꾸미기 창이 함께 쓴다.
//!
//! 한 쪽에 다 들어가지 않는 항목은 저절로 다음 장으로 넘어간다.

use terrive_render::{Icon, Overlay, Panel, Rgb, ShapeKind};
use terrive_shared::avatar::{
    Avatar, Field, GRID_COLS, GRID_ROWS, GROUPS, REACH, TABS, at_percent, percent, presets,
};
use terrive_shared::items::ItemId;

use crate::components::color_of;
use crate::ui;
use crate::windows::Rect;

/// 판에서 누른 것
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edit {
    Tab(usize),
    Page(usize),
    /// 색상표를 펼치거나 닫는다
    Colors(Option<Field>),
    Set(Field, u8),
    /// 막대를 몇 칸 옮긴다
    Nudge(Field, i8),
    /// 막대를 가운데로
    Zero(Field),
    /// 색 막대: 색상(가로 자리)과 톤
    Hue(Field, u8),
    Tone(Field, u8),
    Preset(usize),
    /// 이 쪽에 있는 것만 무작위로
    RandomTab,
    Random,
    Reset,
    /// 이 쪽만 처음 모습으로
    ResetTab,
    Undo,
    Redo,
}

/// 되돌릴 수 있는 걸음 수
const STEPS: usize = 24;

/// 지나온 모습 더미 (꽉 차면 가장 오래된 것을 버린다)
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Trail {
    looks: [Avatar; STEPS],
    len: usize,
}

impl Trail {
    fn push(&mut self, a: Avatar) {
        if self.len == STEPS {
            self.looks.rotate_left(1);
            self.len -= 1;
        }
        self.looks[self.len] = a;
        self.len += 1;
    }

    fn pop(&mut self) -> Option<Avatar> {
        self.len = self.len.checked_sub(1)?;
        Some(self.looks[self.len])
    }
}

/// 판의 상태: 보고 있는 쪽과 장, 펼친 색상표, 끌고 있는 막대
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct State {
    /// 0은 추천 모습, 1부터 avatar::TABS
    pub tab: usize,
    page: usize,
    colors: Option<Field>,
    grab: Option<Grab>,
    /// 실행 취소와 다시 실행
    past: Trail,
    next: Trail,
    /// 막대를 잡기 전의 모습 (끌기 전체가 한 걸음)
    held: Option<Avatar>,
}

/// 끌고 있는 막대
#[derive(Debug, Clone, Copy, PartialEq)]
enum Grab {
    Amount(Field),
    Hue(Field),
    Tone(Field),
}

impl Grab {
    fn holds(self, e: &Edit) -> bool {
        match (self, e) {
            (Grab::Amount(f), Edit::Set(g, _))
            | (Grab::Hue(f), Edit::Hue(g, _))
            | (Grab::Tone(f), Edit::Tone(g, _)) => f == *g,
            _ => false,
        }
    }
}

/// 판 안쪽의 너비. 화면 크기에 맞춰 통째로 키워 그린다 (ui::place)
pub const WIDTH: f32 = 528.0;
const GROUP_H: f32 = 42.0;
const TAB_H: f32 = 32.0;
const HEAD_H: f32 = GROUP_H + 8.0 + TAB_H + 14.0;
const LABEL_H: f32 = 22.0;
const CHIP_H: f32 = 34.0;
const CHIP_GAP: f32 = 6.0;
const SLIDER_H: f32 = 48.0;
/// 막대가 시작하는 곳 (앞은 이름과 빼기 단추)
const TRACK_X: f32 = 138.0;
/// 막대 뒤: 더하기 단추, 값, 되돌리기
const TRACK_END: f32 = 124.0;
/// 한 줄에 놓는 색의 최대 수
const SWATCHES: usize = 15;
const GROUP_GAP: f32 = 8.0;
/// 항목이 놓이는 자리의 높이 (쪽을 바꿔도 판 크기가 그대로다)
const BODY_H: f32 = 384.0;
const PAGE_H: f32 = 32.0;
const FOOT_H: f32 = 36.0;

impl State {
    pub fn at(tab: usize) -> Self {
        Self {
            tab,
            ..Default::default()
        }
    }

    fn fields(&self) -> &'static [Field] {
        self.tab
            .checked_sub(1)
            .and_then(|i| TABS.get(i))
            .map_or(&[], |t| t.1)
    }

    pub fn is_grabbing(&self) -> bool {
        self.grab.is_some()
    }

    /// 손을 뗐다
    pub fn release(&mut self) {
        self.grab = None;
        self.held = None;
    }

    /// 바퀴로 앞뒤 장 넘기기
    pub fn flip(&mut self, a: &Avatar, lines: f32) {
        if self.tab == 0 || self.colors.is_some() || lines == 0.0 {
            return;
        }
        let last = pages(a, self, WIDTH).len() - 1;
        let page = self.page.min(last);
        self.page = if lines > 0.0 {
            page.saturating_sub(1)
        } else {
            (page + 1).min(last)
        };
    }

    /// 누른 채 끌고 있는 막대에서 커서가 가리키는 자리
    pub fn drag(&self, hots: impl Iterator<Item = (Rect, Edit)>, x: f32) -> Option<Edit> {
        let grab = self.grab?;
        hots.filter(|(_, e)| grab.holds(e))
            .min_by(|(a, _), (b, _)| {
                let off = |r: &Rect| (r.x + r.w * 0.5 - x).abs();
                off(a).total_cmp(&off(b))
            })
            .map(|(_, e)| e)
    }
}

/// 지금 보여 줄 항목인지 (고를 것이 하나뿐이거나, 없는 장식의 색이면 감춘다)
fn shown(a: &Avatar, f: Field) -> bool {
    let bare = |of| a.get(of) == 0;
    a.count(f) > 1
        && !match f {
            // 성별은 이름 옆에 늘 보인다 (genders)
            Field::Body => true,
            Field::HeadColor => bare(Field::Head),
            Field::GlassesColor => bare(Field::Glasses),
            Field::BackColor => bare(Field::Back),
            Field::OuterColor => bare(Field::Outer),
            Field::WingColor => bare(Field::Wings),
            Field::TailColor => bare(Field::Tail),
            Field::JewelColor => bare(Field::Ears) && bare(Field::Necklace) && bare(Field::Wrist),
            Field::PatternColor => bare(Field::Pattern) && bare(Field::BottomPattern),
            _ => false,
        }
}

/// 이 쪽들에 처음과 다른 것이 있는지 (탭에 점을 찍는다)
fn touched(a: &Avatar, tabs: std::ops::Range<usize>) -> bool {
    let tabs = tabs.filter_map(|t| TABS.get(t.checked_sub(1)?));
    tabs.flat_map(|t| t.1)
        .any(|f| *f != Field::Body && a.get(*f) != 0)
}

/// 막대의 왼쪽 끝과 오른쪽 끝이 뜻하는 것
fn ends(f: Field) -> (&'static str, &'static str) {
    match f {
        Field::Height
        | Field::HeadSize
        | Field::EyeSize
        | Field::NoseSize
        | Field::Hands
        | Field::Feet => ("작게", "크게"),
        Field::Heads => ("귀엽게", "늘씬하게"),
        Field::Age => ("앳되게", "어른스럽게"),
        Field::FaceLength | Field::BrowLength => ("짧게", "길게"),
        Field::JawWidth => ("갸름하게", "각지게"),
        Field::BrowThick => ("가늘게", "굵게"),
        Field::NoseBridge => ("낮게", "높게"),
        Field::Legs
        | Field::Arms
        | Field::Neck
        | Field::Chin
        | Field::HairLength
        | Field::Torso
        | Field::ForearmLength
        | Field::ShinLength => ("짧게", "길게"),
        Field::Shoulders
        | Field::EyeGap
        | Field::BrowGap
        | Field::MouthWidth
        | Field::FaceWidth
        | Field::Ribs
        | Field::Pelvis
        | Field::Lats => ("좁게", "넓게"),
        Field::Waist
        | Field::ArmWidth
        | Field::LegWidth
        | Field::NeckWidth
        | Field::Thigh
        | Field::Calf
        | Field::UpperArm
        | Field::Elbow
        | Field::ForearmWidth
        | Field::WristWidth
        | Field::Knee
        | Field::Ankle => ("가늘게", "굵게"),
        Field::ChestDepth | Field::BackDepth | Field::HipDepth => ("얇게", "두껍게"),
        Field::EyeHeight | Field::MouthHeight => ("납작하게", "길쭉하게"),
        Field::LidTop => ("내리게", "치켜뜨게"),
        Field::LidBottom => ("올라오게", "내려가게"),
        Field::EyeTilt | Field::BrowTilt | Field::EyeOuter => ("처지게", "올라가게"),
        Field::EyeLevel
        | Field::EyeInner
        | Field::BrowLevel
        | Field::MouthLevel
        | Field::NoseLevel
        | Field::ShoulderSlope
        | Field::WaistHeight => ("낮게", "높게"),
        Field::Cheek | Field::Fat | Field::ArmFat => ("홀쭉하게", "통통하게"),
        Field::HairVolume => ("차분하게", "풍성하게"),
        Field::Build => ("호리호리", "듬직하게"),
        Field::Muscle | Field::ArmMuscle | Field::Deltoid | Field::Traps => {
            ("부드럽게", "탄탄하게")
        }
        Field::ForearmShape => ("밋밋하게", "굴곡지게"),
        Field::Belly => ("납작하게", "나오게"),
        Field::Posture => ("구부정하게", "꼿꼿하게"),
        _ => ("적게", "많이"),
    }
}

/// 모양 단추를 한 줄에 놓는 수: 이름이 짧으면 다섯이나 여섯, 아니면 넷
fn chips(a: &Avatar, f: Field) -> usize {
    let c = a.choices(f);
    let long = c.iter().map(|c| c.0.chars().count()).max().unwrap_or(0);
    match (c.len(), long) {
        (6, ..=4) => 6,
        (_, ..=5) => 5,
        _ => 4,
    }
}

/// (한 줄에 놓는 수, 칸 간격, 줄 높이)
fn swatches(n: usize, w: f32) -> (usize, f32, f32) {
    let row = if n > SWATCHES { n.div_ceil(2) } else { n };
    let pitch = (w / row as f32).min(38.0);
    (row, pitch, pitch + 2.0)
}

fn field_height(a: &Avatar, f: Field, w: f32) -> f32 {
    if f.slides() {
        return SLIDER_H;
    }
    let body = if f.colors().is_some() {
        // 색상표를 펼치는 칸까지
        let n = a.named(f) as usize + 1;
        let (row, _, h) = swatches(n, w);
        n.div_ceil(row) as f32 * h
    } else {
        (a.count(f) as usize).div_ceil(chips(a, f)) as f32 * (CHIP_H + CHIP_GAP)
    };
    LABEL_H + body + GROUP_GAP
}

/// 이 쪽의 항목을 장마다 나눈다
fn pages(a: &Avatar, state: &State, w: f32) -> Vec<Vec<Field>> {
    let mut out = vec![Vec::new()];
    let mut used = 0.0;
    for &f in state.fields().iter().filter(|f| shown(a, **f)) {
        let h = field_height(a, f, w);
        if used + h > BODY_H && used > 0.0 {
            out.push(Vec::new());
            used = 0.0;
        }
        used += h;
        out.last_mut().expect("한 장은 있다").push(f);
    }
    out
}

/// 판의 높이 (어느 쪽이나 같다)
pub fn height() -> f32 {
    HEAD_H + BODY_H + PAGE_H + FOOT_H
}

/// 색 견본 하나
fn swatch(out: &mut Overlay, r: Rect, color: Option<Rgb>, on: bool, hover: bool) {
    let fill = color.unwrap_or([0.02, 0.022, 0.03]);
    let border = if on {
        ui::GOLD
    } else {
        ui::alpha(ui::CREAM, if hover { 0.8 } else { 0.22 })
    };
    out.panels.push(
        Panel::new(r.x, r.y, r.w, r.h, [fill[0], fill[1], fill[2], 1.0])
            .round(r.w * 0.3)
            .border(border, if on { 2.5 } else { 1.0 }),
    );
    if color.is_none() {
        // 정해진 색 없음: 가운데 점
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        ui::shape(out, ShapeKind::Ring(0.12), cx, cy, r.w * 0.24, ui::DIM);
    }
}

/// 눈동자는 어둡게 칠해져 있어 견본은 밝게 보여 준다
fn sample(f: Field, n: u8) -> Option<Rgb> {
    let k = if matches!(f, Field::Eyes | Field::EyeLeft) {
        1.6
    } else {
        1.0
    };
    color_of(f, n).map(|c| c.map(|v| (v * k).min(1.0)))
}

/// 판을 그리고 누를 곳을 돌려준다. `w`는 안쪽 너비
#[allow(clippy::too_many_arguments)]
pub fn draw(
    out: &mut Overlay,
    a: &Avatar,
    state: &State,
    has: impl Fn(ItemId) -> bool,
    cursor: (f32, f32),
    (x, y): (f32, f32),
    w: f32,
) -> Vec<(Rect, Edit)> {
    let mut hots = Vec::new();
    // 큰 묶음
    let first = std::iter::once(("추천", 0, 1)).chain(GROUPS.map(|(n, a, b)| (n, a + 1, b + 1)));
    let icons = [
        Icon::Leaf,
        Icon::Smile,
        Icon::Hairpin,
        Icon::Person,
        Icon::Sweater,
        Icon::Glasses,
    ];
    let gw = (w + 6.0) / icons.len() as f32;
    let mut tabs = 0..0;
    for (i, ((name, from, to), icon)) in first.zip(icons).enumerate() {
        let r = Rect::new(x + gw * i as f32, y, gw - 6.0, GROUP_H);
        let on = (from..to).contains(&state.tab);
        if on && from > 0 {
            tabs = from..to;
        }
        plate(out, r, on, r.contains(cursor), 10.0);
        let color = if on { ui::GOLD } else { ui::CREAM };
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        out.icon(icon, cx - 19.0, cy, 20.0, color);
        ui::label_at(out, name, cx - 4.0, cy, 16.0, color, (0.0, 0.5));
        if from > 0 && touched(a, from..to) {
            let (dx, dy) = (r.x + r.w - 9.0, r.y + 9.0);
            ui::shape(out, ShapeKind::Dot, dx, dy, 3.0, ui::GOLD);
        }
        hots.push((r, Edit::Tab(from)));
    }
    // 그 안의 쪽: 글자와 밑줄만
    let ty = y + GROUP_H + 8.0;
    if tabs.is_empty() {
        let ask = "마음에 드는 모습에서 시작해 보세요";
        let cy = ty + TAB_H / 2.0;
        ui::label_at(out, ask, x + w / 2.0, cy, 14.0, ui::DIM, (0.5, 0.5));
    }
    let tw = w / tabs.len().max(1) as f32;
    for (k, i) in tabs.enumerate() {
        let r = Rect::new(x + tw * k as f32, ty, tw, TAB_H);
        let on = i == state.tab;
        let color = match (on, r.contains(cursor)) {
            (true, _) => ui::GOLD,
            (_, true) => ui::CREAM,
            _ => ui::alpha(ui::CREAM, 0.62),
        };
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0 - 1.0);
        ui::label_at(out, TABS[i - 1].0, cx, cy, 14.5, color, (0.5, 0.5));
        let line = ui::alpha(ui::CREAM, 0.12);
        out.panels
            .push(Panel::new(r.x, r.y + r.h - 2.0, r.w, 1.0, line));
        if on {
            out.panels
                .push(Panel::new(r.x + 8.0, r.y + r.h - 3.5, r.w - 16.0, 3.0, ui::GOLD).round(1.5));
        }
        if touched(a, i..i + 1) {
            let half = ui::text_width(TABS[i - 1].0, 14.5) / 2.0;
            ui::shape(
                out,
                ShapeKind::Dot,
                cx + half + 5.0,
                cy - 7.0,
                2.5,
                ui::GOLD,
            );
        }
        hots.push((r, Edit::Tab(i)));
    }
    let top = y + HEAD_H;
    if state.tab == 0 {
        preset_cards(out, a.get(Field::Body), cursor, (x, top), w, &mut hots);
    } else if let Some(f) = state.colors {
        color_table(out, a, f, cursor, (x, top), w, &mut hots);
    } else {
        let all = pages(a, state, w);
        let page = state.page.min(all.len() - 1);
        let mut fy = top;
        for &f in &all[page] {
            field(out, a, f, &has, cursor, (x, fy), w, &mut hots);
            fy += field_height(a, f, w);
        }
        if all.len() > 1 {
            let py = top + BODY_H + 1.0;
            let label = format!("{} / {}", page + 1, all.len());
            ui::label_at(
                out,
                label,
                x + w / 2.0,
                py + 14.0,
                14.0,
                ui::CREAM,
                (0.5, 0.5),
            );
            for (name, dx, to) in [
                ("< 앞", -96.0, page.checked_sub(1)),
                ("다음 >", 96.0, Some(page + 1).filter(|p| *p < all.len())),
            ] {
                let Some(to) = to else { continue };
                let r = Rect::new(x + w / 2.0 + dx - 52.0, py, 104.0, 28.0);
                button(out, name, r, cursor);
                hots.push((r, Edit::Page(to)));
            }
        }
    }
    let foot = top + BODY_H + PAGE_H + 2.0;
    // 왼쪽은 걸음 되돌리기, 오른쪽은 한꺼번에 바꾸기
    let page = state.tab > 0;
    let buttons = [
        ("실행 취소", Edit::Undo, state.past.len > 0, true),
        ("다시 실행", Edit::Redo, state.next.len > 0, true),
        ("이 쪽 무작위", Edit::RandomTab, true, page),
        (
            "이 쪽 초기화",
            Edit::ResetTab,
            touched(a, state.tab..state.tab + 1),
            page,
        ),
        ("전체 무작위", Edit::Random, true, true),
        (
            "전체 초기화",
            Edit::Reset,
            touched(a, 1..TABS.len() + 1),
            true,
        ),
    ];
    let buttons = buttons.into_iter().filter(|b| b.3);
    let bw = (w + 6.0) / buttons.clone().count() as f32;
    for (i, (name, edit, ready, _)) in buttons.enumerate() {
        let r = Rect::new(x + i as f32 * bw, foot, bw - 6.0, 32.0);
        let hover = ready && r.contains(cursor);
        plate(out, r, false, hover, 16.0);
        let color = match (ready, hover) {
            (false, _) => ui::alpha(ui::CREAM, 0.28),
            (_, true) => ui::GOLD,
            _ => ui::CREAM,
        };
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        ui::label_at(out, name, cx, cy, 13.0, color, (0.5, 0.5));
        if ready {
            hots.push((r, edit));
        }
    }
    hots
}

/// 성별 고르기: 이름 줄 오른쪽에 늘 보이는 두 단추
pub fn genders(out: &mut Overlay, a: &Avatar, cursor: (f32, f32), r: Rect) -> [(Rect, Edit); 2] {
    let half = (r.w - 6.0) / 2.0;
    [0u8, 1].map(|n| {
        let b = Rect::new(r.x + n as f32 * (half + 6.0), r.y, half, r.h);
        let on = a.get(Field::Body) == n;
        plate(out, b, on, b.contains(cursor), 8.0);
        let color = if on { ui::GOLD } else { ui::CREAM };
        // 표: 동그라미에 아래 십자는 여성, 오른쪽 위 화살은 남성
        let (cx, cy) = (b.x + 22.0, b.y + b.h / 2.0);
        let mut bar = |x: f32, y: f32, w: f32, h: f32| {
            out.panels.push(Panel::new(x, y, w, h, color).round(1.0));
        };
        let c = if n == 0 {
            bar(cx - 1.1, cy + 1.0, 2.2, 10.0);
            bar(cx - 4.0, cy + 5.4, 8.0, 2.2);
            (cx, cy - 4.0)
        } else {
            bar(cx + 1.5, cy - 9.5, 8.0, 2.2);
            bar(cx + 7.3, cy - 9.5, 2.2, 8.0);
            for i in 0..5 {
                let d = i as f32 * 1.3;
                bar(cx + 2.0 + d, cy - 3.8 - d, 2.4, 2.4);
            }
            (cx - 1.5, cy + 2.0)
        };
        ui::shape(out, ShapeKind::Ring(0.3), c.0, c.1, 6.0, color);
        let name = ["여성", "남성"][n as usize];
        ui::label_at(out, name, b.x + 38.0, cy, 15.0, color, (0.0, 0.5));
        (b, Edit::Set(Field::Body, n))
    })
}

/// 단추 바탕: 고른 것은 금빛
fn plate(out: &mut Overlay, r: Rect, on: bool, hover: bool, round: f32) {
    let (fill, border) = if on {
        (ui::alpha(ui::GOLD, 0.10), ui::GOLD)
    } else {
        let edge = ui::alpha(ui::CREAM, if hover { 0.6 } else { 0.12 });
        ([0.03, 0.034, 0.05, 0.9], edge)
    };
    out.panels.push(
        Panel::new(r.x, r.y, r.w, r.h, fill)
            .round(round)
            .border(border, if on { 1.5 } else { 1.0 }),
    );
}

fn button(out: &mut Overlay, text: &str, r: Rect, cursor: (f32, f32)) {
    let hover = r.contains(cursor);
    plate(out, r, false, hover, r.h / 2.0);
    let color = if hover { ui::GOLD } else { ui::CREAM };
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    ui::label_at(out, text, cx, cy, 14.0, color, (0.5, 0.5));
}

/// 추천 모습: 이름과 주된 색 셋 (고른 성별의 것만)
fn preset_cards(
    out: &mut Overlay,
    body: u8,
    cursor: (f32, f32),
    (x, y): (f32, f32),
    w: f32,
    hots: &mut Vec<(Rect, Edit)>,
) {
    let cw = (w + 8.0) / 2.0;
    let all = presets().into_iter().enumerate();
    let mine = all.filter(|(_, (_, look))| look.get(Field::Body) == body);
    for (at, (i, (name, look))) in mine.enumerate() {
        let r = Rect::new(
            x + (at % 2) as f32 * cw,
            y + (at / 2) as f32 * 54.0,
            cw - 8.0,
            46.0,
        );
        let hover = r.contains(cursor);
        plate(out, r, false, hover, 10.0);
        ui::label_at(
            out,
            name,
            r.x + 14.0,
            r.y + 23.0,
            15.5,
            ui::CREAM,
            (0.0, 0.5),
        );
        for (k, f) in [Field::HairColor, Field::Eyes, Field::BottomColor]
            .into_iter()
            .enumerate()
        {
            let c = sample(f, look.get(f)).unwrap_or([0.1, 0.12, 0.2]);
            ui::shape(
                out,
                ShapeKind::Dot,
                r.x + r.w - 58.0 + k as f32 * 20.0,
                r.y + 23.0,
                8.0,
                [c[0], c[1], c[2], 1.0],
            );
        }
        hots.push((r, Edit::Preset(i)));
    }
}

/// 펼친 색 고르기: 이름 있는 색과 색상·톤 막대
fn color_table(
    out: &mut Overlay,
    a: &Avatar,
    f: Field,
    cursor: (f32, f32),
    (x, y): (f32, f32),
    w: f32,
    hots: &mut Vec<(Rect, Edit)>,
) {
    let r = Rect::new(x, y, 112.0, 30.0);
    button(out, "< 돌아가기", r, cursor);
    hots.push((r, Edit::Colors(None)));
    ui::label_at(
        out,
        f.label(),
        x + w / 2.0,
        y + 15.0,
        17.0,
        ui::CREAM,
        (0.5, 0.5),
    );
    let named = a.named(f);
    let now = a.get(f);
    let (row, pitch, row_h) = swatches(named as usize, w);
    let mut top = y + 40.0;
    for k in 0..named {
        let (c, l) = (k as usize % row, k as usize / row);
        let r = Rect::new(
            x + c as f32 * pitch,
            top + l as f32 * row_h,
            pitch - 4.0,
            pitch - 4.0,
        );
        swatch(out, r, sample(f, k), k == now, r.contains(cursor));
        hots.push((r, Edit::Set(f, k)));
    }
    top += (named as usize).div_ceil(row) as f32 * row_h + 14.0;
    // 색상 막대와 톤 막대: 끌면 바로 입혀 보인다
    let (hue, tone) = tone_of(a, f);
    let own = now >= named;
    let bars = [
        ("색상", GRID_COLS, hue, true),
        ("밝기 · 짙기", GRID_ROWS, tone, false),
    ];
    for (name, n, at, is_hue) in bars {
        ui::label_at(out, name, x, top + 8.0, 14.0, ui::DIM, (0.0, 0.5));
        let y = top + 22.0;
        let cell = w / n as f32;
        for k in 0..n {
            let index = if is_hue {
                tone * GRID_COLS + k
            } else {
                k * GRID_COLS + hue
            };
            let c = sample(f, named + index).unwrap_or([0.0; 3]);
            let r = Rect::new(x + k as f32 * cell, y, cell, 30.0);
            // 이웃한 색과 이어지게 다음 색으로 번진다
            out.panels.push(Panel::new(
                r.x,
                r.y,
                r.w + 0.5,
                r.h,
                [c[0], c[1], c[2], 1.0],
            ));
            let edit = if is_hue {
                Edit::Hue(f, k)
            } else {
                Edit::Tone(f, k)
            };
            hots.push((r, edit));
        }
        let on = Rect::new(x + at as f32 * cell, y - 4.0, cell, 38.0);
        out.panels.push(
            Panel::new(on.x, on.y, on.w, on.h, [0.0; 4])
                .round(5.0)
                .border(ui::alpha(ui::CREAM, if own { 1.0 } else { 0.35 }), 2.5),
        );
        top += 70.0;
    }
    // 지금 색을 크게
    let r = Rect::new(x, top + 4.0, w, 44.0);
    let c = sample(f, now);
    out.panels.push(
        Panel::new(r.x, r.y, r.w, r.h, {
            let c = c.unwrap_or([0.02, 0.022, 0.03]);
            [c[0], c[1], c[2], 1.0]
        })
        .round(10.0)
        .border(ui::alpha(ui::CREAM, 0.25), 1.0),
    );
    ui::label_at(
        out,
        a.name_of(f, now),
        x + w / 2.0,
        r.y + r.h + 16.0,
        12.5,
        ui::CREAM,
        (0.5, 0.5),
    );
}

/// 색 막대의 자리 (색상, 톤). 이름 있는 색을 쓰는 중이면 가장 비슷한 자리
fn tone_of(a: &Avatar, f: Field) -> (u8, u8) {
    let (named, now) = (a.named(f), a.get(f));
    let i = match now.checked_sub(named) {
        Some(i) => i,
        None => {
            let c = color_of(f, now).unwrap_or([0.3; 3]);
            (0..GRID_COLS * GRID_ROWS)
                .min_by(|p, q| {
                    let off = |i: &u8| {
                        let g = crate::components::grid(*i);
                        (0..3)
                            .map(|k| (g[k].sqrt() - c[k].sqrt()).powi(2))
                            .sum::<f32>()
                    };
                    off(p).total_cmp(&off(q))
                })
                .unwrap_or(0)
        }
    };
    (i % GRID_COLS, i / GRID_COLS)
}

/// 항목 하나: 막대, 색, 모양 단추 가운데 하나
#[allow(clippy::too_many_arguments)]
fn field(
    out: &mut Overlay,
    a: &Avatar,
    f: Field,
    has: &impl Fn(ItemId) -> bool,
    cursor: (f32, f32),
    (x, y): (f32, f32),
    w: f32,
    hots: &mut Vec<(Rect, Edit)>,
) {
    let now = a.get(f);
    if f.slides() {
        slider(out, a, f, cursor, (x, y), w, hots);
        return;
    }
    ui::label_at(out, f.label(), x, y + 9.0, 14.5, ui::DIM, (0.0, 0.5));
    let top = y + LABEL_H;
    if f.colors().is_some() {
        // 마우스를 올린 색의 이름, 없으면 지금 고른 것
        let mut label = a.name_of(f, now);
        let named = a.named(f);
        let (row, pitch, row_h) = swatches(named as usize + 1, w);
        let size = pitch - 4.0;
        for k in 0..=named {
            let (c, l) = (k as usize % row, k as usize / row);
            let r = Rect::new(x + c as f32 * pitch, top + l as f32 * row_h, size, size);
            let hover = r.contains(cursor);
            if k < named {
                if hover {
                    label = a.name_of(f, k);
                }
                swatch(out, r, sample(f, k), k == now, hover);
                hots.push((r, Edit::Set(f, k)));
                continue;
            }
            // 마지막 칸: 색상표 펼치기 (직접 고른 색이 있으면 그 색)
            if hover {
                label = "더 많은 색";
            }
            let own = (now >= named).then(|| sample(f, now)).flatten();
            swatch(
                out,
                r,
                own.or(Some([0.05, 0.055, 0.08])),
                own.is_some(),
                hover,
            );
            let (cx, cy) = (r.x + size / 2.0, r.y + size / 2.0);
            ui::label_at(out, "+", cx, cy, size * 0.62, ui::CREAM, (0.5, 0.5));
            hots.push((r, Edit::Colors(Some(f))));
        }
        ui::label_at(out, label, x + w, y + 9.0, 14.0, ui::CREAM, (1.0, 0.5));
        return;
    }
    let row = chips(a, f);
    let cw = (w + CHIP_GAP) / row as f32;
    for (at, k) in a.order(f).into_iter().enumerate() {
        let (c, l) = (at % row, at / row);
        let r = Rect::new(
            x + c as f32 * cw,
            top + l as f32 * (CHIP_H + CHIP_GAP),
            cw - CHIP_GAP,
            CHIP_H,
        );
        let on = k == now;
        let hover = r.contains(cursor);
        let locked = a.needs(f, k).is_some_and(|i| !has(i));
        plate(out, r, on, hover, 9.0);
        let color = match (on, locked) {
            (true, false) => ui::GOLD,
            (_, true) => ui::DIM,
            _ => ui::CREAM,
        };
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let up = if locked { 6.0 } else { 0.0 };
        ui::label_at(out, a.name_of(f, k), cx, cy - up, 14.0, color, (0.5, 0.5));
        if locked {
            ui::label_at(out, "옷가게", cx, cy + 9.0, 10.5, ui::GOLD, (0.5, 0.5));
        }
        hots.push((r, Edit::Set(f, k)));
    }
}

/// 막대: 가운데가 원래 모습, 양쪽으로 쉰 칸씩
fn slider(
    out: &mut Overlay,
    look: &Avatar,
    f: Field,
    cursor: (f32, f32),
    (x, y): (f32, f32),
    w: f32,
    hots: &mut Vec<(Rect, Edit)>,
) {
    let now = percent(look.get(f));
    let cy = y + 18.0;
    ui::label_at(out, f.label(), x, cy, 15.0, ui::CREAM, (0.0, 0.5));
    let left = x + TRACK_X;
    let track = w - TRACK_X - TRACK_END;
    let cell = track / (2 * REACH as i32 + 1) as f32;
    let center = |at: i8| left + (at as f32 + REACH as f32 + 0.5) * cell;
    // 한 칸씩 옮기는 단추
    for (sign, cx, by) in [("-", left - 20.0, -1), ("+", left + track + 20.0, 1)] {
        let r = Rect::new(cx - 14.0, cy - 14.0, 28.0, 28.0);
        let hover = r.contains(cursor);
        plate(out, r, false, hover, 14.0);
        let color = if hover { ui::GOLD } else { ui::CREAM };
        ui::label_at(out, sign, cx, cy, 17.0, color, (0.5, 0.5));
        hots.push((r, Edit::Nudge(f, by)));
    }
    let hover = Rect::new(left, cy - 16.0, track, 32.0).contains(cursor);
    out.panels
        .push(Panel::new(left, cy - 4.0, track, 8.0, ui::alpha(ui::CREAM, 0.14)).round(4.0));
    // 가운데에서 지금 자리까지 채운다
    let (a, b) = (center(0).min(center(now)), center(0).max(center(now)));
    out.panels
        .push(Panel::new(a, cy - 4.0, b - a, 8.0, ui::alpha(ui::GOLD, 0.8)).round(4.0));
    let mark = ui::alpha(ui::CREAM, 0.4);
    out.panels
        .push(Panel::new(center(0) - 1.0, cy - 9.0, 2.0, 18.0, mark));
    let r = if hover { 12.0 } else { 10.5 };
    ui::shape(out, ShapeKind::Dot, center(now), cy, r + 1.5, ui::INK);
    ui::shape(out, ShapeKind::Dot, center(now), cy, r, ui::GOLD);
    // 끝의 뜻: 그쪽으로 옮긴 만큼 밝게
    let words = ends(f);
    for (word, at, pivot, on) in [
        (words.0, left, 0.0, now < 0),
        (words.1, left + track, 1.0, now > 0),
    ] {
        let color = if on {
            ui::GOLD
        } else {
            ui::alpha(ui::CREAM, 0.7)
        };
        ui::label_at(out, word, at, cy + 20.0, 13.0, color, (pivot, 0.5));
    }
    let text = match now {
        // 등신은 숫자보다 지금 몇 등신인지가 궁금하다
        _ if f == Field::Heads => format!("{:.1}등신", crate::figure::heads(look)),
        0 => "0".to_string(),
        n => format!("{n:+}"),
    };
    let value = x + w - 62.0;
    let color = if now == 0 { ui::DIM } else { ui::CREAM };
    ui::label_at(out, text, value, cy, 14.5, color, (0.5, 0.5));
    if now != 0 {
        let r = Rect::new(x + w - 40.0, cy - 13.0, 40.0, 26.0);
        let color = if r.contains(cursor) {
            ui::GOLD
        } else {
            ui::DIM
        };
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        ui::label_at(out, "처음", cx, cy, 13.0, color, (0.5, 0.5));
        hots.push((r, Edit::Zero(f)));
    }
    for at in -REACH..=REACH {
        let r = Rect::new(center(at) - cell / 2.0, cy - 16.0, cell, 30.0);
        hots.push((r, Edit::Set(f, at_percent(at))));
    }
}

fn seed() -> u64 {
    let mut seed = [0; 8];
    let _ = terrive_platform::os::random_bytes(&mut seed);
    u64::from_le_bytes(seed)
}

/// 누른 것을 외형에 적용한다
pub fn apply(edit: Edit, a: &mut Avatar, state: &mut State, has: impl Fn(ItemId) -> bool) {
    // 막대를 끄는 동안은 잡기 전 모습 하나만 남긴다
    let before = *a;
    if !state.grab.is_some_and(|g| g.holds(&edit)) {
        state.held = Some(before);
    }
    if !matches!(edit, Edit::Undo | Edit::Redo) {
        change(edit, a, state, has);
        if *a != before
            && let Some(look) = state.held.take()
        {
            state.past.push(look);
            state.next.len = 0;
        }
        return;
    }
    let State { past, next, .. } = state;
    let (from, to) = match edit {
        Edit::Undo => (past, next),
        _ => (next, past),
    };
    if let Some(look) = from.pop() {
        to.push(before);
        *a = look;
    }
}

fn change(edit: Edit, a: &mut Avatar, state: &mut State, has: impl Fn(ItemId) -> bool) {
    match edit {
        Edit::Tab(t) => {
            *state = State {
                past: state.past,
                next: state.next,
                ..State::at(t)
            }
        }
        Edit::Nudge(f, by) => {
            let to = (percent(a.get(f)) + by).clamp(-REACH, REACH);
            a.choose(f, at_percent(to));
        }
        Edit::Zero(f) => a.choose(f, 0),
        Edit::Undo | Edit::Redo => {}
        Edit::ResetTab => {
            for &f in state.fields() {
                if f != Field::Body {
                    a.choose(f, 0);
                }
            }
        }
        Edit::Page(p) => state.page = p,
        Edit::Colors(f) => state.colors = f,
        Edit::Set(f, n) => {
            a.choose(f, n);
            state.grab = f.slides().then_some(Grab::Amount(f));
        }
        Edit::Hue(f, col) => {
            a.choose(f, a.named(f) + tone_of(a, f).1 * GRID_COLS + col);
            state.grab = Some(Grab::Hue(f));
        }
        Edit::Tone(f, row) => {
            a.choose(f, a.named(f) + row * GRID_COLS + tone_of(a, f).0);
            state.grab = Some(Grab::Tone(f));
        }
        Edit::Preset(i) => {
            if let Some((_, look)) = presets().into_iter().nth(i) {
                *a = look;
            }
        }
        Edit::Random => *a = a.random(seed(), has),
        Edit::RandomTab => {
            let other = a.random(seed(), has);
            for &f in state.fields() {
                if f != Field::Body {
                    a.choose(f, other.get(f));
                }
            }
        }
        Edit::Reset => *a = Avatar::default().with(Field::Body, a.get(Field::Body)),
    }
}

/// 이 쪽을 고칠 때 볼 곳: (바라보는 높이, 거리). 높이는 체형을 따라간다
pub fn view(state: &State, a: &Avatar) -> (f32, f32) {
    let name = state.tab.checked_sub(1).map_or("", |i| TABS[i].0);
    let (y, d) = match name {
        "인상" | "얼굴형" => (1.30, 1.05),
        "눈 모양" | "눈동자" | "눈썹" => (1.31, 0.9),
        "코" | "입" | "수염" | "화장" | "점·스티커" => (1.29, 0.95),
        "머리 모양" | "묶음·덧머리" | "머리 색" => (1.25, 1.6),
        "목과 어깨" => (1.14, 1.35),
        "가슴과 등" => (1.05, 1.5),
        "허리와 골반" => (0.88, 1.6),
        "팔과 손" => (0.99, 1.55),
        "다리와 발" => (0.42, 2.0),
        "상의" => (1.08, 1.8),
        "하의" => (0.60, 2.0),
        "겉옷" => (0.98, 2.3),
        "양말과 신발" => (0.25, 1.5),
        "모자·안경" => (1.33, 1.5),
        "장신구" | "목도리·가방" => (1.15, 1.7),
        "날개·꼬리" => (1.05, 2.1),
        // 추천, 체형, 비율. 온몸: 키가 크면 그만큼 물러선다
        _ => (0.86, 3.3 * (crate::figure::level(a, 1.50) / 1.55).max(1.0)),
    };
    (crate::figure::level(a, y), d)
}

/// 고른 것 가운데 알려 줄 말
pub fn hint(a: &Avatar, has: impl Fn(ItemId) -> bool) -> Option<&'static str> {
    if a.allowed(has) != *a {
        Some("옷가게 물건은 사기 전까지 입혀 보기만 할 수 있어요")
    } else if a.part(Field::Back) == "backpack" && crate::character::hair_covers_bag(a) {
        Some("책가방은 긴 머리와 겹쳐서 보이지 않아요")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use terrive_shared::avatar::tab_of;

    /// 쪽마다 모든 장을 넘겨 보면 모든 항목의 모든 선택을 누를 수 있고, 단추가 판을 넘지 않는다
    #[test]
    fn every_choice_can_be_clicked_and_every_page_fits() {
        let w = WIDTH;
        assert!(height() < 560.0, "{}", height());
        for body in 0..2 {
            let mut a = Avatar::default().with(Field::Body, body);
            for f in [
                Field::Head,
                Field::Glasses,
                Field::Back,
                Field::Outer,
                Field::Wings,
                Field::Tail,
                Field::Ears,
                Field::Pattern,
            ] {
                a = a.with(f, 1);
            }
            for tab in 0..=TABS.len() {
                let state = State::at(tab);
                let mut seen: Vec<(Rect, Edit)> = Vec::new();
                let mut see = |state: &State| {
                    let mut out = Overlay::default();
                    let hots = draw(&mut out, &a, state, |_| false, (0.0, 0.0), (0.0, 0.0), w);
                    for (r, e) in &hots {
                        assert!(r.x >= -0.1 && r.x + r.w <= w + 1.0, "{e:?}");
                        assert!(r.y + r.h <= height() + 1.0, "{e:?}");
                    }
                    // 누르는 곳끼리 겹치지 않는다 (막대의 칸은 서로 붙어 있다)
                    let cards = hots.iter().filter(|(_, e)| {
                        !matches!(e, Edit::Set(..) | Edit::Hue(..) | Edit::Tone(..))
                    });
                    let cards: Vec<_> = cards.collect();
                    for (i, (a, e)) in cards.iter().enumerate() {
                        for (b, f) in &cards[..i] {
                            let apart = a.x + a.w <= b.x + 0.1
                                || b.x + b.w <= a.x + 0.1
                                || a.y + a.h <= b.y + 0.1
                                || b.y + b.h <= a.y + 0.1;
                            assert!(apart, "{e:?}와 {f:?}");
                        }
                    }
                    seen.extend(hots);
                };
                for page in 0..pages(&a, &state, w).len() {
                    see(&State { page, ..state });
                }
                for &f in state.fields().iter().filter(|f| f.colors().is_some()) {
                    see(&State {
                        colors: Some(f),
                        ..state
                    });
                }
                for &f in state.fields() {
                    if f == Field::Body {
                        continue;
                    }
                    if f.slides() {
                        for p in -REACH..=REACH {
                            let e = Edit::Set(f, at_percent(p));
                            assert!(seen.iter().any(|(_, s)| *s == e), "{f:?} {p}");
                        }
                        continue;
                    }
                    let named = a.named(f);
                    for n in 0..a.count(f) {
                        // 색상표의 색은 두 막대로 고른다
                        let own = f.colors().is_some() && n >= named;
                        let found = if own {
                            let (col, row) = ((n - named) % GRID_COLS, (n - named) / GRID_COLS);
                            let has = |e| seen.iter().any(|(_, s)| *s == e);
                            has(Edit::Hue(f, col)) && has(Edit::Tone(f, row))
                        } else {
                            seen.iter().any(|(_, e)| *e == Edit::Set(f, n))
                        };
                        assert_eq!(found, a.count(f) > 1, "{f:?} {n}");
                    }
                }
            }
        }
    }

    /// 막대는 누른 채 옆으로 끌면 따라온다
    #[test]
    fn sliders_follow_the_cursor() {
        let mut a = Avatar::default();
        let mut state = State::at(tab_of(Field::Chin));
        let mut out = Overlay::default();
        let hots = draw(
            &mut out,
            &a,
            &state,
            |_| false,
            (0.0, 0.0),
            (0.0, 0.0),
            WIDTH,
        );
        assert_eq!(state.drag(hots.iter().copied(), WIDTH - TRACK_END), None);
        apply(Edit::Set(Field::Chin, 0), &mut a, &mut state, |_| false);
        let e = state.drag(hots.iter().copied(), WIDTH - TRACK_END).unwrap();
        assert_eq!(e, Edit::Set(Field::Chin, at_percent(REACH)));
        state.release();
        assert_eq!(state.drag(hots.iter().copied(), WIDTH - TRACK_END), None);
    }

    /// 한 칸씩 옮기기, 가운데로, 한꺼번에 바꾼 것 되돌리기
    #[test]
    fn small_steps_and_undo() {
        let f = Field::Deltoid;
        let mut a = Avatar::default();
        let mut state = State::at(tab_of(f));
        let mut go = |e, a: &mut Avatar| apply(e, a, &mut state, |_| false);
        go(Edit::Nudge(f, 1), &mut a);
        go(Edit::Nudge(f, 1), &mut a);
        assert_eq!(percent(a.get(f)), 2);
        go(Edit::Set(f, at_percent(-REACH)), &mut a);
        go(Edit::Nudge(f, -1), &mut a);
        assert_eq!(percent(a.get(f)), -REACH);
        let before = a;
        go(Edit::Reset, &mut a);
        go(Edit::Tab(3), &mut a);
        assert_ne!(a, before);
        go(Edit::Undo, &mut a);
        assert_eq!(a, before);
        go(Edit::Redo, &mut a);
        assert_ne!(a, before);
        go(Edit::Undo, &mut a);
        go(Edit::Zero(f), &mut a);
        assert_eq!(a.get(f), 0);
    }

    /// 막대를 끈 것은 몇 칸이든 한 걸음이고, 새로 바꾸면 다시 실행은 사라진다
    #[test]
    fn a_drag_is_one_step() {
        let f = Field::Waist;
        let start = Avatar::default();
        let mut a = start;
        let mut state = State::at(tab_of(f));
        // 제자리를 눌러 잡은 다음 끈다
        for p in 0..20 {
            apply(Edit::Set(f, at_percent(p)), &mut a, &mut state, |_| false);
        }
        state.release();
        let dragged = a;
        apply(Edit::Nudge(f, 1), &mut a, &mut state, |_| false);
        for want in [dragged, start, start] {
            apply(Edit::Undo, &mut a, &mut state, |_| false);
            assert_eq!(a, want);
        }
        apply(Edit::Redo, &mut a, &mut state, |_| false);
        assert_eq!(a, dragged);
        apply(Edit::Nudge(f, 1), &mut a, &mut state, |_| false);
        let now = a;
        apply(Edit::Redo, &mut a, &mut state, |_| false);
        assert_eq!(a, now);
        // 이 쪽만 처음으로, 오래된 걸음은 버린다
        apply(Edit::ResetTab, &mut a, &mut state, |_| false);
        assert_eq!(a, start);
        for _ in 0..STEPS * 2 {
            apply(Edit::Random, &mut a, &mut state, |_| false);
        }
        assert_eq!(state.past.len, STEPS);
    }

    /// 바퀴는 장을 넘기고 끝에서 멈춘다. 막대마다 끝의 뜻이 있다
    #[test]
    fn the_wheel_turns_pages() {
        let a = Avatar::default();
        let mut state = (1..=TABS.len())
            .map(State::at)
            .find(|s| pages(&a, s, WIDTH).len() > 1)
            .expect("여러 장인 쪽이 있다");
        let last = pages(&a, &state, WIDTH).len() - 1;
        assert!(last > 0);
        for _ in 0..9 {
            state.flip(&a, -1.0);
        }
        assert_eq!(state.page, last);
        for _ in 0..9 {
            state.flip(&a, 1.0);
        }
        assert_eq!(state.page, 0);
        for f in Field::ALL.into_iter().filter(|f| f.slides()) {
            assert_ne!(ends(f).0, "적게", "{f:?}");
        }
    }

    /// 색상 막대와 톤 막대는 서로를 건드리지 않고, 이름 있는 색에서 시작해도 비슷한 색부터다
    #[test]
    fn color_bars_move_one_thing_at_a_time() {
        let f = Field::OutfitColor;
        let mut a = Avatar::default().with(f, 1);
        let mut state = State::at(tab_of(f));
        let (hue, tone) = tone_of(&a, f);
        apply(Edit::Tone(f, 2), &mut a, &mut state, |_| false);
        assert_eq!(tone_of(&a, f), (hue, 2));
        apply(Edit::Hue(f, 9), &mut a, &mut state, |_| false);
        assert_eq!(tone_of(&a, f), (9, 2));
        apply(Edit::Hue(f, hue), &mut a, &mut state, |_| false);
        apply(Edit::Tone(f, tone), &mut a, &mut state, |_| false);
        let off: f32 = (0..3)
            .map(|k| (color_of(f, 1).unwrap()[k] - color_of(f, a.get(f)).unwrap()[k]).abs())
            .sum();
        assert!(off < 0.5, "{off}");
    }

    /// 한 쪽만 무작위로 바꾸면 다른 쪽은 그대로다
    #[test]
    fn random_tab_leaves_the_rest() {
        for tab in 1..=TABS.len() {
            let mut a = Avatar::default();
            let mut state = State::at(tab);
            apply(Edit::RandomTab, &mut a, &mut state, |_| false);
            for f in Field::ALL {
                if !state.fields().contains(&f) {
                    assert_eq!(a.get(f), 0, "{tab} {f:?}");
                }
            }
        }
    }
}
