//! 마을 주민: 사람이 조종하지 않아도 하루를 사는 여섯 명.
//!
//! 시각마다 있을 곳이 정해져 있고 (일터, 쉬는 곳, 밤에는 집), 서버가 길을 따라 걷게 한다.
//! 말을 걸면 이야기하고 부탁을 한다: 물건 가져다주기, 꾸러미 전하기.

use terrive_math::Vec3;

use crate::avatar::{Avatar, Field};
use crate::components::Action;
use crate::items::{self, ItemId};
use crate::map::{OFFICE, OUTDOOR, SeatKind, WorldMap, ZoneId};

pub const RESIDENTS: usize = 6;
/// 이 거리(m) 안에서 말을 건다
pub const TALK_REACH: f32 = 3.0;
/// 안내원이 낮에 서 있는 곳
pub const GREETER_SPOT: Vec3 = Vec3::new(4.5, 0.0, 4.5);
pub const GREETER: u8 = 0;

/// 있을 곳
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    /// 바깥의 한 자리와 바라보는 방향, 거기서 하는 동작
    At {
        x: f32,
        z: f32,
        yaw: f32,
        action: Action,
    },
    /// 회사 책상 (뒤에서 몇 번째 자리)
    Desk(usize),
    /// 몇 번째 집 안 (보이지 않는다)
    Home(usize),
}

pub struct Resident {
    pub name: &'static str,
    pub job: &'static str,
    pub avatar: Avatar,
    /// (이 시각부터, 있을 곳, 하는 일). 시각 순서
    pub day: &'static [(f64, Spot, &'static str)],
    /// 평소에 하는 말
    pub talk: [&'static str; 4],
    /// 가져다 달라고 하는 물건들
    pub wants: &'static [(ItemId, u32)],
    /// 꾸러미를 전해 달라고 할 상대
    pub parcel_to: u8,
}

const fn at(x: f32, z: f32, yaw: f32) -> Spot {
    Spot::At {
        x,
        z,
        yaw,
        action: Action::None,
    }
}

const fn doing(x: f32, z: f32, yaw: f32, action: Action) -> Spot {
    Spot::At { x, z, yaw, action }
}

/// 주민의 모습: 몸, 머리 모양과 색, 옷과 색
const fn avatar(body: u8, hair: u8, hair_color: u8, outfit: u8, outfit_color: u8) -> Avatar {
    Avatar::DEFAULT
        .with(Field::Body, body)
        .with(Field::Hair, hair)
        .with(Field::HairColor, hair_color)
        .with(Field::Outfit, outfit)
        .with(Field::OutfitColor, outfit_color)
}

