//! 물건과 돈. 서버가 판정하고 저장하며, 클라이언트는 이름·설명을 보여줄 때 같은 목록을 쓴다.

use crate::map::FurnitureKind;

/// 물건 종류 번호 (저장소·네트워크에 이 번호로 오간다. 한 번 정한 번호는 바꾸지 않는다)
pub type ItemId = u16;

pub struct ItemDef {
    pub id: ItemId,
    pub name: &'static str,
    /// 썼을 때 보여 줄 말
    pub use_text: &'static str,
    /// 집에 놓을 수 있는 가구라면 그 모양
    pub furniture: Option<Placeable>,
}

/// 집에 놓는 가구의 모양과 바닥 크기
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placeable {
    pub kind: FurnitureKind,
    pub width: f32,
    pub depth: f32,
}

const fn place(kind: FurnitureKind, width: f32, depth: f32) -> Option<Placeable> {
    Some(Placeable { kind, width, depth })
}

pub const COFFEE: ItemId = 1;
pub const SANDWICH: ItemId = 2;
pub const COOKIE: ItemId = 3;
pub const FLOWERS: ItemId = 4;
pub const POTTED_PLANT: ItemId = 5;
pub const CHAIR: ItemId = 6;
pub const TABLE: ItemId = 7;
pub const RUG: ItemId = 8;
pub const LAMP: ItemId = 9;
pub const BOOKSHELF: ItemId = 10;
pub const SOFA: ItemId = 11;
pub const BED: ItemId = 12;
pub const FISHING_ROD: ItemId = 13;
pub const MINNOW: ItemId = 20;
pub const CRUCIAN: ItemId = 21;
pub const CARP: ItemId = 22;
pub const TROUT: ItemId = 23;
pub const GOLDEN_CARP: ItemId = 24;
pub const LETTUCE_SEED: ItemId = 30;
pub const TOMATO_SEED: ItemId = 31;
pub const STRAWBERRY_SEED: ItemId = 32;
pub const SUNFLOWER_SEED: ItemId = 33;
pub const LETTUCE: ItemId = 34;
pub const TOMATO: ItemId = 35;
pub const STRAWBERRY: ItemId = 36;
pub const SUNFLOWER: ItemId = 37;
pub const BLOSSOM_FISH: ItemId = 25;
pub const SWEETFISH: ItemId = 26;
pub const SALMON: ItemId = 27;
pub const SMELT: ItemId = 28;
pub const GLASSES: ItemId = 40;
pub const SCARF: ItemId = 41;
pub const BACKPACK: ItemId = 42;
pub const STRAW_HAT: ItemId = 43;
pub const FLOWER_PIN: ItemId = 44;
pub const BERET: ItemId = 45;
pub const SWEATER: ItemId = 46;
pub const HOODIE: ItemId = 47;
pub const PARCEL: ItemId = 50;

/// 옷·장신구를 쓰면 보여 줄 말 (입지 못했을 때)
const WEAR: &str = "지금 캐릭터에는 맞지 않는 옷이에요";

/// 씨앗을 쓰면 보여 줄 말 (화분 앞이 아닐 때)
const PLANT_AT_HOME: &str = "씨앗은 내 집 화분 앞에서 쓰면 심어요";

/// 물고기를 쓰면 보여 줄 말
const RELEASE: &str = "물고기를 연못에 놓아 줬어요. 잘 가!";

/// 가구를 쓰면 보여 줄 말 (집 밖에서)
const PLACE_AT_HOME: &str = "가구는 내 집에서 쓰면 놓을 수 있어요";

