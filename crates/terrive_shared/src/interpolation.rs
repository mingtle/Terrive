//! 다른 플레이어 보간 (interpolation buffer).
//!
//! 스냅샷은 초당 20번, 들쭉날쭉한 간격으로 도착한다. 받은 즉시 그리면 뚝뚝 끊기므로
//! 조금(약 0.1초) 과거 시점을 기준으로, 앞뒤 두 스냅샷 사이를 매끄럽게 이어서 그린다.

use std::collections::VecDeque;

use terrive_math::{Vec3, lerp_angle};

use crate::TICK_RATE;

/// 보간 기준을 최신 서버 시각보다 이만큼(틱) 과거로 둔다. 스냅샷 2개 간격 = 0.1초.
pub const INTERP_DELAY_TICKS: f64 = 6.0;
/// 다음 스냅샷이 늦을 때 마지막 움직임대로 이만큼(틱)까지만 앞질러 그린다
const MAX_EXTRAPOLATE_TICKS: f64 = 6.0;
const CAPACITY: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub tick: u32,
    pub position: Vec3,
    pub yaw: f32,
}

#[derive(Debug, Clone, Default)]
pub struct InterpolationBuffer {
    samples: VecDeque<Sample>,
}

impl InterpolationBuffer {
    /// 새 스냅샷 값. 이미 받은 것보다 옛 틱이면 무시한다.
    pub fn push(&mut self, s: Sample) {
        if self.samples.back().is_some_and(|last| s.tick <= last.tick) {
            return;
        }
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
        }
        self.samples.push_back(s);
    }

    pub fn latest(&self) -> Option<&Sample> {
        self.samples.back()
    }

    /// 서버 시각 `tick`(소수)에서의 위치와 방향
    pub fn sample(&mut self, tick: f64) -> Option<(Vec3, f32)> {
        // 기준 시각보다 앞선 샘플 하나만 남기고 정리
        while self.samples.len() > 2 && self.samples[1].tick as f64 <= tick {
            self.samples.pop_front();
        }
        let first = *self.samples.front()?;
        if tick <= first.tick as f64 || self.samples.len() == 1 {
            return Some((first.position, first.yaw));
        }
        let (a, b) = (first, self.samples[1]);
        let span = (b.tick - a.tick) as f64;
        let t = ((tick - a.tick as f64) / span).min(1.0 + MAX_EXTRAPOLATE_TICKS / span);
        let t = t as f32;
        // t > 1 이면 a→b 움직임을 그대로 조금 더 이어 간다 (스냅샷이 늦을 때)
        let position = a.position + (b.position - a.position) * t;
        let yaw = lerp_angle(a.yaw, b.yaw, t.min(1.0));
        Some((position, yaw))
    }
}

/// 서버 시각 추정. 스냅샷의 틱 번호를 기준으로 현재 서버가 몇 틱쯤인지 부드럽게 따라간다.
#[derive(Debug, Clone, Default)]
pub struct ServerClock {
    ticks: Option<f64>,
}

impl ServerClock {
    pub fn advance(&mut self, dt: f32) {
        if let Some(t) = &mut self.ticks {
            *t += dt as f64 * TICK_RATE as f64;
        }
    }

    pub fn on_snapshot(&mut self, tick: u32) {
        let target = tick as f64;
        match &mut self.ticks {
            Some(t) if (target - *t).abs() < 30.0 => *t += (target - *t) * 0.1,
            _ => self.ticks = Some(target),
        }
    }

    /// 다른 플레이어를 그릴 기준 시각
    pub fn render_tick(&self) -> Option<f64> {
        self.ticks.map(|t| t - INTERP_DELAY_TICKS)
    }

    pub fn reset(&mut self) {
        self.ticks = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(tick: u32, x: f32) -> Sample {
        Sample {
            tick,
            position: Vec3::new(x, 0.0, 0.0),
            yaw: 0.0,
        }
    }

    #[test]
    fn interpolates_between_snapshots() {
        let mut b = InterpolationBuffer::default();
        b.push(s(3, 0.0));
        b.push(s(6, 3.0));
        b.push(s(9, 6.0));
        assert!((b.sample(4.5).unwrap().0.x - 1.5).abs() < 1e-5);
        assert!((b.sample(7.0).unwrap().0.x - 4.0).abs() < 1e-5);
    }

    #[test]
    fn ignores_old_and_limits_extrapolation() {
        let mut b = InterpolationBuffer::default();
        b.push(s(3, 0.0));
        b.push(s(6, 3.0));
        b.push(s(5, 100.0)); // 늦게 온 옛 스냅샷
        assert_eq!(b.latest().unwrap().tick, 6);
        // 마지막 스냅샷 뒤 3틱: 계속 같은 속도로
        assert!((b.sample(9.0).unwrap().0.x - 6.0).abs() < 1e-5);
        // 한참 뒤: 최대 6틱까지만 앞질러 간다
        assert!((b.sample(100.0).unwrap().0.x - 9.0).abs() < 1e-5);
    }

    #[test]
    fn before_first_sample_holds_still() {
        let mut b = InterpolationBuffer::default();
        assert!(b.sample(0.0).is_none());
        b.push(s(10, 2.0));
        assert_eq!(b.sample(5.0).unwrap().0.x, 2.0);
        assert_eq!(b.sample(50.0).unwrap().0.x, 2.0);
    }

    #[test]
    fn server_clock_follows_snapshots() {
        let mut c = ServerClock::default();
        assert!(c.render_tick().is_none());
        c.on_snapshot(300);
        assert_eq!(c.render_tick(), Some(300.0 - INTERP_DELAY_TICKS));
        // 1초 동안 매 프레임 진행, 스냅샷은 3틱마다
        for i in 1..=60 {
            c.advance(1.0 / 60.0);
            if i % 3 == 0 {
                c.on_snapshot(300 + i);
            }
        }
        let now = c.render_tick().unwrap() + INTERP_DELAY_TICKS;
        assert!((now - 360.0).abs() < 2.0, "{now}");
        c.on_snapshot(5000); // 크게 어긋나면 바로 맞춘다
        assert_eq!(c.render_tick(), Some(5000.0 - INTERP_DELAY_TICKS));
    }
}