pub const ALL: [Resident; RESIDENTS] = [
    Resident {
        name: "하루",
        job: "마을 안내원",
        avatar: avatar(0, 2, 2, 5, 4)
            .with(Field::Head, 4)
            .with(Field::Eyes, 3),
        day: &[(
            0.0,
            Spot::At {
                x: 4.5,
                z: 4.5,
                yaw: -2.4,
                action: Action::None,
            },
            "광장에서 안내",
        )],
        talk: [
            "어서 와요! 여기는 일도 하고 놀기도 하는 마을이에요.",
            "길을 잃으면 큰 지도를 펼쳐 보세요.",
            "저녁 7시에는 광장에서 축제가 열려요.",
            "오늘도 좋은 하루 보내요!",
        ],
        wants: &[(items::COFFEE, 1), (items::FLOWERS, 1)],
        parcel_to: 3,
    },
    Resident {
        name: "보리",
        job: "회사원",
        avatar: avatar(1, 0, 1, 0, 2).with(Field::Glasses, 1),
        day: &[
            (0.0, Spot::Home(0), "집에서 쉬는 중"),
            (7.5, at(-2.0, -8.0, 0.4), "출근길 산책"),
            (8.7, Spot::Desk(0), "회사에서 일하는 중"),
            (18.2, at(-5.0, 5.0, 2.2), "광장에서 바람 쐬는 중"),
            (19.0, doing(-3.0, 3.5, 2.4, Action::Dance), "축제 구경"),
            (21.0, Spot::Home(0), "집에서 쉬는 중"),
        ],
        talk: [
            "회의가 많은 날은 커피가 두 잔은 있어야 해요.",
            "책상에 앉아 있으면 10분마다 월급이 들어와요.",
            "일 끝나고 광장에 가는 게 낙이에요.",
            "늦잠 자면 지각으로 적혀요. 조심하세요!",
        ],
        wants: &[(items::COFFEE, 2), (items::SANDWICH, 1), (items::COOKIE, 3)],
        parcel_to: 5,
    },
    Resident {
        name: "솔",
        job: "낚시꾼",
        avatar: avatar(1, 1, 4, 1, 7).with(Field::Head, 1),
        day: &[
            (0.0, Spot::Home(1), "집에서 자는 중"),
            (
                5.5,
                doing(36.0, 29.0, std::f32::consts::PI, Action::Fish),
                "연못에서 낚시",
            ),
            (12.0, at(20.0, 1.5, 0.0), "점심 산책"),
            (
                13.0,
                doing(36.0, 29.0, std::f32::consts::PI, Action::Fish),
                "연못에서 낚시",
            ),
            (18.5, at(6.0, -5.0, -0.8), "광장 구경"),
            (21.5, Spot::Home(1), "집에서 자는 중"),
        ],
        talk: [
            "찌가 쏙 들어갈 때 바로 당겨야 해요.",
            "계절마다 잡히는 물고기가 달라요.",
            "황금 잉어를 본 사람은 많지 않아요.",
            "비 오는 날 연못가도 운치 있죠.",
        ],
        wants: &[(items::MINNOW, 2), (items::CRUCIAN, 1), (items::CARP, 1)],
        parcel_to: 0,
    },
    Resident {
        name: "모카",
        job: "생활용품점 주인",
        avatar: avatar(0, 3, 3, 4, 6)
            .with(Field::Head, 3)
            .with(Field::BottomLength, 1),
        day: &[
            (0.0, Spot::Home(2), "집에서 자는 중"),
            (7.0, at(-15.5, 2.8, 2.6), "가게 앞에서 손님 맞이"),
            (19.0, doing(2.5, -5.0, -0.4, Action::Clap), "축제 구경"),
            (21.0, Spot::Home(2), "집에서 자는 중"),
        ],
        talk: [
            "집이 허전하면 러그부터 깔아 보세요.",
            "가구를 여러 종류 놓으면 집 점수가 올라요.",
            "상가 거리에 옷가게가 새로 열었대요.",
            "꽃은 언제나 좋은 선물이죠.",
        ],
        wants: &[
            (items::FLOWERS, 1),
            (items::STRAWBERRY, 2),
            (items::COOKIE, 2),
        ],
        parcel_to: 4,
    },
    Resident {
        name: "도담",
        job: "정원사",
        avatar: avatar(0, 5, 0, 3, 4)
            .with(Field::Head, 2)
            .with(Field::Mark, 1),
        day: &[
            (0.0, Spot::Home(0), "집에서 자는 중"),
            (6.0, at(-11.5, 3.6, 1.2), "씨앗 가게 곁에서 꽃 돌보기"),
            (12.5, at(-20.0, -1.4, 0.0), "점심 산책"),
            (13.5, at(-11.5, 3.6, 1.2), "씨앗 가게 곁에서 꽃 돌보기"),
            (20.0, Spot::Home(0), "집에서 자는 중"),
        ],
        talk: [
            "물은 겉흙이 말랐을 때 주면 돼요.",
            "해바라기는 오래 걸리지만 비싸게 팔려요.",
            "이웃집 화분에 물을 주면 다들 좋아해요.",
            "흙을 만지면 마음이 편해져요.",
        ],
        wants: &[
            (items::LETTUCE, 2),
            (items::TOMATO, 2),
            (items::SUNFLOWER, 1),
        ],
        parcel_to: 2,
    },
    Resident {
        name: "윤슬",
        job: "디자이너",
        avatar: avatar(0, 0, 8, 1, 10)
            .with(Field::Streak, 7)
            .with(Field::Head, 10)
            .with(Field::Eyes, 7),
        day: &[
            (0.0, Spot::Home(1), "집에서 쉬는 중"),
            (8.0, at(3.6, 14.0, 3.0), "광장 가는 길"),
            (9.2, Spot::Desk(1), "회사에서 일하는 중"),
            (17.0, at(30.0, 1.8, 2.0), "연못 가는 길에서 그림 구상"),
            (
                19.0,
                doing(-4.0, -3.0, 0.9, Action::Dance),
                "축제에서 춤추는 중",
            ),
            (21.2, Spot::Home(1), "집에서 쉬는 중"),
        ],
        talk: [
            "노을 질 때 연못 색이 정말 예뻐요.",
            "옷 색은 꾸미기 창에서 언제든 바꿀 수 있어요.",
            "해변까지 걸어 보셨어요? 꼭 가 보세요.",
            "좋은 생각은 산책할 때 떠올라요.",
        ],
        wants: &[
            (items::COFFEE, 1),
            (items::TROUT, 1),
            (items::STRAWBERRY, 1),
        ],
        parcel_to: 1,
    },
];

