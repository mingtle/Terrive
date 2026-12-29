//! 텃밭: 집마다 있는 화분 세 개에 씨앗을 심고, 물을 주며 키워 거둔다.
//!
//! - 자라는 시간은 게임 시간으로 센다. 물을 준 뒤 WATER_HOURS 동안만 자란다 (말라 있으면 멈춘다).
//! - 접속하지 않은 동안에도 자란다: 마지막으로 계산한 때부터 지금까지 물이 있던 만큼 더한다.
//! - 다 자라면 F로 거두어 열매를 가방에 넣는다. 열매는 씨앗 가게에 팔 수 있다.

use terrive_math::Vec3;

use crate::items::{self, ItemId};
use crate::map::{HOME_HALF_X, Rect};

/// 집마다 있는 화분 수
/// 이웃 화분에 물을 주면 받는 코인
pub const NEIGHBOR_PAY: i64 = 10;
pub const PLOTS: usize = 3;
/// 화분 앞 이 거리 안에서 돌볼 수 있다
pub const TEND_REACH: f32 = 1.6;
/// 물을 한 번 주면 이만큼(게임 시간) 촉촉하다
pub const WATER_HOURS: u64 = 6;
/// 화분 크기 (바닥)
pub const PLANTER_WIDTH: f32 = 0.9;
pub const PLANTER_DEPTH: f32 = 1.1;

/// 화분 자리 (HOME 틀 좌표, 서쪽 벽을 따라)
pub fn planter(slot: usize) -> Vec3 {
    Vec3::new(
        -HOME_HALF_X + 0.15 + PLANTER_WIDTH / 2.0,
        0.0,
        -3.2 + slot as f32 * 1.5,
    )
}

/// 화분이 차지하는 바닥 (몸이 부딪힌다)
pub fn planter_box(slot: usize) -> Rect {
    let p = planter(slot);
    Rect::centered(p.x, p.z, PLANTER_WIDTH, PLANTER_DEPTH)
}

/// 이 위치에서 돌볼 수 있는 가장 가까운 화분
pub fn nearest_plot(position: Vec3) -> Option<usize> {
    (0..PLOTS)
        .map(|i| (i, crate::map::horizontal_distance(planter(i), position)))
        .filter(|(_, d)| *d <= TEND_REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

pub struct CropDef {
    pub seed: ItemId,
    pub produce: ItemId,
    /// 다 자라는 데 필요한, 물이 있던 게임 시간 (분)
    pub grow_minutes: u64,
    /// 거두면 나오는 열매 수
    pub yield_count: u32,
}

pub const CROPS: [CropDef; 4] = [
    CropDef {
        seed: items::LETTUCE_SEED,
        produce: items::LETTUCE,
        grow_minutes: 2 * 60,
        yield_count: 3,
    },
    CropDef {
        seed: items::TOMATO_SEED,
        produce: items::TOMATO,
        grow_minutes: 5 * 60,
        yield_count: 4,
    },
    CropDef {
        seed: items::STRAWBERRY_SEED,
        produce: items::STRAWBERRY,
        grow_minutes: 10 * 60,
        yield_count: 5,
    },
    CropDef {
        seed: items::SUNFLOWER_SEED,
        produce: items::SUNFLOWER,
        grow_minutes: 20 * 60,
        yield_count: 1,
    },
];

pub fn crop_of_seed(seed: ItemId) -> Option<&'static CropDef> {
    CROPS.iter().find(|c| c.seed == seed)
}

/// 게임 시작부터 센 절대 분 (날짜 × 1440 + 그날의 분)
pub fn game_minute(day: u64, time_of_day_secs: f64) -> u64 {
    day * 1440 + (time_of_day_secs / 60.0) as u64
}

/// 화분 하나의 상태
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Plot {
    /// 심은 씨앗 (None이면 빈 화분)
    pub seed: Option<ItemId>,
    /// 지금까지 자란 시간 (분)
    pub grown: u64,
    /// 이 절대 분까지 촉촉하다
    pub wet_until: u64,
    /// 마지막으로 자람을 계산한 절대 분
    pub updated: u64,
}

/// 보이는 자람 단계
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Empty,
    Seed,
    Sprout,
    Growing,
    Ripe,
}

