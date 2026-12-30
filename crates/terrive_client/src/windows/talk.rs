//! 주민과 이야기하는 창: 화면 아래 대화 상자에 이름·하는 일·친한 정도·하는 말과, 맡은 부탁을 보인다.
//!
//! 하는 말은 서버가 보낸 말풍선을 그대로 쓴다 (따로 받는 것이 없다).

use super::*;
use crate::components::ChatBubble;

/// 키우기 전 크기
const W: f32 = 700.0;
const H: f32 = 178.0;

#[derive(Default)]
pub(super) struct View {
    who: Option<u64>,
    text: String,
}

impl Windows {
    pub(super) fn talk_scale(&self) -> f32 {
        let (sw, sh) = self.screen;
        (sh / 800.0).min((sw - 40.0) / W).clamp(0.6, 1.8)
    }

    pub(super) fn talk_size(&self) -> (f32, f32) {
        let k = self.talk_scale();
        (W * k, H * k)
    }

    pub(super) fn talk_window(
        &mut self,
        id: u64,
        world: &World,
        wallet: &WalletView,
        out: &mut Overlay,
    ) {
        let Some(e) = world
            .query::<NetId>()
            .find(|(_, n)| n.0 == id)
            .map(|(e, _)| e)
        else {
            return;
        };
        let Some(&Resident(i)) = world.get::<Resident>(e) else {
            return;
        };
        if self.talk.who != Some(id) {
            self.talk = View {
                who: Some(id),
                text: String::new(),
            };
        }
        if let Some(b) = world.get::<ChatBubble>(e) {
            self.talk.text.clone_from(&b.text);
        }
        let who = &people::ALL[i as usize % people::RESIDENTS];
        let me = &world.resource::<MeView>().progress;

        let k = self.talk_scale();
        let at = self.position(Kind::Talk);
        let (w, h) = self.talk_size();
        self.hots
            .push((Rect::new(at.0, at.1, w, h), Hot::Body(Kind::Talk)));
        let mouse = ((self.cursor.0 - at.0) / k, (self.cursor.1 - at.1) / k);
        let mut all = Overlay::default();
        let o = &mut all;
        ui::card(o, 0.0, 0.0, W, H);
        ui::shape(
            o,
            terrive_render::ShapeKind::Dot,
            44.0,
            40.0,
            24.0,
            ui::alpha(ui::GOLD, 0.22),
        );
        o.icon(Icon::Person, 44.0, 40.0, 28.0, ui::GOLD);
        ui::label_at(o, who.name, 80.0, 30.0, 20.0, ui::GOLD, (0.0, 0.5));
        let nw = ui::text_width(who.name, 20.0);
        ui::label_at(o, who.job, 90.0 + nw, 31.0, 13.0, ui::DIM, (0.0, 0.5));
        // 친한 정도: 채운 마름모
        let hearts = people::hearts(me.affinity[i as usize % people::RESIDENTS]);
        ui::label_at(o, "친한 정도", 80.0, 52.0, 11.5, ui::DIM, (0.0, 0.5));
        for n in 0..people::MAX_HEARTS {
            let tone = if n < hearts {
                [1.0, 0.42, 0.5, 1.0]
            } else {
                ui::alpha(ui::CREAM, 0.18)
            };
            let x = 138.0 + n as f32 * 15.0;
            ui::shape(o, terrive_render::ShapeKind::Diamond, x, 52.0, 6.0, tone);
        }
        ui::ornament(o, 20.0, 72.0, W - 40.0, ui::alpha(ui::GOLD, 0.4));

        let text = if self.talk.text.is_empty() {
            "…"
        } else {
            &self.talk.text
        };
        let mut t = Text::new(text, Anchor::Screen { x: 28.0, y: 86.0 }, 17.0, ui::CREAM);
        t.max_width = Some(W - 28.0 - 190.0);
        o.texts.push(t);

        // 이 사람과 얽힌 부탁
        let favour = me.favour.filter(|f| f.from == i || f.to == i);
        let mut ready = false;
        if let Some(f) = favour {
            let have = wallet
                .items
                .iter()
                .find(|(k, _)| *k == f.item)
                .map_or(0, |(_, n)| *n);
            ready = f.to == i && have >= f.count;
            let y = 146.0;
            o.panels.push(
                Panel::new(20.0, y - 14.0, W - 210.0, 30.0, ui::alpha(ui::CREAM, 0.06)).round(9.0),
            );
            o.icon(
                item_art::icon(f.item),
                38.0,
                y + 1.0,
                18.0,
                item_art::color(f.item),
            );
            let tone = if ready { ui::GOLD } else { ui::CREAM };
            let text = format!("{} ({}/{})", f.text(), have.min(f.count), f.count);
            ui::label_at(o, text, 54.0, y + 1.0, 13.0, tone, (0.0, 0.5));
            let pay = format!("+{}", format_coins(f.reward));
            ui::label_at(o, pay, W - 204.0, y + 1.0, 13.0, ui::GOLD, (1.0, 0.5));
        }

        let more = if ready {
            "건네주기"
        } else {
            "더 이야기하기"
        };
        for (n, label) in [more, "인사하고 가기"].into_iter().enumerate() {
            let r = Rect::new(W - 172.0, 88.0 + n as f32 * 40.0, 152.0, 32.0);
            let over = r.contains(mouse);
            ui::pill(o, label, r.x, r.y, r.w, r.h, over || n == 0 && ready);
            let key = (n + 1).to_string();
            ui::label_at(o, key, r.x + 12.0, r.y + 16.0, 11.0, ui::DIM, (0.0, 0.5));
            let real = Rect::new(at.0 + r.x * k, at.1 + r.y * k, r.w * k, r.h * k);
            self.hots.push((real, Hot::Row(Kind::Talk, n)));
        }
        ui::place(out, all, k, at);
    }
}
