//! 화면 위 정보: 머리 위 이름표와 말풍선, 왼쪽 위 상태 표시, 아래 조작 안내.

use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_render::{Anchor, Icon, Overlay, Panel, Rgba, Text};

use crate::ui;
use terrive_shared::components::Pose;
use terrive_shared::components::{InZone, Transform};
use terrive_shared::items::format_coins;
use terrive_shared::map::{OUTDOOR, SeatKind, SharedMap, ZoneId, horizontal_distance};
use terrive_shared::work::{self, WorkDay, format_clock, format_duration};

use crate::actions::{ActionState, Window};
use crate::chat::{ChatState, LINE_FADE_SECS};
use crate::components::{ChatBubble, DisplayName, LocalPlayer};

/// 이름표 높이 (캐릭터 발 기준, m)
const HEAD_TOP: f32 = 2.25;

const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];
const INK: Rgba = [0.05, 0.05, 0.10, 1.0];
const ME: Rgba = [1.0, 0.92, 0.45, 1.0];
const BUBBLE: Rgba = [1.0, 1.0, 1.0, 0.92];

/// 왼쪽 위 상태 표시에 들어갈 내용
pub struct Status<'a> {
    pub place: &'a str,
    /// 날씨 이름 (맑음·흐림·비·눈)
    pub weather: &'a str,
    pub day: u64,
    pub hour: f64,
    /// 근무 상태 (오프라인이면 None)
    pub work: Option<String>,
    pub network: &'a str,
    /// 놀이 소식 (축제 중, 운동장 점수 등). 줄마다 하나.
    pub play: Vec<String>,
}

/// 서버가 알려 준 오늘 근무 기록
#[derive(Default)]
pub struct WorkView {
    pub today: WorkDay,
    pub working: bool,
    pub known: bool,
}

/// 달리기 순위표는 출발 깃발 가까이에서만 보인다
const BOARD_DISTANCE: f32 = 9.0;

