//! 월드 시간: 현실 시간에 배율을 곱해 하루가 흐른다.

pub const SECONDS_PER_DAY: f64 = 86_400.0;

#[derive(Debug, Clone)]
pub struct WorldClock {
    day: u64,
    /// 하루 중 경과한 게임 초 (0 이상 SECONDS_PER_DAY 미만)
    time_of_day: f64,
    /// 현실 1초당 게임 초
    scale: f64,
}

impl WorldClock {
    pub fn new(start_hour: f64, scale: f64) -> Self {
        Self {
            day: 0,
            time_of_day: (start_hour * 3600.0).rem_euclid(SECONDS_PER_DAY),
            scale,
        }
    }

    /// 현실 경과 시간(초)만큼 게임 시간을 진행한다.
    pub fn advance(&mut self, real_seconds: f64) {
        let total = self.time_of_day + real_seconds * self.scale;
        self.day += (total / SECONDS_PER_DAY).floor() as u64;
        self.time_of_day = total.rem_euclid(SECONDS_PER_DAY);
    }

    /// 서버 시각에 맞춘다 (네트워크 동기화)
    pub fn set(&mut self, day: u64, time_of_day: f64) {
        self.day = day;
        self.time_of_day = time_of_day.rem_euclid(SECONDS_PER_DAY);
    }

    /// 하루 중 경과한 게임 초
    pub fn time_of_day(&self) -> f64 {
        self.time_of_day
    }

    pub fn day(&self) -> u64 {
        self.day
    }

    /// 0.0 ~ 24.0
    pub fn hour(&self) -> f64 {
        self.time_of_day / 3600.0
    }

    /// 0.0(밤) ~ 1.0(한낮). 6시 일출, 18시 일몰 기준.
    pub fn daylight(&self) -> f32 {
        let x = ((self.hour() - 6.0) / 12.0 * std::f64::consts::PI).sin();
        x.clamp(0.0, 1.0).sqrt() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_into_next_day() {
        let mut c = WorldClock::new(23.0, 3600.0); // 현실 1초 = 1시간
        c.advance(2.0);
        assert_eq!(c.day(), 1);
        assert!((c.hour() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn daylight_extremes() {
        assert!(WorldClock::new(12.0, 1.0).daylight() > 0.99);
        assert_eq!(WorldClock::new(0.0, 1.0).daylight(), 0.0);
    }
}
