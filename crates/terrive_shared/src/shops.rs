//! 가게: 걸어 들어가는 실내와 점원, 파는 물건.
//!
//! 가게와 고층 빌딩마다 실내 구역이 하나씩 있다 (SHOP_BASE부터). 같은 종류라도 건물마다 크기,
//! 배치, 색이 다르다 (`Plan`). 문에 닿으면 들어가고, 안쪽 계산대의
//! 점원에게 말을 걸어 사고판다. 바깥 가판대와 회사 카페에도 점원이 있다.

use std::f32::consts::PI;

use terrive_math::Vec3;

use crate::avatar::{Avatar, Field};
use crate::items::{self as it, ItemId};
use crate::map::{
    Building, BuildingKind, FISHING_STALL, Furniture, FurnitureKind, OFFICE, OUTDOOR, Rect,
    SEED_STALL, ZoneDef, ZoneId, ZoneKind,
};

/// 가게 실내 구역 번호의 시작 (가게 차례대로, 다음에 빌딩 차례대로)
pub const SHOP_BASE: ZoneId = 100;

pub fn is_shop(zone: ZoneId) -> bool {
    (SHOP_BASE..crate::map::HOME_BASE).contains(&zone)
}

/// 무엇을 파는 가게인지 (실내 꾸밈과 물건이 달라진다)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Living,
    Cafe,
    Bakery,
    Snack,
    Mart,
    Flower,
    Fruit,
    Clothes,
    Books,
    Stationery,
    Pharmacy,
    // 고층 빌딩 1층
    Lobby,
    Residence,
    Library,
    Gallery,
    FoodHall,
}

