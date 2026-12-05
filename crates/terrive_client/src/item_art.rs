//! 물건마다 보이는 모습: 가방 칸의 그림표와 색, 바닥에 놓였을 때의 모양.

use terrive_render::{Icon, Rgba};
use terrive_shared::items::{self as it, ItemId};

/// 가방 칸에 그리는 그림표
pub fn icon(id: ItemId) -> Icon {
    match id {
        it::COFFEE => Icon::Cup,
        it::SANDWICH => Icon::Sandwich,
        it::COOKIE => Icon::Cookie,
        it::FLOWERS => Icon::Bouquet,
        it::POTTED_PLANT => Icon::Pot,
        it::CHAIR => Icon::Chair,
        it::TABLE => Icon::Table,
        it::RUG => Icon::Rug,
        it::LAMP => Icon::Lamp,
        it::BOOKSHELF => Icon::Shelf,
        it::SOFA => Icon::Sofa,
        it::BED => Icon::Bed,
        it::FISHING_ROD => Icon::Rod,
        it::MINNOW | it::CRUCIAN | it::CARP | it::TROUT | it::GOLDEN_CARP => Icon::Fish,
        it::LETTUCE_SEED | it::TOMATO_SEED | it::STRAWBERRY_SEED | it::SUNFLOWER_SEED => Icon::Seed,
        it::LETTUCE => Icon::Lettuce,
        it::TOMATO => Icon::Tomato,
        it::STRAWBERRY => Icon::Berry,
        it::SUNFLOWER => Icon::Sunflower,
        _ => Icon::Bag,
    }
}

/// 물건 색 (선형, 짙은 바탕 위에서 잘 보이게 밝게)
pub fn color(id: ItemId) -> Rgba {
    let c = match id {
        it::COFFEE => [0.78, 0.5, 0.3],
        it::SANDWICH => [0.96, 0.78, 0.42],
        it::COOKIE => [0.88, 0.6, 0.3],
        it::FLOWERS => [0.98, 0.5, 0.66],
        it::POTTED_PLANT => [0.5, 0.85, 0.38],
        it::CHAIR | it::TABLE | it::BOOKSHELF => [0.88, 0.64, 0.38],
        it::RUG => [0.88, 0.42, 0.4],
        it::LAMP => [1.0, 0.86, 0.48],
        it::SOFA => [0.5, 0.66, 0.95],
        it::BED => [0.66, 0.76, 0.98],
        it::FISHING_ROD => [0.85, 0.74, 0.52],
        it::MINNOW => [0.72, 0.8, 0.86],
        it::CRUCIAN => [0.8, 0.74, 0.5],
        it::CARP => [0.92, 0.56, 0.34],
        it::TROUT => [0.82, 0.62, 0.86],
        it::GOLDEN_CARP => [1.0, 0.8, 0.22],
        it::LETTUCE_SEED | it::TOMATO_SEED | it::STRAWBERRY_SEED | it::SUNFLOWER_SEED => {
            [0.86, 0.74, 0.5]
        }
        it::LETTUCE => [0.55, 0.92, 0.38],
        it::TOMATO => [1.0, 0.34, 0.24],
        it::STRAWBERRY => [1.0, 0.3, 0.4],
        it::SUNFLOWER => [1.0, 0.82, 0.2],
        _ => [0.9, 0.86, 0.76],
    };
    [c[0], c[1], c[2], 1.0]
}

/// 바닥에 놓였을 때의 모양
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// 나무 상자 (가구)
    Crate,
    Fish,
    Rod,
    /// 천 주머니 (먹을 것·씨앗·꽃)
    Pouch,
}

pub fn look(id: ItemId) -> Look {
    if it::item(id).is_some_and(|d| d.furniture.is_some()) {
        return Look::Crate;
    }
    match id {
        it::MINNOW | it::CRUCIAN | it::CARP | it::TROUT | it::GOLDEN_CARP => Look::Fish,
        it::FISHING_ROD => Look::Rod,
        _ => Look::Pouch,
    }
}

/// 가방에서 보여 줄 짧은 설명 (쓰면 어떻게 되는지)
pub fn describe(id: ItemId) -> &'static str {
    if it::item(id).is_some_and(|d| d.furniture.is_some()) {
        return "내 집에서 쓰면 바라보는 곳에 놓여요";
    }
    match id {
        it::COFFEE | it::SANDWICH | it::COOKIE | it::LETTUCE | it::TOMATO | it::STRAWBERRY => {
            "쓰면 먹어요 · 가게에 팔 수도 있어요"
        }
        it::FLOWERS | it::SUNFLOWER => "쓰면 향기를 맡아요 · 선물로 바닥에 놓아 줘도 좋아요",
        it::FISHING_ROD => "갖고 있으면 연못가에서 F로 낚시를 해요",
        it::MINNOW | it::CRUCIAN | it::CARP | it::TROUT | it::GOLDEN_CARP => {
            "쓰면 연못에 놓아 줘요 · 낚시터 매점에 팔 수 있어요"
        }
        it::LETTUCE_SEED | it::TOMATO_SEED | it::STRAWBERRY_SEED | it::SUNFLOWER_SEED => {
            "내 집 화분 앞에서 쓰면 심어요"
        }
        _ => "",
    }
}

/// 귀한 물건 (하나여도 내려놓기 전에 한 번 더 묻는다)
pub fn precious(id: ItemId) -> bool {
    it::item(id).is_some_and(|d| d.furniture.is_some())
        || matches!(id, it::GOLDEN_CARP | it::TROUT | it::FISHING_ROD)
}

pub fn name(id: ItemId) -> &'static str {
    it::item(id).map_or("물건", |d| d.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_has_its_own_picture() {
        for d in it::ITEMS {
            assert_ne!(icon(d.id), Icon::Bag, "{}", d.name);
        }
    }
}
