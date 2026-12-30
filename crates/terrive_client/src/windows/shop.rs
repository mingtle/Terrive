//! 가게 창: 물건을 그림 칸으로 늘어놓고, 고른 물건의 설명·개수·합계를 아래에서 확인한 뒤 사고판다.
//!
//! 살 수 없을 때는 까닭(돈이 모자람, 가방이 가득 참)을 단추 자리에 적는다. 판정은 서버가 한다.

use super::*;
use terrive_shared::shops::{self, Shop};

/// 키우기 전 크기
const W: f32 = 452.0;
const SIDE: f32 = 16.0;
const CELL_H: f32 = 104.0;
const GAP: f32 = 8.0;
/// 말과 돈·쪽 단추, 고른 물건 칸의 높이
const TOP: f32 = 102.0;
const DETAIL: f32 = 150.0;
const RED: terrive_render::Rgba = [0.95, 0.36, 0.28, 1.0];

/// 누를 곳
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Spot {
    /// 사기(false)·팔기(true)
    Side(bool),
    Pick(usize),
    Count(Step),
    Deal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Step {
    By(i32),
    Most,
}

/// 한 물건: (물건, 값, 내가 사는지)
type Line = (ItemId, i64, bool);

pub(super) struct View {
    pub(super) shop: Option<u16>,
    selling: bool,
    picked: usize,
    count: u32,
    /// 이 창에서 고를 수 있는 것과 한 번에 가능한 개수 (그릴 때 적어 둔다)
    lines: Vec<(Line, u32)>,
    /// 서버의 답을 기다리는 거래: (물건, 사는지, 개수, 그때 가진 개수)
    waiting: Option<(ItemId, bool, u32, u32)>,
    /// 거래가 끝나면 점원이 하는 말
    said: Option<String>,
    /// 점원이 몸짓으로 고마워할 차례
    pub(super) thanks: bool,
    pub(super) size: (f32, f32),
    last: Option<(usize, Instant)>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            shop: None,
            selling: false,
            picked: 0,
            count: 1,
            lines: Vec::new(),
            waiting: None,
            said: None,
            thanks: false,
            size: (W, 480.0),
            last: None,
        }
    }
}

impl View {
    /// 다른 가게로 오면 처음부터
    pub(super) fn visit(&mut self, shop: Option<u16>) {
        if self.shop != shop {
            *self = Self {
                shop,
                size: self.size,
                ..Self::default()
            };
        }
    }

    fn most(&self) -> u32 {
        self.lines.get(self.picked).map_or(0, |(_, most)| *most)
    }

    fn pick(&mut self, n: usize) {
        if n < self.lines.len() && n != self.picked {
            self.picked = n;
            self.count = 1;
        }
    }

    fn step(&mut self, step: Step) {
        let most = self.most().max(1);
        self.count = match step {
            Step::By(n) => (self.count as i64 + n as i64).clamp(1, most as i64) as u32,
            Step::Most => most,
        };
    }

    /// 고른 것을 거래한다. 할 수 없으면 None
    fn deal(&mut self, have: &[(ItemId, u32)]) -> Option<Command> {
        let &((item, _, buying), most) = self.lines.get(self.picked)?;
        if self.count == 0 || self.count > most {
            return None;
        }
        self.waiting = Some((item, buying, self.count, held(have, item)));
        Some(Command::Trade {
            item,
            count: self.count,
        })
    }

    /// 가방이 바뀌었다: 기다리던 거래가 끝났으면 점원이 고마워한다
    pub(super) fn settled(&mut self, have: &[(ItemId, u32)]) {
        let Some((item, buying, count, before)) = self.waiting else {
            return;
        };
        let now = held(have, item);
        if (buying && now >= before + count) || (!buying && now + count <= before) {
            let name = item_art::name(item);
            self.said = Some(if buying {
                format!("{name} {count}개, 가방에 넣어 드렸어요. 고마워요!")
            } else {
                format!("{name} {count}개, 잘 받았어요. 고마워요!")
            });
            self.waiting = None;
            self.thanks = true;
            self.count = 1;
        }
    }
}

fn held(have: &[(ItemId, u32)], item: ItemId) -> u32 {
    have.iter().find(|(i, _)| *i == item).map_or(0, |(_, n)| *n)
}

/// 거래할 수 없는 까닭
fn why_not(coins: i64, (_, price, buying): Line, known: bool) -> String {
    if !known {
        "서버에 접속하면 살 수 있어요".into()
    } else if !buying {
        "가진 것이 없어요".into()
    } else if coins < price {
        format!("{} 코인이 모자라요", format_coins(price - coins))
    } else {
        "가방에 자리가 없어요".into()
    }
}

