//! 화면 그림표(아이콘): 모두 이 파일의 도형 식으로 직접 그린다 (외부 그림 없음).
//!
//! 그림표마다 가장자리까지의 거리(SDF)를 글자 아틀라스 아래쪽 칸에 한 번 구워 둔다.
//! 거리로 그리므로 어떤 크기로 그려도 또렷하고, 같은 그림으로 테두리·빛 번짐도 그린다.

use crate::text::ATLAS_SIZE;

/// 그림표 한 칸 (px)
pub(crate) const CELL: u32 = 64;
/// 아틀라스 아래에서 그림표가 차지하는 줄 수
pub(crate) const ROWS: u32 = 2;
/// 거리를 담는 폭 (칸 px): 이 거리 밖/안은 0/1로 잘린다
pub(crate) const SPREAD: f32 = 8.0;
/// 그림 크기: 단위 1 = 칸 px
const UNIT: f32 = 26.0;

/// 그림표 종류
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Bag,
    Map,
    Menu,
    Gear,
    Play,
    Power,
    Keyboard,
    Mouse,
    Coin,
    Shop,
    Office,
    Home,
    Flag,
    Ball,
    Person,
    People,
    Pin,
    Clock,
    Sun,
    Moon,
    Cloud,
    Rain,
    Snow,
    Run,
    Jump,
    Smile,
    Chat,
    Fish,
    Leaf,
    Hand,
    Swap,
    Compass,
    Cup,
    Sandwich,
    Cookie,
    Bouquet,
    Pot,
    Chair,
    Table,
    Rug,
    Lamp,
    Shelf,
    Sofa,
    Bed,
    Rod,
    Seed,
    Lettuce,
    Tomato,
    Berry,
    Sunflower,
    Book,
    Close,
    Drop,
    Glasses,
    Scarf,
    Satchel,
    StrawHat,
    Hairpin,
    Beret,
    Sweater,
    Hoodie,
    Parcel,
}

impl Icon {
    pub const ALL: [Icon; 62] = [
        Icon::Bag,
        Icon::Map,
        Icon::Menu,
        Icon::Gear,
        Icon::Play,
        Icon::Power,
        Icon::Keyboard,
        Icon::Mouse,
        Icon::Coin,
        Icon::Shop,
        Icon::Office,
        Icon::Home,
        Icon::Flag,
        Icon::Ball,
        Icon::Person,
        Icon::People,
        Icon::Pin,
        Icon::Clock,
        Icon::Sun,
        Icon::Moon,
        Icon::Cloud,
        Icon::Rain,
        Icon::Snow,
        Icon::Run,
        Icon::Jump,
        Icon::Smile,
        Icon::Chat,
        Icon::Fish,
        Icon::Leaf,
        Icon::Hand,
        Icon::Swap,
        Icon::Compass,
        Icon::Cup,
        Icon::Sandwich,
        Icon::Cookie,
        Icon::Bouquet,
        Icon::Pot,
        Icon::Chair,
        Icon::Table,
        Icon::Rug,
        Icon::Lamp,
        Icon::Shelf,
        Icon::Sofa,
        Icon::Bed,
        Icon::Rod,
        Icon::Seed,
        Icon::Lettuce,
        Icon::Tomato,
        Icon::Berry,
        Icon::Sunflower,
        Icon::Book,
        Icon::Close,
        Icon::Drop,
        Icon::Glasses,
        Icon::Scarf,
        Icon::Satchel,
        Icon::StrawHat,
        Icon::Hairpin,
        Icon::Beret,
        Icon::Sweater,
        Icon::Hoodie,
        Icon::Parcel,
    ];

    fn index(self) -> u32 {
        Icon::ALL.iter().position(|i| *i == self).unwrap_or(0) as u32
    }

    /// 아틀라스 안 자리 (0~1)
    pub(crate) fn uv(self) -> [f32; 4] {
        let per_row = ATLAS_SIZE / CELL;
        let i = self.index();
        let x = (i % per_row) * CELL;
        let y = ATLAS_SIZE - ROWS * CELL + (i / per_row) * CELL;
        let s = ATLAS_SIZE as f32;
        [
            x as f32 / s,
            y as f32 / s,
            (x + CELL) as f32 / s,
            (y + CELL) as f32 / s,
        ]
    }

