//! 화면 위 정보: 머리 위 이름표와 말풍선, 왼쪽 위 상태 표시, 아래 조작 안내.

use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_render::{Anchor, Overlay, Panel, Rgba, Text};
use terrive_shared::components::Pose;
use terrive_shared::components::{InZone, Transform};
use terrive_shared::items::{self, format_coins};
use terrive_shared::map::{OUTDOOR, SeatKind, SharedMap, ZoneId, horizontal_distance};
use terrive_shared::work::{self, WorkDay, format_clock, format_duration};

use crate::actions::{ActionState, Window};
use crate::chat::{ChatState, LINE_FADE_SECS};
use crate::components::{ChatBubble, DisplayName, LocalPlayer};
use crate::net::WalletView;

/// 이름표 높이 (캐릭터 발 기준, m)
const HEAD_TOP: f32 = 2.25;

const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];
const INK: Rgba = [0.05, 0.05, 0.10, 1.0];
const ME: Rgba = [1.0, 0.92, 0.45, 1.0];
const BUBBLE: Rgba = [1.0, 1.0, 1.0, 0.92];
const PANEL: Rgba = [0.03, 0.04, 0.08, 0.55];
const MINE: Rgba = [1.0, 0.92, 0.45, 1.0];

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

/// 간판이 보이는 거리 (m)
const SIGN_DISTANCE: f32 = 60.0;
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
    hint: &str,
    chat: &ChatState,
    actions: &ActionState,
    wallet: &WalletView,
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
    if zone == OUTDOOR {
        // 가판대 간판 (건물 없는 바깥 가게)
        let stalls = [
            (terrive_shared::map::FISHING_STALL, "낚시터 매점"),
            (terrive_shared::map::SEED_STALL, "씨앗 가게"),
        ];
        for (at, name) in stalls {
            let at = at + Vec3::Y * 2.9;
            if horizontal_distance(at, me) > SIGN_DISTANCE {
                continue;
            }
            let mut t = Text::new(
                name,
                Anchor::World {
                    position: at,
                    lift: 0.0,
                },
                17.0,
                [1.0, 0.95, 0.82, 1.0],
            );
            t.background = Some([0.36, 0.22, 0.13, 0.92]);
            t.pivot = (0.5, 0.5);
            out.texts.push(t);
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
        for b in &map.buildings {
            let Some(sign) = b.sign else { continue };
            let at = Vec3::new(
                b.door_x,
                (b.height - 1.0).min(3.4),
                b.door_z() + b.door_side * 0.2,
            );
            if horizontal_distance(at, me) > SIGN_DISTANCE {
                continue;
            }
            let mut t = Text::new(
                sign,
                Anchor::World {
                    position: at,
                    lift: 0.0,
                },
                19.0,
                [1.0, 0.95, 0.82, 1.0],
            );
            t.background = Some([0.36, 0.22, 0.13, 0.92]);
            t.pivot = (0.5, 0.5);
            out.texts.push(t);
        }
    }

    for (e, t, name) in world.query2::<Transform, DisplayName>() {
        if !here(e) || name.0.is_empty() {
            continue;
        }
        // 이름표: 그 사람 모델의 머리 위
        let top = world
            .get::<crate::components::CharacterLook>(e)
            .and_then(|look| {
                world
                    .try_resource::<crate::models::Models>()
                    .and_then(|m| m.rig_for(look))
                    .map(|r| r.height + 0.3)
            })
            .unwrap_or(HEAD_TOP);
        let head = t.position + Vec3::Y * top;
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

    // 왼쪽 위: 장소, 시각, 접속 상태
    let minutes = ((status.hour.fract()) * 60.0) as u32;
    let mut line = format!(
        "{}  ·  {}일차 {:02}:{:02}  ·  {}\n{}",
        status.place,
        status.day + 1,
        status.hour as u32,
        minutes,
        status.weather,
        status.network
    );
    let mut lines = 2.0;
    if let Some(work) = &status.work {
        line.push('\n');
        line.push_str(work);
        lines += 1.0;
    }
    if let Some(n) = meeting_size(world) {
        line.push_str(&format!("\n회의 중 · {n}명"));
        lines += 1.0;
    }
    for play in &status.play {
        line.push('\n');
        line.push_str(play);
        lines += 1.0;
    }
    out.panels.push(Panel {
        x: 12.0,
        y: 12.0,
        width: 340.0,
        height: 10.0 + lines * 24.0,
        color: PANEL,
    });
    out.texts.push(Text::new(
        line,
        Anchor::Screen { x: 24.0, y: 18.0 },
        17.0,
        WHITE,
    ));

    let (w, h) = screen;

    // 오른쪽 위: 코인
    out.panels.push(Panel {
        x: w - 172.0,
        y: 12.0,
        width: 160.0,
        height: 34.0,
        color: PANEL,
    });
    let coins = if wallet.known {
        format!("코인 {}", format_coins(wallet.coins))
    } else {
        "코인 -".to_string()
    };
    let mut coin_text = Text::new(
        coins,
        Anchor::Screen {
            x: w - 24.0,
            y: 18.0,
        },
        17.0,
        ME,
    );
    coin_text.pivot = (1.0, 0.0);
    out.texts.push(coin_text);

    // 오른쪽: 가게·가방 창
    let lines: Option<(String, Vec<String>)> = match actions.window {
        Window::None => None,
        Window::Shop(i) => world.resource::<SharedMap>().shop(i).map(|shop| {
            let rows = (0..shop.rows())
                .filter_map(|n| shop.row(n).map(|r| (n, r)))
                .map(|(n, (item, price, buying))| {
                    let name = items::item(item).map_or("?", |d| d.name);
                    let have = wallet
                        .items
                        .iter()
                        .find(|(i, _)| *i == item)
                        .map_or(0, |(_, c)| *c);
                    let verb = if buying { "사기" } else { "팔기" };
                    format!(
                        "{}. {verb} {name}  {}코인  (가진 것 {have})",
                        n + 1,
                        format_coins(price)
                    )
                })
                .collect();
            (shop.name.to_string(), rows)
        }),
        Window::Homes => {
            let mut rows = vec!["1. 내 집".to_string()];
            let neighbors = &world.resource::<crate::home::HomeView>().neighbors;
            rows.extend(
                neighbors
                    .iter()
                    .take(8)
                    .enumerate()
                    .map(|(n, (_, name))| format!("{}. {name}님의 집", n + 2)),
            );
            if neighbors.is_empty() {
                rows.push("(지금 집에 있는 이웃이 없어요)".into());
            }
            Some(("집".to_string(), rows))
        }
        Window::Bag => {
            let rows: Vec<String> = if wallet.items.is_empty() {
                vec!["비어 있어요".into()]
            } else {
                wallet
                    .items
                    .iter()
                    .take(9)
                    .enumerate()
                    .map(|(n, (item, count))| {
                        let name = items::item(*item).map_or("?", |d| d.name);
                        format!("{}. {name} × {count}", n + 1)
                    })
                    .collect()
            };
            Some(("가방".to_string(), rows))
        }
    };
    if let Some((title, rows)) = lines {
        let (x, y) = (w - 352.0, 60.0);
        out.panels.push(Panel {
            x,
            y,
            width: 340.0,
            height: 50.0 + rows.len() as f32 * 28.0,
            color: [0.03, 0.04, 0.08, 0.72],
        });
        out.texts.push(Text::new(
            title,
            Anchor::Screen {
                x: x + 14.0,
                y: y + 10.0,
            },
            19.0,
            ME,
        ));
        for (n, row) in rows.into_iter().enumerate() {
            out.texts.push(Text::new(
                row,
                Anchor::Screen {
                    x: x + 14.0,
                    y: y + 44.0 + n as f32 * 28.0,
                },
                17.0,
                WHITE,
            ));
        }
    }

    // 왼쪽 아래: 대화 기록과 입력창
    let box_width = (w * 0.45).max(320.0);
    let mut y = h - 44.0;
    if chat.typing {
        out.panels.push(Panel {
            x: 12.0,
            y: h - 52.0,
            width: box_width,
            height: 34.0,
            color: [0.03, 0.04, 0.08, 0.75],
        });
        out.texts.push(Text::new(
            format!("말하기: {}{}|", chat.buffer, chat.preedit),
            Anchor::Screen {
                x: 22.0,
                y: h - 46.0,
            },
            17.0,
            WHITE,
        ));
        y -= 16.0;
    }
    for entry in chat.log.iter().rev() {
        let alpha = if chat.typing {
            1.0
        } else {
            (1.0 - (entry.age - LINE_FADE_SECS) / 2.0).clamp(0.0, 1.0)
        };
        if alpha <= 0.0 {
            continue;
        }
        y -= 24.0;
        let fade = |c: Rgba| [c[0], c[1], c[2], c[3] * alpha];
        let mut line = Text::new(
            format!("{}: {}", entry.name, entry.text),
            Anchor::Screen {
                x: crate::minimap::chat_x(zone),
                y,
            },
            16.0,
            fade(if entry.mine { MINE } else { WHITE }),
        );
        line.outline = Some(fade([0.0, 0.0, 0.0, 0.7]));
        out.texts.push(line);
    }

    // 가운데 아래: 상호작용 안내와 알림
    let center = |text: String, out: &mut Overlay| {
        let mut t = Text::new(
            text,
            Anchor::Screen {
                x: w / 2.0,
                y: h - 110.0,
            },
            18.0,
            WHITE,
        );
        t.background = Some([0.03, 0.04, 0.08, 0.6]);
        t.pivot = (0.5, 1.0);
        out.texts.push(t);
    };
    if let Some((notice, _)) = &actions.notice {
        center(notice.clone(), out);
    } else if let Some(prompt) = actions.prompt
        && !chat.typing
    {
        // 바꾼 키 이름으로 안내한다
        let b = world
            .try_resource::<crate::input::Input>()
            .map(|i| i.bindings.clone())
            .unwrap_or_default();
        let interact = b.key(crate::controls::Control::Interact).name();
        let bag = b.key(crate::controls::Control::Bag).name();
        let text = prompt
            .replace("F ", &format!("{interact} "))
            .replace("(I)", &format!("({bag})"))
            .replace("I 닫기", &format!("{bag} 닫기"));
        center(text, out);
    }

    // 아래 가운데: 조작 안내
    let mut help = Text::new(
        hint,
        Anchor::Screen {
            x: screen.0 / 2.0,
            y: screen.1 - 14.0,
        },
        15.0,
        [1.0, 1.0, 1.0, 0.9],
    );
    help.outline = Some([0.0, 0.0, 0.0, 0.6]);
    help.pivot = (0.5, 1.0);
    out.texts.push(help);

    crate::minimap::draw(world, zone, screen, out);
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
