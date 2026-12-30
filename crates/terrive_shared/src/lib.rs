//! 클라이언트와 서버가 함께 쓰는 월드 규칙과 프로토콜 정의.

pub mod avatar;
pub mod city;
pub mod components;
pub mod daily;
pub mod garden;
pub mod guide;
pub mod home;
pub mod interpolation;
pub mod items;
pub mod map;
pub mod movement;
pub mod people;
pub mod play;
pub mod prediction;
pub mod profile;
pub mod protocol;
pub mod race;
pub mod season;
pub mod shops;
pub mod weather;
pub mod work;
pub mod worldgen;

/// 프로토콜이 호환되지 않게 바뀔 때마다 올린다.
pub const PROTOCOL_VERSION: u32 = 33;

/// 시뮬레이션 틱 (초당). 서버와 클라이언트 예측이 같은 간격으로 움직여야 결과가 일치한다.
pub const TICK_RATE: u32 = 60;

/// 한 틱의 길이 (초)
pub const TICK_DT: f32 = 1.0 / TICK_RATE as f32;

/// 이 틱마다 한 번 스냅샷을 보낸다 (60 / 3 = 초당 20번)
pub const SNAPSHOT_EVERY: u32 = 3;

/// 현실 1초 = 게임 60초 → 게임 하루 = 현실 24분
pub const TIME_SCALE: f64 = 60.0;

/// 월드가 처음 시작하는 시각
pub const START_HOUR: f64 = 8.0;

/// 월드 크기: 원점 기준 ±WORLD_HALF 미터
pub const WORLD_HALF: f32 = 500.0;

pub fn new_world_clock() -> terrive_core::WorldClock {
    terrive_core::WorldClock::new(START_HOUR, TIME_SCALE)
}