pub const ITEMS: &[ItemDef] = &[
    ItemDef {
        id: COFFEE,
        name: "커피",
        use_text: "따뜻한 커피를 마셨어요. 정신이 번쩍!",
        furniture: None,
    },
    ItemDef {
        id: SANDWICH,
        name: "샌드위치",
        use_text: "샌드위치를 먹었어요. 든든해요!",
        furniture: None,
    },
    ItemDef {
        id: COOKIE,
        name: "쿠키",
        use_text: "바삭한 쿠키를 먹었어요.",
        furniture: None,
    },
    ItemDef {
        id: FLOWERS,
        name: "꽃다발",
        use_text: "꽃향기를 맡았어요. 기분이 좋아져요.",
        furniture: None,
    },
    ItemDef {
        id: POTTED_PLANT,
        name: "작은 화분",
        use_text: PLACE_AT_HOME,
        furniture: place(FurnitureKind::Plant, 0.7, 0.7),
    },
    ItemDef {
        id: CHAIR,
        name: "의자",
        use_text: PLACE_AT_HOME,
        furniture: place(FurnitureKind::Chair, 0.6, 0.6),
    },
    ItemDef {
        id: TABLE,
        name: "탁자",
        use_text: PLACE_AT_HOME,
        furniture: place(FurnitureKind::Table, 1.4, 0.9),
    },
    ItemDef {
        id: RUG,
        name: "러그",
        use_text: PLACE_AT_HOME,
        furniture: place(FurnitureKind::Rug, 2.4, 1.6),
    },
    ItemDef {
        id: LAMP,
        name: "스탠드 조명",
        use_text: PLACE_AT_HOME,
        furniture: place(FurnitureKind::Lamp, 0.5, 0.5),
    },
    ItemDef {
        id: BOOKSHELF,
        name: "책장",
        use_text: PLACE_AT_HOME,
        furniture: place(FurnitureKind::Bookshelf, 1.2, 0.4),
    },
    ItemDef {
        id: SOFA,
        name: "소파",
        use_text: PLACE_AT_HOME,
        furniture: place(FurnitureKind::Sofa, 2.2, 0.9),
    },
    ItemDef {
        id: BED,
        name: "침대",
        use_text: PLACE_AT_HOME,
        furniture: place(FurnitureKind::Bed, 1.4, 2.1),
    },
    ItemDef {
        id: FISHING_ROD,
        name: "낚싯대",
        use_text: "연못가에서 F를 누르면 낚시를 해요",
        furniture: None,
    },
    ItemDef {
        id: MINNOW,
        name: "송사리",
        use_text: RELEASE,
        furniture: None,
    },
    ItemDef {
        id: CRUCIAN,
        name: "붕어",
        use_text: RELEASE,
        furniture: None,
    },
    ItemDef {
        id: CARP,
        name: "잉어",
        use_text: RELEASE,
        furniture: None,
    },
    ItemDef {
        id: TROUT,
        name: "무지개송어",
        use_text: RELEASE,
        furniture: None,
    },
    ItemDef {
        id: GOLDEN_CARP,
        name: "황금 잉어",
        use_text: RELEASE,
        furniture: None,
    },
    ItemDef {
        id: LETTUCE_SEED,
        name: "상추 씨앗",
        use_text: PLANT_AT_HOME,
        furniture: None,
    },
    ItemDef {
        id: TOMATO_SEED,
        name: "토마토 씨앗",
        use_text: PLANT_AT_HOME,
        furniture: None,
    },
    ItemDef {
        id: STRAWBERRY_SEED,
        name: "딸기 씨앗",
        use_text: PLANT_AT_HOME,
        furniture: None,
    },
    ItemDef {
        id: SUNFLOWER_SEED,
        name: "해바라기 씨앗",
        use_text: PLANT_AT_HOME,
        furniture: None,
    },
    ItemDef {
        id: LETTUCE,
        name: "상추",
        use_text: "아삭한 상추를 먹었어요.",
        furniture: None,
    },
    ItemDef {
        id: TOMATO,
        name: "토마토",
        use_text: "새콤달콤한 토마토를 먹었어요.",
        furniture: None,
    },
    ItemDef {
        id: STRAWBERRY,
        name: "딸기",
        use_text: "달콤한 딸기를 먹었어요!",
        furniture: None,
    },
    ItemDef {
        id: SUNFLOWER,
        name: "해바라기",
        use_text: "커다란 해바라기를 바라봤어요. 기분이 환해져요.",
        furniture: None,
    },
    ItemDef {
        id: BLOSSOM_FISH,
        name: "꽃붕어",
        use_text: RELEASE,
        furniture: None,
    },
    ItemDef {
        id: SWEETFISH,
        name: "은어",
        use_text: RELEASE,
        furniture: None,
    },
    ItemDef {
        id: SALMON,
        name: "연어",
        use_text: RELEASE,
        furniture: None,
    },
    ItemDef {
        id: SMELT,
        name: "빙어",
        use_text: RELEASE,
        furniture: None,
    },
    ItemDef {
        id: GLASSES,
        name: "안경",
        use_text: WEAR,
        furniture: None,
    },
    ItemDef {
        id: SCARF,
        name: "목도리",
        use_text: WEAR,
        furniture: None,
    },
    ItemDef {
        id: BACKPACK,
        name: "책가방",
        use_text: WEAR,
        furniture: None,
    },
    ItemDef {
        id: STRAW_HAT,
        name: "밀짚모자",
        use_text: WEAR,
        furniture: None,
    },
    ItemDef {
        id: FLOWER_PIN,
        name: "꽃 머리핀",
        use_text: WEAR,
        furniture: None,
    },
    ItemDef {
        id: BERET,
        name: "베레모",
        use_text: WEAR,
        furniture: None,
    },
    ItemDef {
        id: SWEATER,
        name: "니트 스웨터",
        use_text: WEAR,
        furniture: None,
    },
    ItemDef {
        id: HOODIE,
        name: "후드티",
        use_text: WEAR,
        furniture: None,
    },
    ItemDef {
        id: PARCEL,
        name: "꾸러미",
        use_text: "누군가에게 전해 줄 꾸러미예요. 열어 보면 안 돼요!",
        furniture: None,
    },
];