impl Theme {
    pub const ALL: [Theme; 16] = [
        Theme::Living,
        Theme::Cafe,
        Theme::Bakery,
        Theme::Snack,
        Theme::Mart,
        Theme::Flower,
        Theme::Fruit,
        Theme::Clothes,
        Theme::Books,
        Theme::Stationery,
        Theme::Pharmacy,
        Theme::Lobby,
        Theme::Residence,
        Theme::Library,
        Theme::Gallery,
        Theme::FoodHall,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Theme::Living => "생활용품점",
            Theme::Cafe => "카페",
            Theme::Bakery => "빵집",
            Theme::Snack => "분식집",
            Theme::Mart => "편의점",
            Theme::Flower => "꽃집",
            Theme::Fruit => "과일가게",
            Theme::Clothes => "옷가게",
            Theme::Books => "서점",
            Theme::Stationery => "문구점",
            Theme::Pharmacy => "약국",
            Theme::Lobby => "비즈니스 센터",
            Theme::Residence => "아파트",
            Theme::Library => "도서관",
            Theme::Gallery => "미술관",
            Theme::FoodHall => "푸드홀",
        }
    }

    /// 고층 빌딩의 넓은 1층
    pub fn hall(self) -> bool {
        self as u8 >= Theme::Lobby as u8
    }

    /// 앉아서 먹는 자리가 있는 작은 가게
    pub fn seated(self) -> bool {
        matches!(self, Theme::Cafe | Theme::Bakery | Theme::Snack)
    }

    fn stock(self) -> &'static [(ItemId, i64)] {
        match self {
            Theme::Living => &[
                (it::FLOWERS, 200),
                (it::POTTED_PLANT, 500),
                (it::CHAIR, 300),
                (it::TABLE, 600),
                (it::RUG, 400),
                (it::LAMP, 350),
                (it::BOOKSHELF, 800),
                (it::SOFA, 1200),
                (it::BED, 1500),
            ],
            Theme::Cafe => &[(it::COFFEE, 150), (it::COOKIE, 80), (it::SANDWICH, 300)],
            Theme::Bakery => &[(it::SANDWICH, 280), (it::COOKIE, 70)],
            Theme::Snack | Theme::Mart => {
                &[(it::SANDWICH, 300), (it::COFFEE, 160), (it::COOKIE, 90)]
            }
            Theme::Flower => &[
                (it::FLOWERS, 180),
                (it::POTTED_PLANT, 480),
                (it::SUNFLOWER_SEED, 150),
            ],
            Theme::Fruit => &[(it::STRAWBERRY_SEED, 100), (it::TOMATO_SEED, 60)],
            Theme::Clothes => &[
                (it::SWEATER, 900),
                (it::HOODIE, 900),
                (it::GLASSES, 350),
                (it::SCARF, 400),
                (it::BACKPACK, 600),
                (it::STRAW_HAT, 500),
                (it::FLOWER_PIN, 300),
                (it::BERET, 450),
            ],
            Theme::Books => &[(it::BOOKSHELF, 800), (it::LAMP, 350), (it::GLASSES, 350)],
            Theme::Stationery => &[
                (it::BACKPACK, 600),
                (it::GLASSES, 350),
                (it::FLOWER_PIN, 300),
            ],
            Theme::Pharmacy => &[(it::GLASSES, 330), (it::COOKIE, 90)],
            Theme::Lobby => &[(it::COFFEE, 160), (it::COOKIE, 90)],
            Theme::Residence => &[(it::FLOWERS, 220), (it::COOKIE, 100)],
            Theme::Library => &[(it::GLASSES, 340), (it::COFFEE, 150)],
            Theme::Gallery => &[
                (it::BERET, 430),
                (it::FLOWER_PIN, 290),
                (it::SCARF, 420),
                (it::FLOWERS, 210),
            ],
            Theme::FoodHall => &[(it::SANDWICH, 270), (it::COFFEE, 140), (it::COOKIE, 75)],
        }
    }

    /// 말을 걸면 하는 말
    fn hello(self) -> &'static str {
        match self {
            Theme::Living => "어서 오세요! 집에 놓을 가구를 찾으세요?",
            Theme::Cafe => "어서 오세요. 커피 향이 좋죠? 뭘 드릴까요?",
            Theme::Bakery => "방금 구운 게 있어요. 천천히 골라 보세요.",
            Theme::Snack => "어서 와요! 배고프죠? 얼른 해 줄게요.",
            Theme::Mart => "어서 오세요. 필요한 거 있으면 말씀하세요.",
            Theme::Flower => "안녕하세요. 오늘은 꽃이 특히 싱싱해요.",
            Theme::Fruit => "어서 와요! 직접 길러 먹을 씨앗도 있어요.",
            Theme::Clothes => "어서 오세요. 잘 어울리는 걸 찾아 드릴게요.",
            Theme::Books => "조용히 둘러보세요. 찾는 게 있으면 말씀하시고요.",
            Theme::Stationery => "어서 오세요. 새 가방이 들어왔어요.",
            Theme::Pharmacy => "어디 불편하세요? 눈이 침침하면 안경도 있어요.",
            Theme::Lobby => "안녕하세요. 약속 시간까지 커피 한 잔 어떠세요?",
            Theme::Residence => "안녕하세요, 관리실이에요. 소파에서 쉬다 가세요.",
            Theme::Library => "어서 오세요. 읽고 싶은 책은 자리에 앉아 보셔도 돼요.",
            Theme::Gallery => "천천히 감상하세요. 기념품도 구경해 보시고요.",
            Theme::FoodHall => "어서 오세요! 빈자리에 앉아 편하게 드세요.",
        }
    }
}

/// 이 가게 건물이 파는 것
pub fn theme_of(b: &Building) -> Theme {
    if b.kind == BuildingKind::Tower {
        // 겉모습에 어울리는 쓰임새
        let other = number(b, 3) % 2 == 1;
        return match (tower_style(b), other) {
            (0, false) => Theme::Library,
            (0, true) | (1, false) => Theme::Lobby,
            (1, true) | (2, false) => Theme::FoodHall,
            (2, true) => Theme::Gallery,
            _ => Theme::Residence,
        };
    }
    let sign = b.sign.unwrap_or("");
    Theme::ALL
        .into_iter()
        .find(|t| t.name() == sign)
        .unwrap_or(Theme::Living)
}

/// 건물 자리로 정해지는 수 (`salt`마다 다르다)
fn number(b: &Building, salt: u32) -> u32 {
    let c = b.footprint.center();
    let (x, z) = ((c.x * 4.0) as i32 as u32, (c.z * 4.0) as i32 as u32);
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ z.wrapping_mul(0x85EB_CA77) ^ salt;
    for _ in 0..2 {
        h = (h ^ (h >> 15)).wrapping_mul(0xC2B2_AE3D);
    }
    h ^ (h >> 16)
}

/// 빌딩 겉모습: 0 돌기둥, 1 가로 띠창, 2 유리 벽, 3 발코니 아파트
pub fn tower_style(b: &Building) -> usize {
    (number(b, 0) % 4) as usize
}