/// 이 시각의 일과: (있을 곳, 하는 일)
pub fn plan(index: usize, hour: f64) -> (Spot, &'static str) {
    let day = ALL[index % RESIDENTS].day;
    let now = day
        .iter()
        .rev()
        .find(|(from, _, _)| hour >= *from)
        .unwrap_or(&day[0]);
    (now.1, now.2)
}

/// 회사 책상 자리 번호 (사람들이 앞자리를 쓰게 뒤에서부터)
pub fn desk_seat(map: &WorldMap, n: usize) -> Option<u16> {
    map.seats
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, s)| s.kind == SeatKind::Desk)
        .nth(n)
        .map(|(i, _)| i as u16)
}

/// 이 곳의 구역과 자리 (집 안이면 그 집 문 앞)
pub fn spot_position(spot: Spot, map: &WorldMap) -> Option<(ZoneId, Vec3)> {
    match spot {
        Spot::At { x, z, .. } => Some((OUTDOOR, Vec3::new(x, 0.0, z))),
        Spot::Desk(n) => {
            let seat = map.seats.get(desk_seat(map, n)? as usize)?;
            Some((OFFICE, seat.position))
        }
        Spot::Home(n) => {
            let n = n % map.house_entrances.len().max(1);
            map.house_entrances.get(n).map(|p| (OUTDOOR, *p))
        }
    }
}

/// 마을 길을 따라가는 길목들: 가까운 길로 나가 → 광장에서 꺾어 → 목적지 옆에서 길을 벗어난다
pub fn route(from: Vec3, to: Vec3) -> Vec<Vec3> {
    // 남북 길(x≈0)과 동서 길(z≈0) 가운데 가까운 쪽
    let on_road = |p: Vec3| {
        if p.x.abs() <= p.z.abs() {
            (true, Vec3::new(p.x.clamp(-1.5, 1.5), 0.0, p.z))
        } else {
            (false, Vec3::new(p.x, 0.0, p.z.clamp(-1.2, 1.2)))
        }
    };
    if (from - to).length() < 9.0 {
        return vec![to];
    }
    let (a_ns, a) = on_road(from);
    let (b_ns, b) = on_road(to);
    let mut out = vec![a];
    if a_ns != b_ns {
        let corner = if a_ns {
            Vec3::new(a.x, 0.0, b.z)
        } else {
            Vec3::new(b.x, 0.0, a.z)
        };
        out.push(corner);
    }
    out.push(b);
    out.dedup_by(|a, b| (*a - *b).length() < 0.6);
    // 목적지는 바꾸지 않는다: 마지막 길목이 바로 곁이면 길목을 뺀다
    if out.last().is_some_and(|l| (*l - to).length() < 0.6) {
        out.pop();
    }
    out.push(to);
    out
}

// ───────── 부탁과 친해지기 ─────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Favour {
    /// 부탁한 주민
    pub from: u8,
    /// 가져갈 물건과 개수 (꾸러미면 이미 받아 들고 있다)
    pub item: ItemId,
    pub count: u32,
    /// 받을 주민
    pub to: u8,
    pub reward: i64,
}

/// 친한 정도가 이만큼 오를 때마다 하트 하나
pub const HEART: u8 = 10;
pub const MAX_HEARTS: u8 = 5;

pub fn hearts(affinity: u8) -> u8 {
    (affinity / HEART).min(MAX_HEARTS)
}