pub fn item(id: ItemId) -> Option<&'static ItemDef> {
    ITEMS.iter().find(|d| d.id == id)
}

/// 새 캐릭터가 받는 돈
pub const START_COINS: i64 = 1000;
/// 한 칸에 쌓을 수 있는 최대 개수
pub const MAX_STACK: u32 = 99;
/// 가방 칸 수 (물건 종류 수)
pub const MAX_SLOTS: usize = 24;
/// 바닥에 놓인 물건을 주울 수 있는 거리 (m)
pub const TAKE_REACH: f32 = 2.2;

/// 지갑과 가방
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Inventory {
    pub coins: i64,
    /// (물건, 개수). 개수는 항상 1 이상, 같은 물건은 한 칸에.
    pub items: Vec<(ItemId, u32)>,
}

impl Inventory {
    pub fn starting() -> Self {
        Self {
            coins: START_COINS,
            items: vec![(COFFEE, 1)],
        }
    }

    pub fn count(&self, item: ItemId) -> u32 {
        self.items
            .iter()
            .find(|(i, _)| *i == item)
            .map_or(0, |(_, n)| *n)
    }

    /// 넣을 자리가 있는지
    pub fn can_add(&self, item: ItemId, n: u32) -> bool {
        match self.items.iter().find(|(i, _)| *i == item) {
            Some((_, have)) => have + n <= MAX_STACK,
            None => self.items.len() < MAX_SLOTS && n <= MAX_STACK,
        }
    }

    pub fn add(&mut self, item: ItemId, n: u32) -> bool {
        if n == 0 || !self.can_add(item, n) {
            return false;
        }
        match self.items.iter_mut().find(|(i, _)| *i == item) {
            Some((_, have)) => *have += n,
            None => self.items.push((item, n)),
        }
        true
    }