/// 칸의 수: 적으면 크게, 많으면 네 줄로
fn columns(n: usize) -> usize {
    if n <= 6 || n == 9 { 3 } else { 4 }
}

impl Windows {
    /// 숫자 키: 고르고, 고른 것을 한 번 더 누르면 거래한다
    pub fn shop_key(&mut self, n: usize) {
        if n == self.shop.picked {
            self.shop_deal();
        } else {
            self.shop.pick(n);
        }
    }

    /// 그림 찍기: 고른 모습을 정해 둔다
    pub fn show_shop(&mut self, selling: bool, picked: usize, count: u32) {
        self.shop.selling = selling;
        self.shop.picked = picked;
        self.shop.count = count;
    }

    /// 점원이 고마워할 차례면 한 번 true
    pub fn take_thanks(&mut self) -> bool {
        std::mem::take(&mut self.shop.thanks)
    }

    fn shop_deal(&mut self) {
        let deal = self.shop.deal(&self.counts);
        self.commands.extend(deal);
    }

    pub(super) fn shop_press(&mut self, spot: Spot) {
        match spot {
            Spot::Side(selling) => {
                if self.shop.selling != selling {
                    self.shop.selling = selling;
                    self.shop.picked = 0;
                    self.shop.count = 1;
                }
            }
            Spot::Pick(n) => {
                let double = self
                    .shop
                    .last
                    .is_some_and(|(m, t)| m == n && t.elapsed() < DOUBLE_CLICK);
                self.shop.pick(n);
                self.shop.last = (!double).then(|| (n, Instant::now()));
                if double {
                    self.shop_deal();
                }
            }
            Spot::Count(s) => self.shop.step(s),
            Spot::Deal => self.shop_deal(),
        }
    }

    pub(super) fn shop_scroll(&mut self, lines: f32) {
        let by = if lines > 0.0 { 1 } else { -1 };
        self.shop.step(Step::By(by));
    }