/// 이 구역 실내의 생김새 (가게나 빌딩이 아니면 None)
pub fn plan_in(buildings: &[Building], zone: ZoneId) -> Option<Plan> {
    buildings
        .iter()
        .find(|b| is_shop(zone) && b.interior == Some(zone))
        .map(Plan::of)
}

/// 점원: 자리를 지키고 서서 손님을 맞는다
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keeper {
    pub name: &'static str,
    pub avatar: Avatar,
    pub position: Vec3,
    pub yaw: f32,
    /// 말을 걸면 하는 말
    pub hello: &'static str,
}

/// 가게: 점원 앞에서 물건을 산다
#[derive(Debug, Clone, PartialEq)]
pub struct Shop {
    pub zone: ZoneId,
    pub name: &'static str,
    /// 손님이 서는 곳 (계산대 앞)
    pub position: Vec3,
    /// 건물 안 가게라면 바깥의 문 앞 (지도와 안내에 표시)
    pub outside: Option<Vec3>,
    pub keeper: Keeper,
    /// 파는 것: (물건, 값)
    pub stock: &'static [(ItemId, i64)],
    /// 사 주는 것: (물건, 쳐 주는 값). 창에서는 파는 것 다음 번호로 나온다.
    pub buys: &'static [(ItemId, i64)],
}

impl Shop {
    /// 창의 n번째 줄 (0부터): (물건, 값, 내가 사는지)
    pub fn row(&self, n: usize) -> Option<(ItemId, i64, bool)> {
        match self.stock.get(n) {
            Some(&(item, price)) => Some((item, price, true)),
            None => self
                .buys
                .get(n - self.stock.len())
                .map(|&(item, price)| (item, price, false)),
        }
    }

    pub fn rows(&self) -> usize {
        self.stock.len() + self.buys.len()
    }
}

/// 한 번에 살 수 있는 (또는 팔 수 있는) 가장 많은 개수. 돈·가방 자리·가진 개수로 정한다
pub fn most(
    coins: i64,
    items: &[(ItemId, u32)],
    (item, price, buying): (ItemId, i64, bool),
) -> u32 {
    let have = items.iter().find(|(i, _)| *i == item).map(|(_, n)| *n);
    if !buying {
        return have.unwrap_or(0);
    }
    let room = match have {
        Some(n) => it::MAX_STACK.saturating_sub(n),
        None if items.len() < it::MAX_SLOTS => it::MAX_STACK,
        None => 0,
    };
    let afford = coins.max(0) / price.max(1);
    room.min(afford.min(it::MAX_STACK as i64) as u32)
}

/// 방에 붙박인 것. 모양은 클라이언트가 가게마다 다르게 채운다
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fixture {
    /// 벽 선반: 등을 댄 벽 쪽에서 `yaw`를 본다
    Shelf {
        at: Vec3,
        yaw: f32,
        long: f32,
    },
    /// 가운데 놓인 낮은 진열대
    Stand {
        at: Vec3,
    },
    /// 앞뒤로 책이 꽂힌 책장 (동서로 길다)
    Stacks {
        at: Vec3,
        long: f32,
    },
    Pillar {
        at: Vec3,
    },
    /// 받침대 위의 조각 (`form`번째 모양)
    Statue {
        at: Vec3,
        form: u8,
    },
    /// 아파트 우편함
    Mailboxes {
        at: Vec3,
        yaw: f32,
        long: f32,
    },
    /// 북쪽 벽의 승강기 문 (꾸밈)
    Lift {
        x: f32,
    },
}

/// 벽 선반의 깊이, 낮은 진열대의 너비와 깊이
pub const SHELF_DEPTH: f32 = 0.45;
pub const STAND: (f32, f32) = (1.5, 0.8);
pub const STACKS_DEPTH: f32 = 0.8;
pub const PILLAR: f32 = 0.6;
pub const PEDESTAL: f32 = 0.9;
pub const MAILBOX_DEPTH: f32 = 0.35;