    pub fn remove(&mut self, item: ItemId, n: u32) -> bool {
        let Some(pos) = self.items.iter().position(|(i, _)| *i == item) else {
            return false;
        };
        let have = &mut self.items[pos].1;
        if n == 0 || *have < n {
            return false;
        }
        *have -= n;
        if *have == 0 {
            self.items.remove(pos);
        }
        true
    }

    /// 돈을 받는다
    pub fn earn(&mut self, amount: i64) {
        self.coins = self.coins.saturating_add(amount.max(0));
    }

    /// 돈을 낸다. 모자라면 아무것도 바뀌지 않는다.
    pub fn pay(&mut self, price: i64) -> bool {
        if price < 0 || self.coins < price {
            return false;
        }
        self.coins -= price;
        true
    }

    /// 잘못된 값(음수 돈, 0개, 모르는 물건, 너무 많은 칸)을 정리한다. 저장소에서 읽은 뒤 쓴다.
    pub fn sanitized(mut self) -> Self {
        self.coins = self.coins.max(0);
        let mut clean = Inventory {
            coins: self.coins,
            items: Vec::new(),
        };
        for (item_id, n) in self.items.drain(..) {
            if item(item_id).is_some() {
                clean.add(item_id, n.min(MAX_STACK));
            }
        }
        clean
    }
}

/// 받침이 있으면 "을", 없으면 "를" (한글이 아니면 "을(를)")
pub fn object_particle(word: &str) -> &'static str {
    match word.chars().last() {
        Some(c @ '가'..='힣') => {
            if (c as u32 - '가' as u32).is_multiple_of(28) {
                "를"
            } else {
                "을"
            }
        }
        _ => "을(를)",
    }
}

/// 숫자를 세 자리마다 쉼표로 (1,000)
pub fn format_coins(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_have_unique_ids() {
        for (i, a) in ITEMS.iter().enumerate() {
            assert!(ITEMS[i + 1..].iter().all(|b| b.id != a.id), "{}", a.name);
        }
    }

    #[test]
    fn add_remove_and_limits() {
        let mut inv = Inventory::default();
        assert!(inv.add(COFFEE, 2));
        assert!(inv.add(COFFEE, 3));
        assert_eq!(inv.count(COFFEE), 5);
        assert_eq!(inv.items.len(), 1, "같은 물건은 한 칸");
        assert!(!inv.add(COFFEE, MAX_STACK), "한 칸 최대 개수");
        assert!(!inv.remove(COFFEE, 6));
        assert!(inv.remove(COFFEE, 5));
        assert!(inv.items.is_empty(), "0개가 되면 칸이 빈다");
        assert!(!inv.remove(COOKIE, 1));
        assert!(!inv.add(COOKIE, 0));
    }

    #[test]
    fn paying() {
        let mut inv = Inventory::starting();
        assert!(inv.pay(400));
        assert_eq!(inv.coins, 600);
        assert!(!inv.pay(601), "모자라면 안 낸다");
        assert_eq!(inv.coins, 600);
        assert!(!inv.pay(-5), "음수 값은 거부");
    }

    #[test]
    fn sanitize_drops_bad_data() {
        let inv = Inventory {
            coins: -10,
            items: vec![(COFFEE, 500), (999, 3), (COOKIE, 0), (COFFEE, 1)],
        }
        .sanitized();
        assert_eq!(inv.coins, 0);
        assert_eq!(inv.items, vec![(COFFEE, MAX_STACK)]);
    }

    #[test]
    fn korean_particles_and_numbers() {
        assert_eq!(object_particle("커피"), "를");
        assert_eq!(object_particle("꽃다발"), "을");
        assert_eq!(object_particle("ABC"), "을(를)");
        assert_eq!(format_coins(1000), "1,000");
        assert_eq!(format_coins(123), "123");
        assert_eq!(format_coins(1234567), "1,234,567");
        assert_eq!(format_coins(-1500), "-1,500");
    }
}