/// 왼쪽 위에 보여 줄 근무 상태 한 줄
pub fn work_line(view: &WorkView, hour: f64) -> Option<String> {
    if !view.known {
        return None;
    }
    let w = &view.today;
    let summary = format!(
        "오늘 {} · +{}코인",
        format_duration(w.worked_seconds),
        format_coins(w.earned)
    );
    Some(match (w.clock_in, w.clock_out) {
        _ if view.working => format!("근무 중 · {summary}"),
        (None, _) if hour < work::WORK_END_HOUR => format!(
            "출근 전 · 근무 {}:00~{}:00",
            work::WORK_START_HOUR as u32,
            work::WORK_END_HOUR as u32
        ),
        (None, _) => "오늘은 쉬는 날".to_string(),
        (Some(_), Some(out)) => format!("퇴근 {} · {summary}", format_clock(out)),
        (Some(t), None) => format!(
            "출근 {}{} · {summary}",
            format_clock(t),
            if w.late() { " (지각)" } else { "" }
        ),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn build(
    world: &World,
    zone: ZoneId,
    screen: (f32, f32),
    status: &Status,
    chat: &ChatState,
    actions: &ActionState,
    out: &mut Overlay,
) {
    out.clear();
    let here = |e| world.get::<InZone>(e).copied().unwrap_or_default().0 == zone;

    // 건물 간판 (바깥에서, 가까운 것만)
    let map = world.resource::<SharedMap>();
    let me = world
        .query2::<LocalPlayer, Transform>()
        .map(|(_, _, t)| t.position)
        .next()
        .unwrap_or(Vec3::ZERO);
    if let Some(ground) = world.try_resource::<crate::ground::GroundView>() {
        crate::ground::labels(ground, zone, me, &mut out.texts);
    }
    if zone == OUTDOOR {
        // 간판: 건물 문 위·가판대에 걸린 판 앞면에 쓴 이름
        let eye = world
            .try_resource::<crate::camera::OrbitCamera>()
            .map_or(me + Vec3::Y * 1.6, |c| c.camera().position);
        for sign in crate::signs::all(map) {
            crate::signs::texts(&sign, eye, &mut out.texts);
        }
        // 달리기 출발 깃발 위 순위표
        let start = terrive_shared::race::START + Vec3::Y * 3.4;
        if horizontal_distance(start, me) <= BOARD_DISTANCE {
            let lines = crate::race::board_lines(world.resource::<crate::race::RaceView>());
            let count = lines.len();
            for (i, line) in lines.into_iter().enumerate() {
                let mut t = Text::new(
                    line,
                    Anchor::World {
                        position: start,
                        lift: 26.0 * (count - i) as f32,
                    },
                    if i == 0 { 17.0 } else { 15.0 },
                    [1.0, 1.0, 1.0, 1.0],
                );
                t.background = Some([0.15, 0.18, 0.25, 0.85]);
                t.pivot = (0.5, 0.5);
                out.texts.push(t);
            }
        }
    }

    // 이야기하는 동안에는 창에 이름과 말이 다 있으므로 두 사람의 이름표와 말풍선을 감춘다
    let partner = crate::talking::partner(world, actions.window).map(|(e, _)| e);
    let hushed = |e| partner == Some(e) || partner.is_some() && world.has::<LocalPlayer>(e);
    for (e, t, name) in world.query2::<Transform, DisplayName>() {
        if !here(e) || name.0.is_empty() || hushed(e) {
            continue;
        }
        // 이름표: 그 사람 모델의 머리 위
        let top = world
            .get::<crate::components::CharacterLook>(e)
            .and_then(|look| {
                world
                    .try_resource::<crate::models::Models>()
                    .and_then(|m| m.rig_for(look))
                    .map(|r| {
                        crate::figure::Figure::of(&look.avatar).level(&r.pivots, r.height) + 0.3
                    })
            })
            .unwrap_or(HEAD_TOP);
        // 앉거나 엎드리면 머리가 내려온 만큼 이름표도 내린다
        let low = world
            .get::<crate::components::WalkAnim>(e)
            .and_then(|a| a.blend)
            .map_or(0.0, |b| {
                b.sit * 0.22 + b.ground * 0.42 + b.lie * 0.6 + b.crouch * 0.24 + b.prone * 0.6
            })
            .min(0.6);
        let head = t.position + Vec3::Y * top * (1.0 - low);
        let mut tag = Text::new(
            name.0.clone(),
            Anchor::World {
                position: head,
                lift: 0.0,
            },
            17.0,
            if world.has::<LocalPlayer>(e) {
                ME
            } else {
                WHITE
            },
        );
        tag.outline = Some(INK);
        tag.pivot = (0.5, 1.0);
        out.texts.push(tag);

        // 낚시: 물고기가 물면 머리 위에 느낌표
        if world.has::<crate::components::FishBite>(e) {
            let mut mark = Text::new(
                "!",
                Anchor::World {
                    position: head,
                    lift: 26.0,
                },
                44.0,
                [1.0, 0.82, 0.15, 1.0],
            );
            mark.outline = Some(INK);
            mark.pivot = (0.5, 1.0);
            out.texts.push(mark);
        }

        if let Some(b) = world.get::<ChatBubble>(e) {
            let mut bubble = Text::new(
                b.text.clone(),
                Anchor::World {
                    position: head,
                    lift: 24.0,
                },
                17.0,
                // 사라지기 직전 1초 동안 흐려진다
                [INK[0], INK[1], INK[2], b.remaining.min(1.0)],
            );
            bubble.background = Some([
                BUBBLE[0],
                BUBBLE[1],
                BUBBLE[2],
                BUBBLE[3] * b.remaining.min(1.0),
            ]);
            bubble.pivot = (0.5, 1.0);
            bubble.max_width = Some(260.0);
            out.texts.push(bubble);
        }
    }

    let (w, h) = screen;
    let bindings = world
        .try_resource::<crate::input::Input>()
        .map(|i| i.bindings.clone())
        .unwrap_or_default();
    let key = |c: crate::controls::Control| bindings.key(c).name().to_string();
    use crate::controls::Control;

    // 왼쪽 위: 미니맵 아래에 장소·시각·날씨, 그 아래 할 일 목록
    let top = crate::minimap::status_top(zone);
    let x0 = 22.0;
    ui::band(out, x0 - 6.0, top - 6.0, 250.0, 68.0, 0.8);
    out.icon(Icon::Pin, x0 + 8.0, top + 10.0, 17.0, ui::GOLD);
    ui::label_at(
        out,
        status.place,
        x0 + 22.0,
        top + 10.0,
        16.0,
        ui::CREAM,
        (0.0, 0.5),
    );
    let minutes = ((status.hour.fract()) * 60.0) as u32;
    let clock = format!(
        "{}일차 {} {:02}:{:02}",
        status.day + 1,
        terrive_shared::season::Season::of(status.day).name(),
        status.hour as u32,
        minutes
    );
    out.icon(Icon::Clock, x0 + 8.0, top + 33.0, 13.0, ui::DIM);
    ui::label_at(
        out,
        &clock,
        x0 + 22.0,
        top + 33.0,
        13.0,
        ui::DIM,
        (0.0, 0.5),
    );
    let wx = x0 + 30.0 + ui::text_width(&clock, 13.0);
    out.icon(weather_icon(status.weather), wx, top + 33.0, 14.0, ui::DIM);
    ui::label_at(
        out,
        status.weather,
        wx + 11.0,
        top + 33.0,
        13.0,
        ui::DIM,
        (0.0, 0.5),
    );
    ui::label_at(
        out,
        status.network,
        x0 + 2.0,
        top + 52.0,
        11.0,
        ui::alpha(ui::DIM, 0.85),
        (0.0, 0.5),
    );

    let mut tasks: Vec<String> = Vec::new();
    // 가야 할 곳: 할 일과 거리, 같은 구역이면 그 자리에 표지
    if let Some(goal) = crate::guide::goal(world) {
        let far = goal
            .target
            .filter(|(z, _)| *z == zone)
            .map(|(_, p)| horizontal_distance(p, me));
        let title = match far {
            Some(d) => format!("{} ({d:.0}m)", goal.title),
            None => goal.title,
        };
        tasks.push(format!("{title} · {}", goal.detail));
        if let (Some((_, p)), Some(d)) = (goal.target, far)
            && d > 3.0
        {
            let mut t = Text::new(
                format!("여기! {d:.0}m"),
                Anchor::World {
                    position: p + Vec3::Y * 2.7,
                    lift: 0.0,
                },
                15.0,
                INK,
            );
            t.background = Some([ui::GOLD[0], ui::GOLD[1], ui::GOLD[2], 0.92]);
            t.pivot = (0.5, 1.0);
            out.texts.push(t);
        }
    }
    if let Some(work) = &status.work {
        tasks.push(work.clone());
    }
    if let Some(n) = meeting_size(world) {
        tasks.push(format!("회의 중 · {n}명"));
    }
    tasks.extend(status.play.iter().cloned());
    let mut ty = top + 70.0;
    for task in &tasks {
        // "제목 · 내용" → 제목은 금빛, 내용은 아래 작은 글씨
        let (head, rest) = task.split_once(" · ").unwrap_or((task.as_str(), ""));
        let rows = if rest.is_empty() { 1.0 } else { 2.0 };
        let bh = 10.0 + rows * 18.0;
        let bw = (ui::text_width(head, 14.0) + 50.0)
            .max(ui::text_width(rest, 12.0) + 50.0)
            .max(290.0);
        ui::band(out, x0 - 6.0, ty, bw, bh, 1.0);
        ui::bullet(out, x0 + 6.0, ty + 14.0);
        ui::label_at(out, head, x0 + 18.0, ty + 14.0, 14.0, ui::GOLD, (0.0, 0.5));
        if !rest.is_empty() {
            ui::label_at(out, rest, x0 + 18.0, ty + 32.0, 12.0, ui::CREAM, (0.0, 0.5));
        }
        ty += bh + 6.0;
    }

    // 왼쪽 아래: 대화 기록과 입력창
    let chat_x = 22.0;
    let field_w = (w * 0.36).max(320.0);
    let mut y = h - 30.0;
    if chat.typing {
        out.panels.push(
            Panel::new(
                chat_x - 6.0,
                h - 52.0,
                field_w,
                34.0,
                ui::alpha(ui::INK, 0.85),
            )
            .round(17.0)
            .border(ui::alpha(ui::GOLD, 0.5), 1.0),
        );
        out.icon(Icon::Chat, chat_x + 12.0, h - 35.0, 16.0, ui::GOLD);
        ui::label_at(
            out,
            format!("{}{}{}|", chat.target.label(), chat.buffer, chat.preedit),
            chat_x + 28.0,
            h - 35.0,
            15.0,
            ui::CREAM,
            (0.0, 0.5),
        );
        y -= 30.0;
    }
    for entry in chat.log.iter().rev() {
        let fade = if chat.typing {
            1.0
        } else {
            (1.0 - (entry.age - LINE_FADE_SECS) / 2.0).clamp(0.0, 1.0)
        };
        if fade <= 0.0 {
            continue;
        }
        y -= 24.0;
        let name = format!("{}  ", entry.name);
        let nw = ui::text_width(&name, 14.0);
        out.panels.push(
            Panel::new(
                chat_x - 6.0,
                y - 2.0,
                field_w,
                22.0,
                ui::alpha(ui::INK, 0.5 * fade),
            )
            .round(6.0)
            .fade(1.0, 0.6, 0.0),
        );
        ui::label(
            out,
            name,
            chat_x,
            y,
            14.0,
            ui::alpha(
                if entry.mine {
                    ui::GOLD
                } else {
                    [0.35, 0.62, 1.0, 1.0]
                },
                fade,
            ),
        );
        ui::label(
            out,
            entry.text.clone(),
            chat_x + nw,
            y,
            14.0,
            ui::alpha(ui::CREAM, fade),
        );
    }

    // 알림: 위 가운데 띠
    if let Some((notice, _)) = &actions.notice {
        let nw = ui::text_width(notice, 16.0) + 160.0;
        ui::band_center(out, w / 2.0, h * 0.2, nw, 38.0);
        ui::ornament(
            out,
            w / 2.0 - nw * 0.35,
            h * 0.2,
            nw * 0.7,
            ui::alpha(ui::GOLD, 0.6),
        );
        ui::label_at(
            out,
            notice.clone(),
            w / 2.0,
            h * 0.2 + 20.0,
            16.0,
            ui::CREAM,
            (0.5, 0.5),
        );
    }
    // 상호작용: 화면 가운데 오른쪽에 키 + 할 일
    if let Some(prompt) = actions.prompt
        && !chat.typing
        && actions.window == Window::None
    {
        let text = prompt
            .trim_start_matches("F ")
            .replace("(I)", &format!("({})", key(Control::Bag)));
        let (px, py) = (w * 0.6, h * 0.56);
        ui::band(
            out,
            px - 8.0,
            py - 18.0,
            ui::text_width(&text, 16.0) + 120.0,
            36.0,
            1.0,
        );
        let kw = ui::keycap(out, &key(Control::Interact), px, py - 11.0, 14.0);
        ui::label_at(out, text, px + kw + 12.0, py, 16.0, ui::CREAM, (0.0, 0.5));
    }

    // 오른쪽 아래: 자주 쓰는 동작 단추 (이야기하는 동안에는 창에 자리를 내준다)
    if !chat.typing && partner.is_none() && bindings.is(crate::controls::Opt::Hints) {
        let (jx, jy) = (w - 62.0, h - 66.0);
        ui::icon_button(
            out,
            Icon::Jump,
            jx,
            jy,
            30.0,
            Some(&key(Control::Jump)),
            false,
        );
        ui::icon_button(
            out,
            Icon::Run,
            jx - 78.0,
            jy + 12.0,
            22.0,
            Some(&key(Control::Run)),
            false,
        );
        ui::icon_button(
            out,
            Icon::Smile,
            jx - 20.0,
            jy - 78.0,
            20.0,
            Some(&key(Control::Emotes)),
            false,
        );
        ui::icon_button(
            out,
            Icon::Chat,
            jx - 86.0,
            jy - 50.0,
            18.0,
            Some("Enter"),
            false,
        );
        // 그 왼쪽: 몸 자세와 시점 키
        let hints = [
            (key(Control::Crouch), "웅크리기"),
            (key(Control::Prone), "엎드리기"),
            (
                format!("{}·{}", key(Control::LeanLeft), key(Control::LeanRight)),
                "기울이기",
            ),
            (key(Control::ViewSwitch), "시점"),
        ];
        out.panels.push(
            Panel::new(jx - 204.0, jy - 63.0, 100.0, 96.0, ui::alpha(ui::INK, 0.5)).round(8.0),
        );
        for (i, (k, name)) in hints.iter().enumerate() {
            let y = jy + 20.0 - (hints.len() - 1 - i) as f32 * 23.0;
            let x = jx - 196.0;
            ui::label_at(
                out,
                *name,
                x + 34.0,
                y,
                12.0,
                ui::alpha(ui::CREAM, 0.9),
                (0.0, 0.5),
            );
            let kw = ui::text_width(k, 11.0) + 10.0;
            ui::keycap(out, k, x + 24.0 - kw.max(17.0), y - 8.5, 11.0);
        }
    }
    // 어깨 시점·1인칭: 보는 곳을 알려 주는 작은 점
    let dot = world
        .try_resource::<crate::camera::OrbitCamera>()
        .is_some_and(|c| c.first_person || c.want.aim > 0.5);
    if dot && partner.is_none() {
        ui::shape(
            out,
            terrive_render::ShapeKind::Dot,
            w / 2.0,
            h / 2.0,
            2.2,
            ui::alpha(ui::CREAM, 0.75),
        );
    }

    crate::minimap::draw(world, zone, screen, out);
}

fn weather_icon(name: &str) -> Icon {
    if name.contains('비') {
        Icon::Rain
    } else if name.contains('눈') {
        Icon::Snow
    } else if name.contains('흐') || name.contains("구름") {
        Icon::Cloud
    } else {
        Icon::Sun
    }
}

/// 내가 회의 자리에 앉아 있으면, 회의 자리에 앉은 사람 수
fn meeting_size(world: &World) -> Option<usize> {
    let map = world.resource::<SharedMap>();
    let meeting_seat_at = |p: Vec3, zone: ZoneId| {
        map.seats.iter().any(|s| {
            s.kind == SeatKind::Meeting
                && s.zone == zone
                && horizontal_distance(s.position, p) < 0.3
        })
    };
    let seated_at_meeting = |e| {
        world.get::<Pose>(e).copied() == Some(Pose::Sit)
            && world.get::<Transform>(e).is_some_and(|t| {
                meeting_seat_at(
                    t.position,
                    world.get::<InZone>(e).copied().unwrap_or_default().0,
                )
            })
    };
    let me = world.query::<LocalPlayer>().map(|(e, _)| e).next()?;
    if !seated_at_meeting(me) {
        return None;
    }
    Some(
        world
            .query::<Transform>()
            .filter(|(e, _)| seated_at_meeting(*e))
            .count(),
    )
}

/// 말풍선 시간이 다 되면 지운다
pub fn bubble_timer(world: &mut World, dt: f32) {
    let mut expired = Vec::new();
    for (e, b) in world.query_mut::<ChatBubble>() {
        b.remaining -= dt;
        if b.remaining <= 0.0 {
            expired.push(e);
        }
    }
    for e in expired {
        world.remove::<ChatBubble>(e);
    }
}