    pub(super) fn shop_window(
        &mut self,
        index: u16,
        shop: &Shop,
        wallet: &WalletView,
        out: &mut Overlay,
    ) {
        let view = &mut self.shop;
        let buying = !view.selling;
        let list = if buying { shop.stock } else { shop.buys };
        view.shop = Some(index);
        view.lines = list
            .iter()
            .map(|&(item, price)| {
                let line = (item, price, buying);
                let most = if wallet.known {
                    shops::most(wallet.coins, &wallet.items, line)
                } else {
                    0
                };
                (line, most)
            })
            .collect();
        view.picked = view.picked.min(view.lines.len().saturating_sub(1));
        view.count = view.count.clamp(1, view.most().max(1));
        let cols = columns(view.lines.len());
        let rows = view.lines.len().div_ceil(cols).max(1);
        let grid = rows as f32 * (CELL_H + GAP);
        let tall = TOP + grid + DETAIL + 30.0;
        // 큰 화면에서는 키우고, 작은 화면에서는 넘치지 않게 줄인다
        let (sw, sh) = self.screen;
        let k = ((sh - 64.0 - 100.0) / tall)
            .min(sh / 800.0)
            .min(sw * 0.5 / W)
            .clamp(0.6, 1.8);
        self.shop.size = (W * k, 64.0 + tall * k);
        let size = self.shop.size;
        let (x, y) = self.frame(out, Kind::Shop, size, Icon::Shop, shop.name);
        let at = (x, y + 64.0);
        let mouse = if self.drag.is_none() {
            ((self.cursor.0 - at.0) / k, (self.cursor.1 - at.1) / k)
        } else {
            (-1.0, -1.0)
        };
        let mut all = Overlay::default();
        let mut hots: Vec<(Rect, Spot)> = Vec::new();
        let view = &self.shop;

        // 점원의 말
        let o = &mut all;
        ui::shape(
            o,
            terrive_render::ShapeKind::Dot,
            38.0,
            26.0,
            19.0,
            ui::alpha(ui::GOLD, 0.22),
        );
        o.icon(Icon::Person, 38.0, 26.0, 22.0, ui::GOLD);
        o.panels.push(
            Panel::new(66.0, 4.0, W - 66.0 - SIDE, 46.0, ui::alpha(ui::CREAM, 0.07)).round(12.0),
        );
        let who = format!("점원 {}", shop.keeper.name);
        ui::label_at(o, who, 80.0, 16.0, 11.5, ui::GOLD, (0.0, 0.5));
        let says = view.said.as_deref().unwrap_or(shop.keeper.hello);
        ui::label_at(o, says, 80.0, 35.0, 13.5, ui::CREAM, (0.0, 0.5));

        // 사기·팔기와 가진 돈
        if shop.buys.is_empty() {
            ui::label_at(o, "파는 물건", SIDE + 2.0, 77.0, 13.0, ui::DIM, (0.0, 0.5));
        } else {
            for (n, (label, side)) in [("사기", false), ("팔기", true)].into_iter().enumerate()
            {
                let r = Rect::new(SIDE + n as f32 * 78.0, 63.0, 72.0, 28.0);
                let on = view.selling == side;
                if on {
                    o.panels
                        .push(Panel::new(r.x, r.y, r.w, r.h, ui::GOLD).round(14.0));
                    label_plain(o, label, r.x + r.w / 2.0, r.y + r.h / 2.0, 13.5);
                } else {
                    ui::pill(o, label, r.x, r.y, r.w, r.h, r.contains(mouse));
                }
                hots.push((r, Spot::Side(side)));
            }
        }
        let coins = if wallet.known {
            format_coins(wallet.coins)
        } else {
            "-".into()
        };
        let cw = ui::text_width(&coins, 16.0);
        ui::label_at(o, &coins, W - SIDE - 2.0, 77.0, 16.0, ui::CREAM, (1.0, 0.5));
        coin(o, W - SIDE - 16.0 - cw, 77.0, 16.0);

        // 물건 칸
        let cell = (W - SIDE * 2.0 - GAP * (cols - 1) as f32) / cols as f32;
        for (n, &((item, price, buying), most)) in view.lines.iter().enumerate() {
            let r = Rect::new(
                SIDE + (n % cols) as f32 * (cell + GAP),
                TOP + (n / cols) as f32 * (CELL_H + GAP),
                cell,
                CELL_H,
            );
            let (on, over) = (n == view.picked, r.contains(mouse));
            let a = if most > 0 { 1.0 } else { 0.42 };
            let fill = if on {
                ui::alpha(ui::GOLD, 0.14)
            } else {
                ui::alpha(ui::CREAM, if over { 0.10 } else { 0.05 })
            };
            let edge = match (on, over) {
                (true, _) => ui::GOLD,
                (_, true) => ui::alpha(ui::GOLD, 0.5),
                _ => ui::alpha(ui::CREAM, 0.10),
            };
            o.panels.push(
                Panel::new(r.x, r.y, r.w, r.h, fill)
                    .round(10.0)
                    .border(edge, if on { 1.6 } else { 1.0 }),
            );
            let mid = r.x + r.w / 2.0;
            let tint = ui::alpha(item_art::color(item), a);
            o.icon(item_art::icon(item), mid, r.y + 38.0, 38.0, tint)
                .outline = Some(([0.0, 0.0, 0.0, 0.4 * a], 1.2));
            let name = ui::alpha(ui::CREAM, if most > 0 { 1.0 } else { 0.6 });
            ui::label_at(
                o,
                item_art::name(item),
                mid,
                r.y + 70.0,
                13.0,
                name,
                (0.5, 0.5),
            );
            let text = format_coins(price);
            let tw = ui::text_width(&text, 13.5);
            let short = buying && wallet.known && wallet.coins < price;
            let tone = if short { RED } else { ui::GOLD };
            coin(o, mid - tw / 2.0 - 2.0, r.y + 89.0, 12.0);
            ui::label_at(o, text, mid + 8.0, r.y + 89.0, 13.5, tone, (0.5, 0.5));
            if n < 9 {
                let key = (n + 1).to_string();
                ui::label_at(o, key, r.x + 9.0, r.y + 12.0, 11.0, ui::DIM, (0.0, 0.5));
            }
            let have = held(&wallet.items, item);
            if have > 0 {
                let text = format!("보유 {have}");
                let w = ui::text_width(&text, 10.5) + 12.0;
                o.panels.push(
                    Panel::new(
                        r.x + r.w - w - 5.0,
                        r.y + 5.0,
                        w,
                        17.0,
                        ui::alpha(ui::INK, 0.75),
                    )
                    .round(8.5),
                );
                let tx = r.x + r.w - w / 2.0 - 5.0;
                ui::label_at(o, text, tx, r.y + 13.5, 10.5, ui::CREAM, (0.5, 0.5));
            }
            hots.push((r, Spot::Pick(n)));
        }

        // 고른 물건
        let y0 = TOP + grid + 2.0;
        ui::ornament(o, SIDE, y0 + 2.0, W - SIDE * 2.0, ui::alpha(ui::GOLD, 0.35));
        if let Some(&(line, most)) = view.lines.get(view.picked) {
            let (item, price, buying) = line;
            let mark = o.icon(
                item_art::icon(item),
                SIDE + 28.0,
                y0 + 42.0,
                44.0,
                item_art::color(item),
            );
            mark.outline = Some(([0.0, 0.0, 0.0, 0.45], 1.4));
            let tx = SIDE + 66.0;
            ui::label_at(
                o,
                item_art::name(item),
                tx,
                y0 + 28.0,
                17.0,
                ui::CREAM,
                (0.0, 0.5),
            );
            let have = format!("가방에 {}개", held(&wallet.items, item));
            ui::label_at(
                o,
                have,
                W - SIDE - 2.0,
                y0 + 28.0,
                12.0,
                ui::DIM,
                (1.0, 0.5),
            );
            let mut t = Text::new(
                item_art::describe(item),
                Anchor::Screen {
                    x: tx,
                    y: y0 + 42.0,
                },
                12.5,
                ui::DIM,
            );
            t.max_width = Some(W - tx - SIDE);
            o.texts.push(t);

            // 개수 고르기
            let by = y0 + 98.0;
            let live = most > 0;
            if live {
                for (label, step, bx, bw) in [
                    ("-", Step::By(-1), SIDE, 32.0),
                    ("+", Step::By(1), SIDE + 84.0, 32.0),
                    ("최대", Step::Most, SIDE + 122.0, 48.0),
                ] {
                    let r = Rect::new(bx, by, bw, 32.0);
                    ui::pill(o, label, r.x, r.y, r.w, r.h, r.contains(mouse));
                    hots.push((r, Spot::Count(step)));
                }
                let n = view.count.to_string();
                ui::label_at(o, n, SIDE + 58.0, by + 16.0, 18.0, ui::CREAM, (0.5, 0.5));
                let total = price * view.count as i64;
                let after = wallet.coins + if buying { -total } else { total };
                let left = format!("거래 뒤 {} 코인", format_coins(after));
                ui::label_at(
                    o,
                    left,
                    W - SIDE - 86.0,
                    by - 10.0,
                    11.5,
                    ui::DIM,
                    (0.5, 0.5),
                );
                let r = Rect::new(W - SIDE - 172.0, by - 1.0, 172.0, 36.0);
                let glow = if r.contains(mouse) { 1.18 } else { 1.0 };
                let g = ui::GOLD;
                let fill = [g[0] * glow, g[1] * glow, g[2] * glow, 1.0];
                o.panels
                    .push(Panel::new(r.x, r.y, r.w, r.h, fill).round(18.0));
                let verb = if buying { "사기" } else { "팔기" };
                let text = format!("{} 코인에 {verb}", format_coins(total));
                label_plain(o, &text, r.x + r.w / 2.0, r.y + r.h / 2.0, 15.0);
                hots.push((r, Spot::Deal));
            } else {
                let r = Rect::new(SIDE, by - 1.0, W - SIDE * 2.0, 36.0);
                o.panels.push(
                    Panel::new(r.x, r.y, r.w, r.h, ui::alpha(ui::CREAM, 0.05))
                        .round(18.0)
                        .border(ui::alpha(RED, 0.45), 1.0),
                );
                let why = why_not(wallet.coins, line, wallet.known);
                ui::label_at(o, why, W / 2.0, by + 17.0, 14.0, RED, (0.5, 0.5));
            }
        }
        ui::label_at(
            o,
            "숫자 키로 고르고 한 번 더 누르면 거래 · 휠로 개수 · F 닫기",
            W / 2.0,
            tall - 16.0,
            11.0,
            ui::DIM,
            (0.5, 0.5),
        );
        ui::place(out, all, k, at);
        self.hots.extend(hots.into_iter().map(|(r, s)| {
            let r = Rect::new(at.0 + r.x * k, at.1 + r.y * k, r.w * k, r.h * k);
            (r, Hot::Shop(s))
        }));
    }
}