    /// 거리 (단위 공간, 안쪽 음수). p: 가운데 (0,0), 아래가 +y, 그림은 ±1 안
    fn sdf(self, p: V) -> f32 {
        match self {
            Icon::Bag => {
                let body = rbox(p - v(0.0, 0.25), v(0.82, 0.55), 0.18);
                let handle = (circle(p - v(0.0, -0.3), 0.48).abs() - 0.09).max(p.y + 0.3);
                let clasp = rbox(p - v(0.0, 0.08), v(0.16, 0.1), 0.04);
                body.min(handle).max(-clasp)
            }
            Icon::Map => {
                let pts = [
                    v(-0.85, -0.6),
                    v(-0.28, -0.8),
                    v(0.28, -0.6),
                    v(0.85, -0.8),
                    v(0.85, 0.6),
                    v(0.28, 0.8),
                    v(-0.28, 0.6),
                    v(-0.85, 0.8),
                ];
                let folds = segment(p, v(-0.28, -0.8), v(-0.28, 0.6)).min(segment(
                    p,
                    v(0.28, -0.6),
                    v(0.28, 0.8),
                )) - 0.05;
                polygon(p, &pts).max(-folds)
            }
            Icon::Menu => {
                let bar = |y: f32| rbox(p - v(0.0, y), v(0.8, 0.1), 0.1);
                bar(-0.52).min(bar(0.0)).min(bar(0.52))
            }
            Icon::Gear => {
                let mut d = circle(p, 0.58);
                for k in 0..8 {
                    let a = k as f32 / 8.0 * std::f32::consts::TAU;
                    let q = rotate(p, -a);
                    d = d.min(rbox(q - v(0.0, -0.72), v(0.16, 0.2), 0.05));
                }
                d.max(-circle(p, 0.24))
            }
            Icon::Play => polygon(p, &[v(-0.5, -0.75), v(0.75, 0.0), v(-0.5, 0.75)]) - 0.06,
            Icon::Power => {
                let ring = circle(p - v(0.0, 0.08), 0.68).abs() - 0.11;
                let gap = polygon(p, &[v(0.0, 0.05), v(-0.6, -1.2), v(0.6, -1.2)]);
                let bar = segment(p, v(0.0, -0.85), v(0.0, -0.1)) - 0.11;
                ring.max(-gap).min(bar)
            }
            Icon::Keyboard => {
                let frame = rbox(p, v(0.9, 0.55), 0.14);
                let mut keys = 1e9f32;
                for row in 0..2 {
                    for col in 0..4 {
                        let c = v(-0.54 + col as f32 * 0.36, -0.22 + row as f32 * 0.3);
                        keys = keys.min(rbox(p - c, v(0.1, 0.08), 0.03));
                    }
                }
                let space = rbox(p - v(0.0, 0.33), v(0.4, 0.07), 0.03);
                frame.max(-keys).max(-space)
            }
            Icon::Mouse => {
                let body = rbox(p - v(0.0, 0.05), v(0.52, 0.82), 0.5);
                let line = segment(p, v(0.0, -0.75), v(0.0, -0.3)) - 0.06;
                let wheel_gap = rbox(p - v(0.0, -0.28), v(0.52, 0.04), 0.0);
                body.max(-line).max(-wheel_gap)
            }
            Icon::Coin => {
                let outer = circle(p, 0.85);
                let groove = circle(p, 0.62).abs() - 0.06;
                let mark = rbox(p, v(0.1, 0.32), 0.05);
                outer.max(-groove).max(-mark)
            }
            Icon::Shop => {
                let awning = polygon(
                    p,
                    &[v(-0.9, -0.2), v(-0.7, -0.75), v(0.7, -0.75), v(0.9, -0.2)],
                );
                let scallop = (0..4)
                    .map(|k| circle(p - v(-0.68 + k as f32 * 0.45, -0.2), 0.23))
                    .fold(1e9f32, f32::min);
                let body = rbox(p - v(0.0, 0.42), v(0.7, 0.42), 0.06);
                let door = rbox(p - v(0.0, 0.55), v(0.18, 0.3), 0.04);
                awning.min(scallop).min(body.max(-door))
            }
            Icon::Office => {
                let tower = rbox(p - v(0.0, 0.05), v(0.55, 0.85), 0.06);
                let mut win = 1e9f32;
                for row in 0..4 {
                    for col in 0..2 {
                        let c = v(-0.22 + col as f32 * 0.44, -0.55 + row as f32 * 0.33);
                        win = win.min(rbox(p - c, v(0.11, 0.08), 0.02));
                    }
                }
                let door = rbox(p - v(0.0, 0.8), v(0.15, 0.15), 0.02);
                tower.max(-win).max(-door)
            }
            Icon::Home => {
                let roof = polygon(p, &[v(0.0, -0.88), v(0.95, -0.05), v(-0.95, -0.05)]);
                let body = rbox(p - v(0.0, 0.38), v(0.62, 0.48), 0.04);
                let door = rbox(p - v(0.0, 0.58), v(0.17, 0.3), 0.04);
                roof.min(body).max(-door)
            }
            Icon::Flag => {
                let pole = segment(p, v(-0.55, -0.85), v(-0.55, 0.9)) - 0.08;
                let cloth = polygon(p, &[v(-0.5, -0.82), v(0.8, -0.5), v(-0.5, -0.12)]);
                pole.min(cloth)
            }
            Icon::Ball => {
                let ball = circle(p, 0.85);
                let seam = (circle(p - v(-1.2, 0.0), 0.95).abs() - 0.06)
                    .min(circle(p - v(1.2, 0.0), 0.95).abs() - 0.06)
                    .min(segment(p, v(0.0, -0.9), v(0.0, 0.9)) - 0.06);
                ball.max(-seam)
            }
            Icon::Person => {
                let head = circle(p - v(0.0, -0.45), 0.34);
                let body = rbox(p - v(0.0, 0.55), v(0.62, 0.38), 0.36).max(p.y - 0.85);
                head.min(body)
            }
            Icon::People => {
                let one = |c: V, s: f32| {
                    let q = (p - c) * (1.0 / s);
                    let head = circle(q - v(0.0, -0.45), 0.32);
                    let body = rbox(q - v(0.0, 0.55), v(0.6, 0.38), 0.36).max(q.y - 0.85);
                    head.min(body) * s
                };
                let back = one(v(0.38, -0.05), 0.78);
                let front = one(v(-0.25, 0.1), 0.85);
                back.max(-(front - 0.1)).min(front)
            }
            Icon::Pin => {
                let head = circle(p - v(0.0, -0.3), 0.58);
                let tip = polygon(p, &[v(-0.5, -0.05), v(0.5, -0.05), v(0.0, 0.92)]);
                head.min(tip).max(-circle(p - v(0.0, -0.3), 0.22))
            }
            Icon::Clock => {
                let ring = circle(p, 0.8).abs() - 0.1;
                let hands = (segment(p, v(0.0, 0.0), v(0.0, -0.5)) - 0.08)
                    .min(segment(p, v(0.0, 0.0), v(0.35, 0.18)) - 0.08);
                ring.min(hands)
            }
            Icon::Sun => {
                let mut d = circle(p, 0.42);
                for k in 0..8 {
                    let a = k as f32 / 8.0 * std::f32::consts::TAU;
                    let dir = v(a.cos(), a.sin());
                    d = d.min(segment(p, dir * 0.62, dir * 0.88) - 0.08);
                }
                d
            }
            Icon::Moon => circle(p, 0.78).max(-circle(p - v(0.38, -0.3), 0.62)),
            Icon::Cloud => cloud(p),
            Icon::Rain => {
                let c = cloud((p - v(0.0, -0.28)) * (1.0 / 0.8)) * 0.8;
                let drops = (0..3)
                    .map(|k| {
                        let x = -0.4 + k as f32 * 0.4;
                        segment(p, v(x + 0.06, 0.42), v(x - 0.06, 0.78)) - 0.07
                    })
                    .fold(1e9f32, f32::min);
                c.min(drops)
            }
            Icon::Snow => {
                let mut d = 1e9f32;
                for k in 0..3 {
                    let a = k as f32 / 3.0 * std::f32::consts::PI;
                    let dir = v(a.cos(), a.sin());
                    d = d.min(segment(p, dir * -0.8, dir * 0.8) - 0.08);
                }
                d.min(circle(p, 0.2))
            }
            Icon::Run => {
                let chev = |dx: f32| {
                    (segment(p, v(-0.35 + dx, -0.6), v(0.15 + dx, 0.0)).min(segment(
                        p,
                        v(0.15 + dx, 0.0),
                        v(-0.35 + dx, 0.6),
                    ))) - 0.13
                };
                chev(-0.25).min(chev(0.35))
            }
            Icon::Jump => {
                let up = (segment(p, v(-0.55, -0.05), v(0.0, -0.6)).min(segment(
                    p,
                    v(0.0, -0.6),
                    v(0.55, -0.05),
                ))) - 0.13;
                let stem = segment(p, v(0.0, -0.5), v(0.0, 0.3)) - 0.13;
                let ground = rbox(p - v(0.0, 0.7), v(0.75, 0.09), 0.09);
                up.min(stem).min(ground)
            }
            Icon::Smile => {
                let face = circle(p, 0.85);
                let eyes = circle(p - v(-0.3, -0.22), 0.11).min(circle(p - v(0.3, -0.22), 0.11));
                let mouth = (circle(p - v(0.0, 0.0), 0.45).abs() - 0.08).max(-(p.y - 0.15));
                face.max(-eyes).max(-mouth)
            }
            Icon::Chat => {
                let bubble = rbox(p - v(0.0, -0.12), v(0.85, 0.6), 0.3);
                let tail = polygon(p, &[v(-0.45, 0.3), v(-0.05, 0.3), v(-0.55, 0.85)]);
                let dots = (0..3)
                    .map(|k| circle(p - v(-0.4 + k as f32 * 0.4, -0.12), 0.1))
                    .fold(1e9f32, f32::min);
                bubble.min(tail).max(-dots)
            }
            Icon::Fish => {
                let body = circle(v(p.x / 1.6, p.y) - v(0.08, 0.0), 0.46) * 1.2;
                let tail = polygon(p, &[v(0.55, 0.0), v(0.95, -0.42), v(0.95, 0.42)]);
                let eye = circle(p - v(-0.45, -0.08), 0.08);
                body.min(tail).max(-eye)
            }
            Icon::Leaf => {
                let q = rotate(p, -0.7);
                let leaf = circle(q - v(0.42, 0.0), 0.75).max(circle(q - v(-0.42, 0.0), 0.75));
                let vein = segment(q, v(0.0, -0.55), v(0.0, 0.85)) - 0.05;
                leaf.max(-vein)
                    .min(segment(q, v(0.0, 0.55), v(0.0, 0.95)) - 0.06)
            }
            Icon::Hand => {
                let palm = rbox(p - v(0.0, 0.32), v(0.48, 0.45), 0.25);
                let mut d = palm;
                for k in 0..4 {
                    let x = -0.36 + k as f32 * 0.24;
                    let top = if k == 1 || k == 2 { -0.8 } else { -0.62 };
                    d = d.min(segment(p, v(x, top), v(x, 0.1)) - 0.1);
                }
                d.min(segment(p, v(0.45, 0.3), v(0.8, -0.1)) - 0.1)
            }
            Icon::Swap => {
                let a = (segment(p, v(-0.7, -0.35), v(0.65, -0.35)) - 0.09)
                    .min(polygon(p, &[v(0.85, -0.35), v(0.4, -0.72), v(0.4, 0.02)]));
                let b = (segment(p, v(0.7, 0.4), v(-0.65, 0.4)) - 0.09)
                    .min(polygon(p, &[v(-0.85, 0.4), v(-0.4, 0.03), v(-0.4, 0.77)]));
                a.min(b)
            }
            Icon::Compass => {
                let ring = circle(p, 0.85).abs() - 0.08;
                let needle = polygon(p, &[v(0.0, -0.62), v(0.2, 0.0), v(0.0, 0.62), v(-0.2, 0.0)]);
                ring.min(needle)
            }
            Icon::Cup => {
                let body = rbox(p - v(-0.12, 0.12), v(0.5, 0.5), 0.16);
                let handle = (circle(p - v(0.42, 0.08), 0.28).abs() - 0.09).max(0.3 - p.x);
                let steam = (segment(p, v(-0.3, -0.5), v(-0.2, -0.9)) - 0.06)
                    .min(segment(p, v(0.02, -0.5), v(0.12, -0.9)) - 0.06);
                let saucer = rbox(p - v(0.0, 0.75), v(0.85, 0.08), 0.08);
                body.min(handle).min(steam).min(saucer)
            }
            Icon::Sandwich => {
                let bread = polygon(p, &[v(-0.88, 0.6), v(0.88, 0.6), v(0.0, -0.72)]);
                let gap = segment(p, v(-0.7, 0.28), v(0.7, 0.28)) - 0.06;
                bread.max(-gap)
            }
            Icon::Cookie => {
                let mut d = circle(p, 0.8);
                for c in [
                    v(-0.3, -0.3),
                    v(0.3, -0.1),
                    v(-0.1, 0.35),
                    v(0.38, 0.4),
                    v(-0.45, 0.2),
                ] {
                    d = d.max(-circle(p - c, 0.11));
                }
                d
            }
            Icon::Bouquet => {
                let mut d = polygon(
                    p,
                    &[v(-0.45, 0.0), v(0.45, 0.0), v(0.12, 0.92), v(-0.12, 0.92)],
                );
                for c in [v(-0.4, -0.38), v(0.38, -0.42), v(0.0, -0.68)] {
                    d = d.min(circle(p - c, 0.27));
                }
                d.min(segment(p, v(-0.4, -0.3), v(0.0, 0.1)) - 0.06)
                    .min(segment(p, v(0.38, -0.3), v(0.0, 0.1)) - 0.06)
            }
            Icon::Pot => {
                let pot = polygon(
                    p,
                    &[v(-0.5, 0.2), v(0.5, 0.2), v(0.36, 0.92), v(-0.36, 0.92)],
                );
                let rim = rbox(p - v(0.0, 0.2), v(0.6, 0.1), 0.05);
                let leaves = (segment(p, v(0.0, 0.05), v(-0.45, -0.5)) - 0.17)
                    .min(segment(p, v(0.0, 0.05), v(0.45, -0.55)) - 0.17)
                    .min(segment(p, v(0.0, 0.05), v(0.0, -0.8)) - 0.14);
                pot.min(rim).min(leaves.max(p.y - 0.08))
            }
            Icon::Chair => (segment(p, v(-0.42, -0.85), v(-0.42, 0.85)) - 0.1)
                .min(rbox(p - v(0.05, 0.12), v(0.52, 0.1), 0.05))
                .min(segment(p, v(0.47, 0.12), v(0.47, 0.85)) - 0.09),
            Icon::Table => rbox(p - v(0.0, -0.32), v(0.92, 0.12), 0.06)
                .min(segment(p, v(-0.68, -0.3), v(-0.68, 0.8)) - 0.09)
                .min(segment(p, v(0.68, -0.3), v(0.68, 0.8)) - 0.09),
            Icon::Rug => {
                let mut d =
                    rbox(p, v(0.8, 0.55), 0.08).max(-(rbox(p, v(0.58, 0.33), 0.05).abs() - 0.05));
                for k in 0..5 {
                    let y = -0.44 + k as f32 * 0.22;
                    d = d
                        .min(segment(p, v(-0.8, y), v(-0.98, y)) - 0.04)
                        .min(segment(p, v(0.8, y), v(0.98, y)) - 0.04);
                }
                d
            }
            Icon::Lamp => polygon(
                p,
                &[
                    v(-0.52, -0.15),
                    v(0.52, -0.15),
                    v(0.3, -0.85),
                    v(-0.3, -0.85),
                ],
            )
            .min(segment(p, v(0.0, -0.15), v(0.0, 0.75)) - 0.07)
            .min(rbox(p - v(0.0, 0.8), v(0.42, 0.09), 0.06)),
            Icon::Shelf => {
                let mut d = rbox(p, v(0.72, 0.9), 0.05)
                    .max(-rbox(p - v(0.0, -0.43), v(0.56, 0.32), 0.02))
                    .max(-rbox(p - v(0.0, 0.43), v(0.56, 0.32), 0.02));
                for k in 0..4 {
                    let x = -0.4 + k as f32 * 0.24;
                    let tall = if k == 2 { 0.2 } else { 0.26 };
                    d = d.min(rbox(p - v(x, -0.43 + 0.3 - tall), v(0.07, tall), 0.02));
                }
                d.min(rbox(p - v(-0.25, 0.5), v(0.25, 0.22), 0.03))
            }
            Icon::Sofa => {
                let seat = rbox(p - v(0.0, 0.25), v(0.9, 0.28), 0.12);
                let back = rbox(p - v(0.0, -0.22), v(0.68, 0.36), 0.16);
                let arms = rbox(v(p.x.abs(), p.y) - v(0.78, 0.04), v(0.17, 0.42), 0.12);
                let legs = rbox(v(p.x.abs(), p.y) - v(0.7, 0.62), v(0.07, 0.12), 0.03);
                seat.min(back)
                    .max(-(segment(p, v(-0.6, 0.03), v(0.6, 0.03)) - 0.04))
                    .min(arms)
                    .min(legs)
            }
            Icon::Bed => rbox(p - v(-0.78, 0.05), v(0.12, 0.62), 0.06)
                .min(rbox(p - v(0.1, 0.32), v(0.86, 0.2), 0.06))
                .min(rbox(p - v(-0.42, 0.0), v(0.22, 0.12), 0.08))
                .min(rbox(p - v(0.28, 0.03), v(0.6, 0.15), 0.08))
                .min(segment(p, v(0.86, 0.4), v(0.86, 0.72)) - 0.07),
            Icon::Rod => {
                let pole = segment(p, v(-0.85, 0.85), v(0.72, -0.85)) - 0.07;
                let line = segment(p, v(0.72, -0.85), v(0.72, 0.35)) - 0.035;
                let reel = circle(p - v(-0.45, 0.45), 0.16);
                let hook = (circle(p - v(0.6, 0.45), 0.13).abs() - 0.045).max(0.42 - p.y);
                pole.min(line).min(reel).min(hook)
            }
            Icon::Seed => {
                let seed = |c: V, a: f32| {
                    let q = rotate(p - c, a);
                    circle(v(q.x / 0.62, q.y), 0.34) * 0.62
                };
                seed(v(-0.42, 0.3), 0.6)
                    .min(seed(v(0.38, 0.35), -0.5))
                    .min(seed(v(0.0, -0.35), 0.1))
            }
            Icon::Lettuce => {
                let head = circle(p - v(0.0, 0.08), 0.8);
                let veins = (segment(p, v(0.0, 0.8), v(-0.42, -0.3)) - 0.05)
                    .min(segment(p, v(0.0, 0.8), v(0.0, -0.55)) - 0.05)
                    .min(segment(p, v(0.0, 0.8), v(0.42, -0.3)) - 0.05);
                head.max(-veins)
            }
            Icon::Tomato => {
                let body = circle(v(p.x / 1.08, p.y - 0.15), 0.72);
                let mut star = Vec::new();
                for k in 0..10 {
                    let a = k as f32 / 10.0 * std::f32::consts::TAU;
                    let r = if k % 2 == 0 { 0.42 } else { 0.14 };
                    star.push(v(a.sin() * r, -0.5 - a.cos() * r * 0.55));
                }
                body.max(-polygon(p, &star))
                    .min(segment(p, v(0.0, -0.55), v(0.12, -0.92)) - 0.07)
            }
            Icon::Berry => {
                let mut d = polygon(p, &[v(-0.72, -0.3), v(0.72, -0.3), v(0.0, 0.9)])
                    .min(circle(p - v(-0.34, -0.25), 0.4))
                    .min(circle(p - v(0.34, -0.25), 0.4));
                for c in [
                    v(-0.3, -0.15),
                    v(0.3, -0.15),
                    v(0.0, 0.1),
                    v(-0.18, 0.4),
                    v(0.18, 0.4),
                ] {
                    d = d.max(-circle(p - c, 0.06));
                }
                d.max(-0.58 - p.y)
                    .min(rbox(p - v(0.0, -0.72), v(0.4, 0.09), 0.09))
            }
            Icon::Sunflower => {
                let mut petals = f32::MAX;
                for k in 0..10 {
                    let q = rotate(p, k as f32 / 10.0 * std::f32::consts::TAU);
                    petals = petals.min(circle(v(q.x * 2.3, q.y + 0.6), 0.32) / 2.3);
                }
                petals
                    .min(circle(p, 0.36))
                    .max(-(circle(p, 0.4).abs() - 0.04))
            }
            Icon::Book => {
                let page = |s: f32| {
                    polygon(
                        p,
                        &[
                            v(-0.92 * s, -0.62),
                            v(-0.06 * s, -0.48),
                            v(-0.06 * s, 0.75),
                            v(-0.92 * s, 0.6),
                        ],
                    )
                };
                let lines = (segment(v(p.x.abs(), p.y), v(0.25, -0.22), v(0.72, -0.3)) - 0.035)
                    .min(segment(v(p.x.abs(), p.y), v(0.25, 0.05), v(0.72, -0.02)) - 0.035)
                    .min(segment(v(p.x.abs(), p.y), v(0.25, 0.32), v(0.72, 0.25)) - 0.035);
                page(1.0).min(page(-1.0)).max(-lines)
            }
            Icon::Close => (segment(p, v(-0.6, -0.6), v(0.6, 0.6)) - 0.13)
                .min(segment(p, v(0.6, -0.6), v(-0.6, 0.6)) - 0.13),
            Icon::Drop => (segment(p, v(0.0, -0.85), v(0.0, 0.1)) - 0.1)
                .min(polygon(p, &[v(-0.45, 0.0), v(0.45, 0.0), v(0.0, 0.5)]))
                .min(rbox(p - v(0.0, 0.8), v(0.82, 0.08), 0.08)),
            Icon::Glasses => {
                let q = v(p.x.abs(), p.y);
                let lens = circle(q - v(0.45, 0.1), 0.36).abs() - 0.08;
                let bridge = segment(p, v(-0.1, 0.02), v(0.1, 0.02)) - 0.07;
                let arm = segment(q, v(0.8, 0.0), v(0.92, -0.3)) - 0.07;
                lens.min(bridge).min(arm)
            }
            Icon::Scarf => {
                let wrap = rbox(p - v(0.0, -0.4), v(0.72, 0.24), 0.22);
                let tail = rbox(rotate(p - v(0.22, 0.3), 0.12), v(0.2, 0.52), 0.05);
                let fringe = (segment(p, v(0.02, 0.62), v(0.42, 0.57)) - 0.04)
                    .min(segment(p, v(-0.5, -0.36), v(0.5, -0.36)) - 0.035);
                wrap.min(tail).max(-fringe)
            }
            Icon::Satchel => {
                let body = rbox(p - v(0.0, 0.18), v(0.62, 0.66), 0.22);
                let handle = (circle(p - v(0.0, -0.52), 0.24).abs() - 0.08).max(p.y + 0.42);
                let pocket = rbox(p - v(0.0, 0.42), v(0.4, 0.24), 0.08).abs() - 0.045;
                let flap = segment(p, v(-0.5, -0.02), v(0.5, -0.02)) - 0.045;
                body.min(handle).max(-pocket).max(-flap)
            }
            Icon::StrawHat => {
                let brim = circle(v(p.x, (p.y - 0.32) * 3.4), 0.92) / 3.4;
                let crown = rbox(p - v(0.0, -0.1), v(0.48, 0.42), 0.26);
                let band = segment(p, v(-0.48, 0.12), v(0.48, 0.12)) - 0.05;
                brim.min(crown).max(-band)
            }
            Icon::Hairpin => {
                let mut petals = f32::MAX;
                for k in 0..5 {
                    let q = rotate(p - v(-0.2, -0.2), k as f32 / 5.0 * std::f32::consts::TAU);
                    petals = petals.min(circle(q - v(0.0, -0.36), 0.27));
                }
                let core = circle(p - v(-0.2, -0.2), 0.2).abs() - 0.045;
                let pin = segment(p, v(0.2, 0.2), v(0.8, 0.8)) - 0.08;
                petals.max(-core).min(pin)
            }
            Icon::Beret => {
                let q = rotate(p - v(0.0, 0.0), 0.2);
                let top = circle(v(q.x, q.y * 1.9), 0.85) / 1.9;
                let band = rbox(q - v(0.0, 0.42), v(0.5, 0.1), 0.08);
                let stem = segment(q, v(0.05, -0.45), v(0.1, -0.68)) - 0.06;
                let gap = segment(q, v(-0.5, 0.29), v(0.5, 0.29)) - 0.035;
                top.min(band).max(-gap).min(stem)
            }
            Icon::Sweater => {
                let q = v(p.x.abs(), p.y);
                let body = rbox(p - v(0.0, 0.12), v(0.46, 0.62), 0.08);
                let sleeve = segment(q, v(0.42, -0.32), v(0.76, 0.42)) - 0.17;
                let neck = circle(p - v(0.0, -0.56), 0.2);
                let knit = (segment(p, v(-0.4, 0.0), v(0.4, 0.0)) - 0.035)
                    .min(segment(p, v(-0.4, 0.2), v(0.4, 0.2)) - 0.035)
                    .min(segment(p, v(-0.4, 0.56), v(0.4, 0.56)) - 0.035);
                body.min(sleeve).max(-neck).max(-knit)
            }
            Icon::Hoodie => {
                let q = v(p.x.abs(), p.y);
                let body = rbox(p - v(0.0, 0.2), v(0.46, 0.58), 0.08);
                let sleeve = segment(q, v(0.42, -0.2), v(0.76, 0.48)) - 0.17;
                let hood = circle(p - v(0.0, -0.46), 0.42);
                let face = circle(p - v(0.0, -0.42), 0.22);
                let strings = segment(q, v(0.1, -0.12), v(0.12, 0.14)) - 0.03;
                let pocket = rbox(p - v(0.0, 0.46), v(0.28, 0.14), 0.06).abs() - 0.035;
                body.min(sleeve)
                    .min(hood)
                    .max(-face)
                    .max(-strings)
                    .max(-pocket)
            }
            Icon::Parcel => {
                let body = rbox(p - v(0.0, 0.16), v(0.72, 0.58), 0.08);
                let ribbon = (segment(p, v(0.0, -0.4), v(0.0, 0.76)) - 0.06)
                    .min(segment(p, v(-0.72, 0.1), v(0.72, 0.1)) - 0.06);
                let bow = circle(v(p.x.abs() - 0.24, p.y + 0.62), 0.2).abs() - 0.065;
                body.max(-ribbon).min(bow)
            }
        }
    }
}

