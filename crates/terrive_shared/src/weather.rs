//! 날씨. 날짜와 시각만으로 정해지므로 서버가 따로 보내지 않아도 모두가 같은 날씨를 본다.
//!
//! - 3시간마다 새 날씨를 뽑는다 (날짜·시간대로 섞은 값이라 매번 같다).
//! - 28일 중 마지막 7일은 겨울: 비 대신 눈이 온다.
//! - 날씨가 바뀔 때는 30분(게임 시간) 동안 천천히 바뀐다.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weather {
    Clear,
    Cloudy,
    Rain,
    Snow,
}

impl Weather {
    pub fn name(self) -> &'static str {
        match self {
            Weather::Clear => "맑음",
            Weather::Cloudy => "흐림",
            Weather::Rain => "비",
            Weather::Snow => "눈",
        }
    }

    /// 구름 낀 정도 (0 맑음 ~ 1 잔뜩)
    fn clouds(self) -> f32 {
        match self {
            Weather::Clear => 0.0,
            Weather::Cloudy => 0.6,
            Weather::Rain | Weather::Snow => 1.0,
        }
    }
}

const BLOCK_HOURS: f64 = 3.0;
const BLEND_HOURS: f64 = 0.5;
const SEASON_DAYS: u64 = 28;

pub fn is_winter(day: u64) -> bool {
    day % SEASON_DAYS >= SEASON_DAYS - 7
}

fn mix(mut x: u64) -> u64 {
    // splitmix64
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// 날짜의 몇 번째 3시간 구간의 날씨
fn block_weather(day: u64, block: u64) -> Weather {
    let roll = mix(day.wrapping_mul(16).wrapping_add(block) ^ 0x0057_4541_5448_4552) % 100;
    match (is_winter(day), roll) {
        (_, 0..=49) => Weather::Clear,
        (_, 50..=74) => Weather::Cloudy,
        (true, _) => Weather::Snow,
        (false, _) => Weather::Rain,
    }
}

/// 지금 날씨 상태
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherNow {
    /// 지금 구간의 날씨 (화면 표시용)
    pub kind: Weather,
    /// 구름 (0~1)
    pub clouds: f32,
    /// 비 세기 (0~1)
    pub rain: f32,
    /// 눈 세기 (0~1)
    pub snow: f32,
}

pub fn weather_at(day: u64, hour: f64) -> WeatherNow {
    let hour = hour.clamp(0.0, 23.999);
    let block = (hour / BLOCK_HOURS) as u64;
    let current = block_weather(day, block);
    let previous = if block == 0 {
        block_weather(day.wrapping_sub(1), (24.0 / BLOCK_HOURS) as u64 - 1)
    } else {
        block_weather(day, block - 1)
    };
    let into = hour - block as f64 * BLOCK_HOURS;
    let t = (into / BLEND_HOURS).clamp(0.0, 1.0) as f32;
    let amount = |w: Weather, kind: Weather| if w == kind { 1.0 } else { 0.0 };
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    WeatherNow {
        kind: current,
        clouds: lerp(previous.clouds(), current.clouds()),
        rain: lerp(
            amount(previous, Weather::Rain),
            amount(current, Weather::Rain),
        ),
        snow: lerp(
            amount(previous, Weather::Snow),
            amount(current, Weather::Snow),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_time_same_weather() {
        assert_eq!(weather_at(5, 13.2), weather_at(5, 13.2));
    }

    #[test]
    fn has_variety_and_no_snow_outside_winter() {
        let mut seen = std::collections::HashSet::new();
        for day in 0..56 {
            for block in 0..8 {
                let w = weather_at(day, block as f64 * 3.0 + 1.0).kind;
                if !is_winter(day) {
                    assert_ne!(w, Weather::Snow, "{day}일");
                } else {
                    assert_ne!(w, Weather::Rain, "{day}일");
                }
                seen.insert(w);
            }
        }
        assert_eq!(seen.len(), 4, "네 가지 날씨가 모두 나온다");
    }

    #[test]
    fn changes_smoothly() {
        // 구간이 바뀐 직후에는 이전 날씨와 섞여 있다
        for day in 0..30 {
            for block in 1..8u64 {
                let start = block as f64 * 3.0;
                let a = weather_at(day, start - 0.01);
                let b = weather_at(day, start + 0.01);
                assert!((a.clouds - b.clouds).abs() < 0.05, "{day}일 {start}시");
                assert!((a.rain - b.rain).abs() < 0.05);
            }
        }
    }
}