impl Fixture {
    fn rect(&self) -> Option<Rect> {
        let against = |at: Vec3, yaw: f32, long: f32, deep: f32| {
            if yaw.sin().abs() > 0.5 {
                Rect::centered(at.x, at.z, deep, long)
            } else {
                Rect::centered(at.x, at.z, long, deep)
            }
        };
        Some(match *self {
            Fixture::Shelf { at, yaw, long } => against(at, yaw, long, SHELF_DEPTH),
            Fixture::Mailboxes { at, yaw, long } => against(at, yaw, long, MAILBOX_DEPTH),
            Fixture::Stand { at } => Rect::centered(at.x, at.z, STAND.0, STAND.1),
            Fixture::Stacks { at, long } => Rect::centered(at.x, at.z, long, STACKS_DEPTH),
            Fixture::Pillar { at } => Rect::centered(at.x, at.z, PILLAR, PILLAR),
            Fixture::Statue { at, .. } => Rect::centered(at.x, at.z, PEDESTAL, PEDESTAL),
            Fixture::Lift { .. } => return None,
        })
    }
}

/// 실내 하나의 생김새: 무엇을 파는지와, 건물마다 다른 크기·배치·색
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub theme: Theme,
    seed: u32,
}

impl Plan {
    pub fn new(theme: Theme, seed: u32) -> Self {
        Self { theme, seed }
    }

    pub fn of(b: &Building) -> Self {
        Self::new(theme_of(b), number(b, 1))
    }

    /// 색 조합 (0~2)
    pub fn tint(self) -> usize {
        (self.seed / 24 % 3) as usize
    }

    pub fn seed(self) -> u32 {
        self.seed
    }

