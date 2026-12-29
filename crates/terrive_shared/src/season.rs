//! 계절: 게임 28일이 한 해이고 이레마다 바뀐다 (현실로 약 세 시간). 날씨(weather)와 같은 날짜를 쓴다.
//! 계절마다 잡히는 물고기와 저녁 축제 이름이 다르다.

use crate::items::{self, ItemId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

pub const DAYS_PER_SEASON: u64 = 7;
pub const YEAR_DAYS: u64 = DAYS_PER_SEASON * 4;

impl Season {
    pub const ALL: [Season; 4] = [
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ];

    pub fn of(day: u64) -> Self {
        Self::ALL[(day % YEAR_DAYS / DAYS_PER_SEASON) as usize]
    }

    pub fn name(self) -> &'static str {
        match self {
            Season::Spring => "봄",
            Season::Summer => "여름",
            Season::Autumn => "가을",
            Season::Winter => "겨울",
        }
    }

    /// 저녁 광장 축제의 이름
    pub fn festival(self) -> &'static str {
        match self {
            Season::Spring => "벚꽃 축제",
            Season::Summer => "여름밤 축제",
            Season::Autumn => "단풍 축제",
            Season::Winter => "눈꽃 축제",
        }
    }

    /// 이 계절에만 잡히는 물고기
    pub fn fish(self) -> ItemId {
        match self {
            Season::Spring => items::BLOSSOM_FISH,
            Season::Summer => items::SWEETFISH,
            Season::Autumn => items::SALMON,
            Season::Winter => items::SMELT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winter_matches_the_snow() {
        for day in 0..80 {
            assert_eq!(
                Season::of(day) == Season::Winter,
                crate::weather::is_winter(day)
            );
        }
        assert_eq!(Season::of(0), Season::Spring);
    }
}
