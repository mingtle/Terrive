//! 첫 안내: 이름과 외형 → 안내원 만나기 → 첫 출근 → 첫 월급 → 가구 사기 → 집에 놓기.
//! 일·생활·놀이를 한 바퀴 돌아보게 한다. 진행은 서버가 정한다.

use terrive_math::Vec3;

use crate::map::{BuildingKind, OFFICE, OUTDOOR, SeatKind, WorldMap, ZoneId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Guide {
    #[default]
    Look,
    Meet,
    ClockIn,
    Work,
    Buy,
    Place,
    Done,
}

/// 안내 중 이만큼(게임 초) 일하면 첫 월급을 받는다 (현실로 30초)
pub const FIRST_PAY_SECONDS: u32 = 30 * 60;
pub const FIRST_PAY: i64 = 500;
pub const DONE_REWARD: i64 = 300;

impl Guide {
    pub const ALL: [Guide; 7] = [
        Guide::Look,
        Guide::Meet,
        Guide::ClockIn,
        Guide::Work,
        Guide::Buy,
        Guide::Place,
        Guide::Done,
    ];

    pub fn from_u8(v: u8) -> Option<Self> {
        Self::ALL.get(v as usize).copied()
    }

    pub fn next(self) -> Self {
        Self::from_u8(self as u8 + 1).unwrap_or(Guide::Done)
    }

    /// 회사 일을 해 보는 단계 (이때는 밤이라도 일할 수 있다)
    pub fn working(self) -> bool {
        matches!(self, Guide::ClockIn | Guide::Work)
    }

    /// (할 일, 설명)
    pub fn text(self) -> (&'static str, &'static str) {
        match self {
            Guide::Look => (
                "이름과 모습 정하기",
                "내 정보 → 꾸미기에서 고르고 \"이대로 시작\"",
            ),
            Guide::Meet => ("안내원 하루 만나기", "광장에 서 있는 하루에게 가서 F"),
            Guide::ClockIn => ("첫 출근", "북쪽 회사 건물로 걸어 들어가요"),
            Guide::Work => ("첫 월급 받기", "책상 의자에 F로 앉아 잠깐 일해요"),
            Guide::Buy => (
                "내 집에 놓을 가구 사기",
                "생활용품점에 들어가 점원에게 말을 걸어요",
            ),
            Guide::Place => (
                "집에 가구 놓기",
                "주택 문으로 걸어 들어가 가방(I)에서 가구를 쓰면 놓여요",
            ),
            Guide::Done => ("", ""),
        }
    }

    /// 가야 할 곳
    pub fn target(self, map: &WorldMap) -> Option<(ZoneId, Vec3)> {
        match self {
            Guide::Look | Guide::Done => None,
            Guide::Meet => Some((OUTDOOR, crate::people::GREETER_SPOT)),
            Guide::ClockIn => map
                .buildings
                .iter()
                .find(|b| b.kind == BuildingKind::Office)
                .map(|b| (OUTDOOR, Vec3::new(b.door_x, 0.0, b.door_z()))),
            Guide::Work => map
                .seats
                .iter()
                .find(|s| s.kind == SeatKind::Desk)
                .map(|s| (OFFICE, s.position)),
            Guide::Buy => map
                .shops
                .iter()
                .find(|s| s.name == "생활용품점")
                .map(|s| (OUTDOOR, s.outside.unwrap_or(s.position))),
            Guide::Place => map.house_entrances.first().map(|p| (OUTDOOR, *p)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_has_somewhere_to_go() {
        let map = WorldMap::build();
        let mut g = Guide::Look;
        let mut steps = 0;
        while g != Guide::Done {
            assert!(!g.text().0.is_empty());
            assert_eq!(Guide::from_u8(g as u8), Some(g));
            assert_eq!(g.target(&map).is_some(), g != Guide::Look, "{g:?}");
            g = g.next();
            steps += 1;
        }
        assert_eq!(steps, 6);
        assert_eq!(Guide::from_u8(7), None);
    }
}