    /// 앉는 자리나 트인 곳이 있는 쪽: +1 동쪽, -1 서쪽
    fn open_side(self) -> f32 {
        if self.seed.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        }
    }

    /// 가운데 물건을 놓는 방식 (0~2)
    fn arrangement(self) -> u32 {
        self.seed / 2 % 3
    }

    fn roomy(self) -> bool {
        self.seed / 12 % 2 == 1
    }

    /// 실내 크기 (원점 기준 ±x, ±z)
    pub fn half(self) -> (f32, f32) {
        match (self.theme, self.roomy()) {
            (Theme::Lobby | Theme::Residence, false) => (8.0, 6.0),
            (t, false) if t.hall() => (9.0, 7.0),
            (t, true) if t.hall() => (10.0, 7.0),
            (_, false) => (5.0, 4.0),
            (_, true) => (5.7, 4.5),
        }
    }

    /// 계산대 가운데, 너비, 깊이. 작은 가게는 계산대가 한쪽으로 치우치기도 한다
    pub fn counter(self) -> (Vec3, f32, f32) {
        let (_, hz) = self.half();
        let aside = !self.theme.hall() && self.seed / 6 % 2 == 1;
        let x = if aside { -1.4 * self.open_side() } else { 0.0 };
        let wide = if self.theme.hall() { 4.0 } else { 3.2 };
        (Vec3::new(x, 0.0, 2.0 - hz), wide, 0.8)
    }

    fn keeper_spot(self) -> Vec3 {
        self.counter().0 - Vec3::Z * 0.85
    }

    fn customer_spot(self) -> Vec3 {
        self.counter().0 + Vec3::Z
    }

    pub fn fixtures(self) -> Vec<Fixture> {
        let (hx, hz) = self.half();
        let m = self.open_side();
        let v = |x: f32, z: f32| Vec3::new(x, 0.0, z);
        // 옆벽 선반: 계산대 옆부터 화분 앞까지
        let side = |sign: f32| {
            let (from, to) = (1.5 - hz, hz - 2.1);
            Fixture::Shelf {
                at: v(sign * (hx - SHELF_DEPTH / 2.0), (from + to) / 2.0),
                yaw: -sign * PI / 2.0,
                long: to - from,
            }
        };
        let stand = |x: f32, z: f32| Fixture::Stand { at: v(x, z) };
        let (counter, wide, _) = self.counter();
        // 점원 뒤
        let mut out = vec![Fixture::Shelf {
            at: v(counter.x, -hz + SHELF_DEPTH / 2.0),
            yaw: 0.0,
            long: wide + 0.8,
        }];
        match self.theme {
            Theme::Lobby | Theme::Residence => {
                let far = hx - 1.7;
                out.extend([-far, far].map(|x| Fixture::Lift { x }));
                if self.theme == Theme::Residence {
                    out.push(Fixture::Mailboxes {
                        at: v(-m * (hx - MAILBOX_DEPTH / 2.0), 0.4),
                        yaw: m * PI / 2.0,
                        long: 5.0,
                    });
                }
                let rows: &[f32] = match self.arrangement() {
                    0 => &[-1.4, 2.2],
                    1 => &[0.4],
                    _ => &[],
                };
                for z in rows {
                    out.extend([-3.3, 3.3].map(|x| Fixture::Pillar { at: v(x, *z) }));
                }
            }
            Theme::Library => {
                out.extend([side(-1.0), side(1.0)]);
                let rows: &[f32] = if self.arrangement() == 0 {
                    &[-1.8, 2.2]
                } else {
                    &[-2.4, 0.0, 2.4]
                };
                out.extend(rows.iter().map(|z| Fixture::Stacks {
                    at: v(-m * (hx - 4.5), *z),
                    long: 4.0,
                }));
            }
            Theme::Gallery => {
                let spots: &[(f32, f32)] = match self.arrangement() {
                    0 => &[(-4.2, -2.0), (4.2, -2.0), (-4.2, 2.6), (4.2, 2.6)],
                    1 => &[(-5.0, 0.4), (-2.6, -1.0), (2.6, -1.0), (5.0, 0.4)],
                    _ => &[(-3.0, 0.2), (3.0, 0.2)],
                };
                for (i, &(x, z)) in spots.iter().enumerate() {
                    out.push(Fixture::Statue {
                        at: v(x, z),
                        form: ((i as u32 + self.seed / 5) % 5) as u8,
                    });
                }
            }
            Theme::FoodHall => {
                out.push(side(-m));
            }
            t => {
                out.push(side(-m));
                // 한쪽은 앉는 자리나 가구를 놓아 보이는 자리로 쓰기도 한다
                let both = !t.seated() && t != Theme::Living;
                if both {
                    out.push(side(m));
                }
                match self.arrangement() {
                    0 => out.push(stand(-m * 2.5, 0.9)),
                    1 => out.extend([stand(-m * 2.7, 0.0), stand(-m * 2.7, 1.8)]),
                    _ => out.push(stand(-m * 2.9, 1.5)),
                }
                if both {
                    match self.arrangement() {
                        0 => out.push(stand(m * 2.5, 0.9)),
                        1 => out.push(stand(m * 2.7, 0.9)),
                        _ => out.extend([stand(m * 2.9, 1.5), stand(m * 2.9, -0.2)]),
                    }
                }
            }
        }
        out
    }

    /// 놓인 가구들 (종류, x, z, 방향, 너비, 깊이)
    fn pieces(self) -> Vec<(FurnitureKind, f32, f32, f32, f32, f32)> {
        use FurnitureKind as F;
        let (hx, hz) = self.half();
        let m = self.open_side();
        let quarter = PI / 2.0;
        let (c, w, d) = self.counter();
        let mut out = vec![(F::Counter, c.x, c.z, 0.0, w, d)];
        let table = |out: &mut Vec<_>, x: f32, z: f32| {
            out.push((F::Table, x, z, 0.0, 1.0, 0.8));
            out.push((F::Chair, x - 0.85, z, quarter, 0.6, 0.6));
            out.push((F::Chair, x + 0.85, z, -quarter, 0.6, 0.6));
        };
        match self.theme {
            Theme::Lobby | Theme::Residence => {
                let x = m * (hx - 2.7);
                out.push((F::Rug, x, 0.4, 0.0, 3.4, 3.0));
                out.push((F::Table, x, 0.4, 0.0, 1.2, 0.7));
                out.push((F::Sofa, x, -1.2, 0.0, 2.6, 0.9));
                out.push((F::Sofa, x, 2.0, PI, 2.6, 0.9));
                out.push((F::Lamp, m * (hx - 0.7), -1.2, 0.0, 0.4, 0.4));
                if self.theme == Theme::Lobby {
                    out.push((F::Sofa, -m * (hx - 0.6), 0.4, m * quarter, 2.6, 0.9));
                }
            }
            Theme::Library => {
                let rows: &[f32] = if self.arrangement() == 1 {
                    &[-2.2, 0.2, 2.6]
                } else {
                    &[-1.6, 1.6]
                };
                for z in rows {
                    table(&mut out, m * 3.4, *z);
                    table(&mut out, m * (hx - 2.6), *z);
                }
            }
            Theme::Gallery => {
                let z = if self.arrangement() == 0 { 0.3 } else { 3.0 };
                out.extend([-1.0, 1.0].map(|s| (F::Sofa, s * 4.6, z, PI, 2.6, 0.9)));
            }
            Theme::FoodHall => {
                let rows: &[f32] = if self.arrangement() == 2 {
                    &[-2.4, 0.0, 2.4]
                } else {
                    &[-1.8, 1.6]
                };
                for z in rows {
                    for x in [-m * 4.3, m * 4.0, m * (hx - 1.6)] {
                        table(&mut out, x, *z);
                    }
                }
            }
            t if t.seated() => {
                let rows: &[f32] = if self.arrangement() == 1 {
                    &[0.4]
                } else {
                    &[-0.9, 1.3]
                };
                for z in rows {
                    table(&mut out, m * (hx - 1.6), *z);
                }
            }
            Theme::Living => {
                // 놓아 보이는 가구
                let x = m * (hx - 1.8);
                out.push((F::Rug, x, 0.7, 0.0, 2.6, 1.8));
                if self.arrangement() == 1 {
                    out.push((F::Sofa, x, 0.5, 0.0, 2.4, 0.9));
                } else {
                    out.push((F::Table, x, 0.7, 0.0, 1.2, 0.8));
                    out.push((F::Chair, x - m, 0.7, m * quarter, 0.6, 0.6));
                }
                out.push((F::Lamp, m * (hx - 0.5), -0.9, 0.0, 0.4, 0.4));
                out.push((F::Bookshelf, m * (hx - 1.3), 0.3 - hz, 0.0, 1.2, 0.4));
            }
            _ => {}
        }
        for s in [-1.0, 1.0] {
            out.push((F::Plant, s * (hx - 0.6), hz - 0.6, 0.0, 0.7, 0.7));
        }
        out
    }
}