impl Stage {
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(c: u8) -> Option<Self> {
        Some(match c {
            0 => Stage::Empty,
            1 => Stage::Seed,
            2 => Stage::Sprout,
            3 => Stage::Growing,
            4 => Stage::Ripe,
            _ => return None,
        })
    }
}

impl Plot {
    /// `now`까지 물이 있던 시간만큼 자라게 한다
    pub fn advance(&mut self, now: u64) {
        if now <= self.updated {
            return;
        }
        if self.seed.is_some() {
            let wet_end = self.wet_until.min(now);
            if wet_end > self.updated {
                self.grown += wet_end - self.updated;
            }
        }
        self.updated = now;
    }

    pub fn crop(&self) -> Option<&'static CropDef> {
        self.seed.and_then(crop_of_seed)
    }

    pub fn stage(&self) -> Stage {
        let Some(crop) = self.crop() else {
            return Stage::Empty;
        };
        let t = self.grown as f32 / crop.grow_minutes as f32;
        match t {
            t if t >= 1.0 => Stage::Ripe,
            t if t >= 0.5 => Stage::Growing,
            t if t >= 0.15 => Stage::Sprout,
            _ => Stage::Seed,
        }
    }

    pub fn wet(&self, now: u64) -> bool {
        self.seed.is_some() && now < self.wet_until
    }

    pub fn plant(&mut self, seed: ItemId, now: u64) -> bool {
        if self.seed.is_some() || crop_of_seed(seed).is_none() {
            return false;
        }
        *self = Plot {
            seed: Some(seed),
            grown: 0,
            wet_until: now,
            updated: now,
        };
        true
    }

    pub fn water(&mut self, now: u64) {
        self.advance(now);
        self.wet_until = now + WATER_HOURS * 60;
    }

    /// 다 자랐으면 거두고 (열매, 개수)를 돌려준다
    pub fn harvest(&mut self, now: u64) -> Option<(ItemId, u32)> {
        self.advance(now);
        if self.stage() != Stage::Ripe {
            return None;
        }
        let crop = self.crop()?;
        *self = Plot {
            updated: now,
            ..Plot::default()
        };
        Some((crop.produce, crop.yield_count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_only_while_watered() {
        let mut p = Plot::default();
        assert!(p.plant(items::LETTUCE_SEED, 100));
        assert!(!p.plant(items::TOMATO_SEED, 100), "이미 심었다");
        p.advance(400);
        assert_eq!(p.grown, 0, "물을 안 주면 자라지 않는다");
        assert_eq!(p.stage(), Stage::Seed);
        p.water(400);
        p.advance(460);
        assert_eq!(p.grown, 60);
        assert_eq!(p.stage(), Stage::Growing);
        assert_eq!(p.harvest(460), None, "아직 덜 자랐다");
        // 오래 자리를 비워도 물이 있던 6시간만큼만 자란다
        p.advance(400 + 24 * 60);
        assert_eq!(p.grown, WATER_HOURS * 60);
        assert_eq!(p.stage(), Stage::Ripe);
        assert_eq!(p.harvest(2000), Some((items::LETTUCE, 3)));
        assert_eq!(p.stage(), Stage::Empty);
    }

    #[test]
    fn planters_fit_in_the_room_and_reach_works() {
        for i in 0..PLOTS {
            let b = planter_box(i);
            assert!(b.min_x >= -HOME_HALF_X && b.max_z <= crate::map::HOME_HALF_Z);
            let front = planter(i) + Vec3::X * 1.0;
            assert_eq!(nearest_plot(front), Some(i));
        }
        assert_eq!(nearest_plot(Vec3::new(4.0, 0.0, 0.0)), None);
    }

    #[test]
    fn every_crop_is_a_known_item() {
        for c in &CROPS {
            assert!(items::item(c.seed).is_some() && items::item(c.produce).is_some());
        }
    }
}