fn coin(out: &mut Overlay, x: f32, y: f32, size: f32) {
    out.icon(Icon::Coin, x, y, size, [1.0, 0.8, 0.3, 1.0]);
}

/// 금빛 바탕 위의 짙은 글자 (그늘 없이)
fn label_plain(out: &mut Overlay, text: &str, x: f32, y: f32, size: f32) {
    let mut t = Text::new(text, Anchor::Screen { x, y }, size, ui::INK);
    t.pivot = (0.5, 0.5);
    out.texts.push(t);
}

#[cfg(test)]
mod tests {
    use super::*;
    use terrive_shared::items::{COFFEE, COOKIE};

    fn counter(coins: i64, items: &[(ItemId, u32)]) -> (Windows, WalletView, Shop) {
        let map = terrive_shared::map::WorldMap::build();
        let shop = map
            .shops
            .iter()
            .find(|s| s.name == "사무실 카페")
            .unwrap()
            .clone();
        let wallet = WalletView {
            coins,
            items: items.to_vec(),
            known: true,
        };
        let mut w = Windows::default();
        w.sync_context(Context::Shop(0));
        w.sync_slots(items);
        w.shop_window(0, &shop, &wallet, &mut Overlay::default());
        (w, wallet, shop)
    }

    fn click(w: &mut Windows, spot: Spot) {
        let r = w
            .hots
            .iter()
            .find(|(_, h)| *h == Hot::Shop(spot))
            .unwrap_or_else(|| panic!("{spot:?} 없음"))
            .0;
        w.mouse_move(r.x + r.w / 2.0, r.y + r.h / 2.0);
        w.mouse_button(MouseButton::Left, true, false);
        w.mouse_button(MouseButton::Left, false, false);
    }