/// 가게 실내: 계산대, 진열대, 앉는 자리
pub(crate) fn interior(zone: ZoneId, plan: Plan) -> (ZoneDef, Vec<Furniture>) {
    let (hx, hz) = plan.half();
    let mut room = ZoneDef::empty(zone, ZoneKind::Indoor, hx, hz);
    room.name = plan.theme.name();
    let furniture: Vec<_> = plan
        .pieces()
        .into_iter()
        .map(|(kind, x, z, yaw, width, depth)| Furniture {
            zone,
            kind,
            position: Vec3::new(x, 0.0, z),
            yaw,
            width,
            depth,
        })
        .collect();
    room.boxes = furniture
        .iter()
        .filter(|f| f.blocks())
        .map(|f| {
            let turned = f.yaw.sin().abs() > 0.5;
            let (w, d) = if turned {
                (f.depth, f.width)
            } else {
                (f.width, f.depth)
            };
            Rect::centered(f.position.x, f.position.z, w, d)
        })
        .chain(plan.fixtures().iter().filter_map(Fixture::rect))
        .collect();
    room.circles.push((plan.keeper_spot(), 0.35));
    (room, furniture)
}

const NAMES: [&str; 16] = [
    "나루", "다온", "라온", "마루", "바다", "새봄", "아라", "이든", "초아", "한별", "가온", "슬아",
    "유하", "은솔", "지음", "해담",
];

/// 점원의 모습: 단정한 차림에 머리와 옷 색만 저마다 다르다
fn staff(n: usize) -> Avatar {
    let pick = |salt: usize, of: usize| ((n * 7 + salt * 5 + n / 3) % of) as u8;
    Avatar::DEFAULT
        .with(Field::Body, (n % 2) as u8)
        .with(Field::Hair, pick(1, [3, 2][n % 2]))
        .with(Field::HairColor, pick(2, 5))
        .with(Field::Eyes, pick(3, 5))
        .with(Field::Outfit, [1, 5, 1, 0][n % 4])
        .with(Field::OutfitColor, pick(4, 8))
}

