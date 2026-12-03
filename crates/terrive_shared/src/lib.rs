//! 클라이언트와 서버가 함께 쓰는 월드 규칙과 프로토콜 정의.

pub mod components;
pub mod movement;
pub mod protocol;
pub mod worldgen;

/// 프로토콜이 호환되지 않게 바뀔 때마다 올린다.
pub const PROTOCOL_VERSION: u32 = 1;

/// 서버 시뮬레이션 틱 (초당)
pub const TICK_RATE: u32 = 20;

/// 현실 1초 = 게임 60초 → 게임 하루 = 현실 24분
pub const TIME_SCALE: f64 = 60.0;

/// 월드가 처음 시작하는 시각
pub const START_HOUR: f64 = 8.0;

/// 월드 크기: 원점 기준 ±WORLD_HALF 미터
pub const WORLD_HALF: f32 = 100.0;

pub fn new_world_clock() -> terrive_core::WorldClock {
    terrive_core::WorldClock::new(START_HOUR, TIME_SCALE)
}
