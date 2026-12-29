//! 감정 표현 고르기: 키를 누르고 있는 동안 화면 가운데 둥글게 펼쳐진다.
//! 마우스를 움직인 쪽의 표현이 골라지고, 키를 놓으면 한다. 바퀴를 굴리면 다음 쪽.

use std::f32::consts::TAU;

use terrive_render::{Overlay, Panel, ShapeKind};
use terrive_shared::components::{Action, Emote};

use crate::ui;

const PAGES: [(&str, [(Action, &str); 9]); 2] = [
    (
        "인사와 마음",
        [
            (Action::Wave, "손 흔들기"),
            (Action::Emote(Emote::Bow), "꾸벅 인사"),
            (Action::Emote(Emote::Salute), "경례"),
            (Action::Emote(Emote::Point), "저기!"),
            (Action::Emote(Emote::ThumbsUp), "최고"),
            (Action::Emote(Emote::Heart), "꽃받침"),
            (Action::Clap, "박수"),
            (Action::Emote(Emote::Cheer), "만세"),
            (Action::Emote(Emote::Laugh), "웃기"),
        ],
    ),
    (
        "춤과 몸짓",
        [
            (Action::Dance, "신나는 춤"),
            (Action::Emote(Emote::StepDance), "스텝 춤"),
            (Action::Emote(Emote::SwayDance), "살랑 춤"),
            (Action::Emote(Emote::Stretch), "기지개"),
            (Action::Emote(Emote::Think), "생각하기"),
            (Action::Emote(Emote::CrossArms), "팔짱"),
            (Action::Emote(Emote::Sad), "시무룩"),
            (Action::Emote(Emote::HandsUp), "손 들기"),
            (Action::Lie, "엎드려 쉬기"),
        ],
    ),
];

/// 고르려면 가운데에서 이만큼은 움직여야 한다 (마우스 이동량)
const DEAD: f32 = 28.0;
const REACH: f32 = 110.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct Wheel {
    pub open: bool,
    page: usize,
    aim: (f32, f32),
}

impl Wheel {
    pub fn show(&mut self) {
        self.open = true;
        self.aim = (0.0, 0.0);
    }

    pub fn steer(&mut self, (dx, dy): (f32, f32), scroll: f32) {
        self.aim.0 += dx;
        self.aim.1 += dy;
        // 너무 멀리 나가면 되돌리기 어려우니 둘레에 묶는다
        let len = self.aim.0.hypot(self.aim.1);
        if len > REACH {
            self.aim.0 *= REACH / len;
            self.aim.1 *= REACH / len;
        }
        if scroll != 0.0 {
            self.page = (self.page + 1) % PAGES.len();
        }
    }

    fn picked(&self) -> Option<usize> {
        if self.aim.0.hypot(self.aim.1) < DEAD {
            return None;
        }
        // 위쪽이 0번, 시계 방향
        let n = PAGES[self.page].1.len();
        let a = self.aim.0.atan2(-self.aim.1).rem_euclid(TAU);
        Some((a / TAU * n as f32).round() as usize % n)
    }

    /// 키를 놓았다: 고른 동작
    pub fn close(&mut self) -> Option<Action> {
        self.open = false;
        self.picked().map(|i| PAGES[self.page].1[i].0)
    }

    pub fn draw(&self, (w, h): (f32, f32), overlay: &mut Overlay) {
        if !self.open {
            return;
        }
        let out = overlay.layer();
        let (cx, cy) = (w / 2.0, h / 2.0);
        let r = (h * 0.27).clamp(120.0, 210.0);
        ui::shape(
            out,
            ShapeKind::Dot,
            cx,
            cy,
            r * 1.42,
            ui::alpha(ui::INK, 0.84),
        );
        ui::shape(
            out,
            ShapeKind::Ring(0.012),
            cx,
            cy,
            r * 1.42,
            ui::alpha(ui::GOLD, 0.45),
        );
        ui::shape(
            out,
            ShapeKind::Ring(0.02),
            cx,
            cy,
            r * 0.5,
            ui::alpha(ui::GOLD, 0.4),
        );
        // 이름들은 어두운 바탕 위에 따로 얹는다 (한 겹 안에서는 둥근 그림이 판보다 위에 그려진다)
        let out = overlay.layer();
        let (title, list) = &PAGES[self.page];
        let picked = self.picked();
        for (i, (_, name)) in list.iter().enumerate() {
            let a = i as f32 / list.len() as f32 * TAU;
            let (x, y) = (cx + a.sin() * r, cy - a.cos() * r);
            let on = picked == Some(i);
            let (pw, ph) = (ui::text_width(name, 15.0) + 26.0, 34.0);
            out.panels.push(
                Panel::new(
                    x - pw / 2.0,
                    y - ph / 2.0,
                    pw,
                    ph,
                    if on {
                        ui::alpha(ui::GOLD, 0.95)
                    } else {
                        ui::alpha(ui::INK, 0.75)
                    },
                )
                .round(17.0)
                .border(ui::alpha(ui::GOLD, if on { 1.0 } else { 0.25 }), 1.0),
            );
            let color = if on { ui::INK } else { ui::CREAM };
            ui::label_at(out, *name, x, y, 15.0, color, (0.5, 0.5));
        }
        // 가운데: 지금 고른 것과 마우스가 간 쪽
        let k = r * 0.36 / REACH;
        ui::shape(
            out,
            ShapeKind::Dot,
            cx + self.aim.0 * k,
            cy + self.aim.1 * k,
            5.0,
            ui::GOLD,
        );
        ui::label_at(
            out,
            picked.map_or(*title, |i| list[i].1),
            cx,
            cy - 8.0,
            16.0,
            ui::CREAM,
            (0.5, 0.5),
        );
        ui::label_at(
            out,
            format!("바퀴로 다음 쪽 {}/{}", self.page + 1, PAGES.len()),
            cx,
            cy + 16.0,
            11.0,
            ui::DIM,
            (0.5, 0.5),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_direction_picks_and_center_cancels() {
        let mut w = Wheel::default();
        w.show();
        assert_eq!(w.close(), None);
        w.show();
        w.steer((0.0, -500.0), 0.0);
        assert_eq!(w.close(), Some(Action::Wave));
        w.show();
        // 시계 방향 셋째 (120도: 오른쪽 아래)
        w.steer((87.0, 50.0), 0.0);
        assert_eq!(w.close(), Some(Action::Emote(Emote::Point)));
        w.show();
        w.steer((0.0, -60.0), 1.0);
        assert_eq!(w.close(), Some(Action::Dance));
    }

    /// 만들어 둔 감정 표현이 하나도 빠지지 않는다
    #[test]
    fn every_emote_is_on_the_wheel() {
        for e in Emote::ALL {
            let n = PAGES
                .iter()
                .flat_map(|p| p.1)
                .filter(|(a, _)| *a == Action::Emote(e))
                .count();
            assert_eq!(n, 1, "{e:?}");
        }
    }
}