/// 지도의 모든 가게. 회사 카페가 맨 앞, 다음은 건물 차례대로, 끝에 가판대 둘
pub(crate) fn all(buildings: &[Building], furniture: &[Furniture]) -> Vec<Shop> {
    let mut shops = Vec::new();
    for f in furniture
        .iter()
        .filter(|f| f.kind == FurnitureKind::Counter && f.zone == OFFICE)
    {
        shops.push(Shop {
            zone: f.zone,
            name: "사무실 카페",
            position: Vec3::new(f.position.x, 0.0, f.position.z - f.depth / 2.0 - 0.6),
            outside: None,
            keeper: Keeper {
                name: "바리",
                avatar: staff(5),
                position: Vec3::new(f.position.x, 0.0, f.position.z + 0.85),
                yaw: PI,
                hello: "일하느라 고생 많아요. 커피 한 잔 어때요?",
            },
            stock: &[(it::COFFEE, 150), (it::SANDWICH, 300), (it::COOKIE, 80)],
            buys: &[],
        });
    }
    let shop_first = |b: &&Building| b.kind != BuildingKind::Shop;
    let mut inside: Vec<&Building> = buildings
        .iter()
        .filter(|b| b.interior.is_some_and(is_shop))
        .collect();
    inside.sort_by_key(shop_first);
    for (n, b) in inside.into_iter().enumerate() {
        let plan = Plan::of(b);
        shops.push(Shop {
            zone: b.interior.unwrap_or(SHOP_BASE),
            name: plan.theme.name(),
            position: plan.customer_spot(),
            outside: Some(Vec3::new(b.door_x, 0.0, b.door_z() + b.door_side * 1.2)),
            keeper: Keeper {
                name: NAMES[n % NAMES.len()],
                avatar: staff(n),
                position: plan.keeper_spot(),
                yaw: 0.0,
                hello: plan.theme.hello(),
            },
            stock: plan.theme.stock(),
            buys: &[],
        });
    }
    let stall = |at: Vec3, name, avatar, hello| Keeper {
        name,
        avatar,
        position: at + Vec3::Z * 0.95,
        yaw: PI,
        hello,
    };
    // 씨앗 가게: 씨앗을 팔고 텃밭에서 거둔 것을 사 준다
    shops.push(Shop {
        zone: OUTDOOR,
        name: "씨앗 가게",
        position: SEED_STALL + Vec3::new(0.0, 0.0, -1.3),
        outside: None,
        keeper: stall(
            SEED_STALL,
            "새싹",
            staff(8).with(Field::Head, 1),
            "씨앗 있어요! 잘 기른 채소는 제가 살게요.",
        ),
        stock: &[
            (it::LETTUCE_SEED, 30),
            (it::TOMATO_SEED, 60),
            (it::STRAWBERRY_SEED, 100),
            (it::SUNFLOWER_SEED, 150),
        ],
        buys: &[
            (it::LETTUCE, 25),
            (it::TOMATO, 40),
            (it::STRAWBERRY, 50),
            (it::SUNFLOWER, 600),
        ],
    });
    // 연못가 낚시터 매점: 낚싯대를 팔고 물고기를 사 준다
    shops.push(Shop {
        zone: OUTDOOR,
        name: "낚시터 매점",
        position: FISHING_STALL + Vec3::new(0.0, 0.0, -1.3),
        outside: None,
        keeper: stall(
            FISHING_STALL,
            "여울",
            staff(11).with(Field::Head, 1),
            "오늘 입질이 좋아요. 잡은 물고기는 제가 사 드려요!",
        ),
        stock: &[(it::FISHING_ROD, 300)],
        buys: &[
            (it::MINNOW, 20),
            (it::CRUCIAN, 60),
            (it::CARP, 150),
            (it::TROUT, 200),
            (it::GOLDEN_CARP, 1000),
            (it::BLOSSOM_FISH, 120),
            (it::SWEETFISH, 130),
            (it::SALMON, 260),
            (it::SMELT, 90),
        ],
    });
    shops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_is_bounded_by_money_room_and_stock() {
        let coffee = |coins, items: &[_], buying| most(coins, items, (it::COFFEE, 150, buying));
        assert_eq!(coffee(1000, &[], true), 6);
        assert_eq!(coffee(149, &[], true), 0);
        assert_eq!(coffee(i64::MAX, &[], true), it::MAX_STACK);
        // 가진 만큼은 자리가 준다
        assert_eq!(
            coffee(i64::MAX, &[(it::COFFEE, it::MAX_STACK - 2)], true),
            2
        );
        // 다른 물건으로 가득 찬 가방에는 새 물건이 안 들어간다
        let full: Vec<(ItemId, u32)> = (0..it::MAX_SLOTS)
            .map(|i| (50_000 + i as ItemId, 1))
            .collect();
        assert_eq!(coffee(i64::MAX, &full, true), 0);
        // 팔 때는 가진 개수까지
        assert_eq!(coffee(0, &[(it::COFFEE, 4)], false), 4);
        assert_eq!(coffee(0, &[], false), 0);
    }
}