fn cloud(p: V) -> f32 {
    circle(p - v(-0.35, 0.12), 0.38)
        .min(circle(p - v(0.1, -0.12), 0.48))
        .min(circle(p - v(0.5, 0.15), 0.34))
        .min(rbox(p - v(0.05, 0.3), v(0.75, 0.2), 0.2))
}

/// 아틀라스 아래 칸들에 모든 그림표를 굽는다
pub(crate) fn bake(pixels: &mut [u8]) {
    let per_row = ATLAS_SIZE / CELL;
    for (i, icon) in Icon::ALL.iter().enumerate() {
        let i = i as u32;
        let x0 = (i % per_row) * CELL;
        let y0 = ATLAS_SIZE - ROWS * CELL + (i / per_row) * CELL;
        for y in 0..CELL {
            for x in 0..CELL {
                let p = v(
                    (x as f32 + 0.5 - CELL as f32 / 2.0) / UNIT,
                    (y as f32 + 0.5 - CELL as f32 / 2.0) / UNIT,
                );
                let d = icon.sdf(p) * UNIT;
                let s = (0.5 - d / (SPREAD * 2.0)).clamp(0.0, 1.0);
                pixels[((y0 + y) * ATLAS_SIZE + x0 + x) as usize] = (s * 255.0).round() as u8;
            }
        }
    }
}