impl Favour {
    /// `roll`: 아무 수. 친할수록 사례가 후하다
    pub fn offer(from: u8, roll: u64, affinity: u8) -> Self {
        let r = &ALL[from as usize % RESIDENTS];
        let bonus = 10 * hearts(affinity) as i64;
        if roll.is_multiple_of(3) {
            return Self {
                from,
                item: items::PARCEL,
                count: 1,
                to: r.parcel_to,
                reward: 90 + bonus,
            };
        }
        let (item, count) = r.wants[(roll / 3) as usize % r.wants.len()];
        Self {
            from,
            item,
            count,
            to: from,
            reward: worth(item) * count as i64 + 70 + bonus,
        }
    }

    /// 할 일 한 줄
    pub fn text(&self) -> String {
        let name = |i: u8| ALL[i as usize % RESIDENTS].name;
        let item = items::item(self.item).map_or("물건", |d| d.name);
        if self.to == self.from {
            format!("{}에게 {item} {}개 가져다주기", name(self.to), self.count)
        } else {
            format!(
                "{}의 꾸러미를 {}에게 전하기",
                name(self.from),
                name(self.to)
            )
        }
    }
}

/// 부탁받은 물건을 구하는 데 드는 값 (사례가 늘 이보다 많다)
fn worth(item: ItemId) -> i64 {
    match item {
        items::COFFEE => 150,
        items::SANDWICH => 300,
        items::COOKIE => 90,
        items::FLOWERS => 200,
        items::SUNFLOWER => 620,
        items::TROUT => 230,
        items::CARP => 170,
        items::CRUCIAN => 70,
        items::STRAWBERRY => 60,
        items::TOMATO => 45,
        _ => 35,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::horizontal_distance;

    #[test]
    fn days_are_in_order_and_places_exist() {
        let map = WorldMap::build();
        let outdoor = map.zone(OUTDOOR).unwrap();
        for (i, r) in ALL.iter().enumerate() {
            assert_eq!(r.day[0].0, 0.0);
            assert!(r.day.windows(2).all(|w| w[0].0 < w[1].0), "{}", r.name);
            assert!((r.parcel_to as usize) < RESIDENTS && r.parcel_to as usize != i);
            assert_eq!(r.avatar, r.avatar.sanitized());
            for h in 0..48 {
                let (spot, _) = plan(i, h as f64 / 2.0);
                let (zone, p) = spot_position(spot, &map).expect("갈 곳");
                if zone == OUTDOOR {
                    // 걸어서 제때 갈 수 있는 마을 안
                    assert!(p.length() < 60.0, "{} {h}: {p:?}", r.name);
                    let blocked = outdoor.blockers().any(|b| b.grow(0.3).contains(p.x, p.z));
                    assert!(!blocked, "{} {h}: {p:?}", r.name);
                }
            }
        }
        assert_ne!(desk_seat(&map, 0), desk_seat(&map, 1));
    }

    #[test]
    fn routes_end_at_the_goal() {
        let (a, b) = (Vec3::new(-19.0, 0.0, -4.0), Vec3::new(2.0, 0.0, 30.0));
        let r = route(a, b);
        assert_eq!(r.last(), Some(&b));
        assert!(r.len() >= 3);
        assert!(horizontal_distance(route(b, a)[0], b) < 3.0);
    }

    #[test]
    fn favours_pay_more_than_they_cost() {
        let map = WorldMap::build();
        let cheapest = |item: ItemId| {
            map.shops
                .iter()
                .flat_map(|s| s.stock)
                .filter(|(i, _)| *i == item)
                .map(|(_, p)| *p)
                .min()
        };
        let sells = |item: ItemId| {
            map.shops
                .iter()
                .flat_map(|s| s.buys)
                .filter(|(i, _)| *i == item)
                .map(|(_, p)| *p)
                .max()
        };
        for from in 0..RESIDENTS as u8 {
            for roll in 0..30 {
                let f = Favour::offer(from, roll, 0);
                assert!(items::item(f.item).is_some());
                assert!(!f.text().is_empty());
                if let Some(price) = cheapest(f.item).max(sells(f.item)) {
                    assert!(f.reward > price * f.count as i64, "{}", f.text());
                }
            }
        }
    }
}