    #[test]
    fn pick_count_and_buy() {
        let (mut w, wallet, shop) = counter(1000, &[]);
        click(&mut w, Spot::Pick(0));
        assert!(w.commands.is_empty(), "고르기만 해서는 사지 않는다");
        click(&mut w, Spot::Count(Step::Most));
        click(&mut w, Spot::Count(Step::By(-1)));
        w.shop_window(0, &shop, &wallet, &mut Overlay::default());
        click(&mut w, Spot::Deal);
        // 150코인짜리를 1000코인으로: 최대 6개에서 하나 뺀 것
        let bought = Command::Trade {
            item: COFFEE,
            count: 5,
        };
        assert_eq!(w.commands, [bought]);
        // 가방에 들어오면 고맙다고 한다
        assert!(!w.take_thanks());
        w.sync_slots(&[(COFFEE, 5)]);
        assert!(w.take_thanks() && !w.take_thanks());
        assert!(w.shop.said.as_deref().unwrap().contains("5개"));
    }

    #[test]
    fn number_key_picks_first_and_buys_on_the_second_press() {
        let (mut w, ..) = counter(1000, &[]);
        w.shop_key(2);
        assert!(w.commands.is_empty());
        w.shop_key(2);
        let bought = Command::Trade {
            item: COOKIE,
            count: 1,
        };
        assert_eq!(w.commands, [bought]);
        w.shop_key(8);
        assert_eq!(w.commands.len(), 1, "없는 칸은 아무 일도 없다");
    }

    #[test]
    fn cannot_buy_without_money() {
        let (mut w, ..) = counter(100, &[]);
        assert!(!w.hots.iter().any(|(_, h)| *h == Hot::Shop(Spot::Deal)));
        w.shop_key(0);
        assert!(w.commands.is_empty());
        assert_eq!(
            why_not(100, (COFFEE, 150, true), true),
            "50 코인이 모자라요"
        );
    }

    /// 어느 가게든, 어느 화면 크기에서든 창이 화면 안에 들어온다
    #[test]
    fn fits_the_screen_in_every_shop() {
        let map = terrive_shared::map::WorldMap::build();
        let wallet = WalletView::default();
        for screen in [
            (1280.0, 720.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (1024.0, 640.0),
        ] {
            for (i, shop) in map.shops.iter().enumerate() {
                for selling in [false, true] {
                    let mut w = Windows {
                        screen,
                        ..Default::default()
                    };
                    w.shop.selling = selling && !shop.buys.is_empty();
                    w.shop_window(i as u16, shop, &wallet, &mut Overlay::default());
                    let (x, y) = w.position(Kind::Shop);
                    let (ww, h) = w.shop.size;
                    let fits = x >= 0.0 && x + ww <= screen.0 && y + h <= screen.1;
                    assert!(fits, "{} {screen:?} {x} {y} {ww} {h}", shop.name);
                }
            }
        }
    }
}