// ---------------------------------------------------------------- 도형 식

#[derive(Debug, Clone, Copy)]
struct V {
    x: f32,
    y: f32,
}

fn v(x: f32, y: f32) -> V {
    V { x, y }
}

impl std::ops::Sub for V {
    type Output = V;
    fn sub(self, o: V) -> V {
        v(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<f32> for V {
    type Output = V;
    fn mul(self, k: f32) -> V {
        v(self.x * k, self.y * k)
    }
}

impl V {
    fn dot(self, o: V) -> f32 {
        self.x * o.x + self.y * o.y
    }
    fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
}

fn rotate(p: V, a: f32) -> V {
    let (s, c) = a.sin_cos();
    v(c * p.x - s * p.y, s * p.x + c * p.y)
}

fn circle(p: V, r: f32) -> f32 {
    p.len() - r
}

/// 둥근 상자: 반폭·반높이 `half`, 모서리 반지름 `r`
fn rbox(p: V, half: V, r: f32) -> f32 {
    let q = v(p.x.abs() - half.x + r, p.y.abs() - half.y + r);
    v(q.x.max(0.0), q.y.max(0.0)).len() + q.x.max(q.y).min(0.0) - r
}

fn segment(p: V, a: V, b: V) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * h).len()
}

/// 다각형 (꼭짓점 순서 상관없음)
fn polygon(p: V, pts: &[V]) -> f32 {
    let mut d = (p - pts[0]).dot(p - pts[0]);
    let mut s = 1.0f32;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let e = pts[j] - pts[i];
        let w = p - pts[i];
        let b = w - e * (w.dot(e) / e.dot(e)).clamp(0.0, 1.0);
        d = d.min(b.dot(b));
        let c = [p.y >= pts[i].y, p.y < pts[j].y, e.x * w.y > e.y * w.x];
        if (c[0] && c[1] && c[2]) || (!c[0] && !c[1] && !c[2]) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_ink_and_space() {
        let mut px = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE) as usize];
        bake(&mut px);
        for icon in Icon::ALL {
            let [u0, v0, ..] = icon.uv();
            let (x0, y0) = (
                (u0 * ATLAS_SIZE as f32) as u32,
                (v0 * ATLAS_SIZE as f32) as u32,
            );
            let mut ink = 0;
            for y in 0..CELL {
                for x in 0..CELL {
                    if px[((y0 + y) * ATLAS_SIZE + x0 + x) as usize] > 127 {
                        ink += 1;
                    }
                }
            }
            let total = CELL * CELL;
            assert!(ink > total / 30 && ink < total * 2 / 3, "{icon:?}: {ink}");
        }
        // ICON_PNG=경로 를 주면 그림표 칸을 그림으로 저장한다 (눈으로 확인용)
        if let Ok(path) = std::env::var("ICON_PNG") {
            let (w, h) = (ATLAS_SIZE, ROWS * CELL);
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for y in ATLAS_SIZE - h..ATLAS_SIZE {
                for x in 0..w {
                    let s = px[(y * ATLAS_SIZE + x) as usize] as f32 / 255.0;
                    let a = ((s - 0.5) * 8.0 + 0.5).clamp(0.0, 1.0);
                    let c = (255.0 * (1.0 - a)) as u8;
                    rgba.extend_from_slice(&[c, c, c, 255]);
                }
            }
            std::fs::write(path, crate::png::encode_rgba(w, h, &rgba)).unwrap();
        }
    }
}
