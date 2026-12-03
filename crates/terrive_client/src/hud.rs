//! 화면 위 정보: 머리 위 이름표와 말풍선, 왼쪽 위 상태 표시, 아래 조작 안내.

use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_render::{Anchor, Overlay, Panel, Rgba, Text};
use terrive_shared::components::{InZone, Transform};
use terrive_shared::items::{self, format_coins};
use terrive_shared::map::{SharedMap, ZoneId};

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
    pub day: u64,
    pub hour: f64,
    pub network: &'a str,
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

    for (e, t, name) in world.query2::<Transform, DisplayName>() {
        if !here(e) || name.0.is_empty() {
            continue;
        }
        let head = t.position + Vec3::Y * HEAD_TOP;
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
    let line = format!(
        "{}  ·  {}일차 {:02}:{:02}\n{}",
        status.place,
        status.day + 1,
        status.hour as u32,
        minutes,
        status.network
    );
    out.panels.push(Panel {
        x: 12.0,
        y: 12.0,
        width: 260.0,
        height: 58.0,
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
            let rows = shop
                .stock
                .iter()
                .enumerate()
                .map(|(n, (item, price))| {
                    let name = items::item(*item).map_or("?", |d| d.name);
                    let have = wallet
                        .items
                        .iter()
                        .find(|(i, _)| i == item)
                        .map_or(0, |(_, c)| *c);
                    format!(
                        "{}. {name}  {}코인  (가진 것 {have})",
                        n + 1,
                        format_coins(*price)
                    )
                })
                .collect();
            (shop.name.to_string(), rows)
        }),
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
            Anchor::Screen { x: 18.0, y },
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
        center(prompt.to_string(), out);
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
