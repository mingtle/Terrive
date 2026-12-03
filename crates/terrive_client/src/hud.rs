//! 화면 위 정보: 머리 위 이름표와 말풍선, 왼쪽 위 상태 표시, 아래 조작 안내.

use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_render::{Anchor, Overlay, Panel, Rgba, Text};
use terrive_shared::components::{InZone, Transform};
use terrive_shared::map::ZoneId;

use crate::components::{ChatBubble, DisplayName, LocalPlayer};

/// 이름표 높이 (캐릭터 발 기준, m)
const HEAD_TOP: f32 = 2.25;

const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];
const INK: Rgba = [0.05, 0.05, 0.10, 1.0];
const ME: Rgba = [1.0, 0.92, 0.45, 1.0];
const BUBBLE: Rgba = [1.0, 1.0, 1.0, 0.92];
const PANEL: Rgba = [0.03, 0.04, 0.08, 0.55];

/// 왼쪽 위 상태 표시에 들어갈 내용
pub struct Status<'a> {
    pub place: &'a str,
    pub day: u64,
    pub hour: f64,
    pub network: &'a str,
}

pub fn build(
    world: &World,
    zone: ZoneId,
    screen: (f32, f32),
    status: &Status,
    hint: &str,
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
