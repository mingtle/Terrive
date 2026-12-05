//! 프레임 고르게 내기: 화면 주사율을 나눈 일정한 빠르기(144Hz면 144·72·48·36)로 프레임을 낸다.
//!
//! 프레임마다 걸린 시간이 들쭉날쭉하면 (13ms, 21ms, 15ms …) 화면에는 주사 두 번, 세 번씩
//! 번갈아 보여 움직임이 덜컥거린다 (잔렉). 최근 프레임이 대부분 들어가는 가장 짧은 간격을
//! 골라 그 간격마다 다음 프레임을 시작하면, 프레임이 늘 같은 시간만큼 보인다.
//! 간격을 늘리는 것은 바로, 줄이는 것은 여유가 몇 초 이어진 뒤에만 한다 (오락가락하지 않게).

use std::time::{Duration, Instant};

/// 몇 프레임을 보고 간격을 정할지
const WINDOW: usize = 90;
/// 이만큼 여유를 두고 고른다 (프레임 시간의 흔들림)
const MARGIN: f64 = 1.12;
/// 가장 느린 빠르기: 주사 몇 번에 한 번
const MAX_DIVISOR: u32 = 4;
/// 더 빠르게 바꾸기 전에 여유가 이어져야 하는 시간 (초)
const SPEED_UP_AFTER: f64 = 3.0;

pub struct Pacer {
    refresh: f64,
    divisor: u32,
    /// 최근 프레임의 일한 시간 (초, 기다린 시간 빼고)
    busy: Vec<f64>,
    next: usize,
    /// 지금 간격보다 짧은 간격으로도 충분했던 시간
    headroom: f64,
    /// 다음 프레임을 시작할 때
    deadline: Option<Instant>,
    pub enabled: bool,
    /// 프레임 상한 (fps, 0 = 화면 주사율)
    pub cap: u32,
    /// 창이 뒤에 있으면 아주 느리게 그린다 (노트북이 덜 뜨겁게)
    pub background: bool,
}

/// 창이 뒤에 있을 때 빠르기 (fps)
const BACKGROUND_FPS: f64 = 15.0;

impl Pacer {
    pub fn new(refresh_hz: f64) -> Self {
        Self {
            refresh: refresh_hz,
            divisor: 1,
            busy: Vec::with_capacity(WINDOW),
            next: 0,
            headroom: 0.0,
            deadline: None,
            enabled: true,
            cap: 0,
            background: false,
        }
    }

    /// 상한·창 상태가 허락하는 가장 짧은 간격 (주사 몇 번에 한 번)
    fn min_divisor(&self) -> u32 {
        let cap = if self.background {
            BACKGROUND_FPS
        } else if self.cap > 0 {
            self.cap as f64
        } else {
            return 1;
        };
        // 60Hz에 30이면 2, 144Hz에 60이면 3 (상한보다 빨라지지 않게 올림)
        ((self.refresh / cap) - 0.05).ceil().max(1.0) as u32
    }

    /// 간격 (주사 몇 번에 한 번): 프레임 시간으로 고른 것과 상한 중 느린 쪽
    fn effective_divisor(&self) -> u32 {
        self.divisor.max(self.min_divisor())
    }

    fn period(&self) -> f64 {
        self.effective_divisor() as f64 / self.refresh
    }

    /// 화면에 보이는 간격과 거의 같으면 그 간격을 그대로 쓴다 (움직임이 프레임마다 똑같이 나아가게)
    pub fn smooth_dt(&self, dt: f64) -> f64 {
        let p = self.period();
        if self.enabled && self.deadline.is_some() && (dt - p).abs() < p * 0.25 {
            p
        } else {
            dt
        }
    }

    /// 지금 목표 빠르기 (fps)
    pub fn target_fps(&self) -> f64 {
        self.refresh / self.effective_divisor() as f64
    }

    /// 프레임을 시작할 때: 이번 프레임을 화면에 낼 시각 (앞 프레임에서 정확히 한 간격 뒤).
    /// 늦게 시작했으면 지금부터 다시 맞춘다
    pub fn present_time(&mut self, started: Instant) -> Option<Instant> {
        if !self.enabled {
            self.deadline = None;
            return None;
        }
        let period = Duration::from_secs_f64(self.period());
        // 앞 프레임을 낸 때 + 간격. 일할 시간이 거의 없게 늦었으면 시작 시각 + 간격으로
        let planned = self.deadline.map(|d| d + period);
        let at = match planned {
            Some(t) if t > started + period / 3 => t,
            _ => started + period,
        };
        self.deadline = Some(at);
        Some(at)
    }

    /// 프레임을 마친 뒤: `busy`는 시작해서 화면에 낼 준비가 될 때까지 걸린 시간 (초)
    pub fn end_frame(&mut self, busy: f64) {
        if !self.enabled {
            return;
        }
        if self.busy.len() < WINDOW {
            self.busy.push(busy);
        } else {
            self.busy[self.next] = busy;
        }
        self.next = (self.next + 1) % WINDOW;
        self.choose(busy);
    }

    fn choose(&mut self, last: f64) {
        let refresh_period = 1.0 / self.refresh;
        // 상한 때문에 기다린 프레임도 '느린 프레임'으로 보지 않게 busy만 본다
        // 최근 프레임의 90%가 들어가는 가장 짧은 간격
        let mut sorted = self.busy.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let p90 = sorted[(sorted.len() * 9 / 10).min(sorted.len() - 1)];
        let need = ((p90 * MARGIN) / refresh_period)
            .ceil()
            .clamp(1.0, MAX_DIVISOR as f64) as u32;
        if need > self.divisor {
            self.divisor = need;
            self.headroom = 0.0;
        } else if need < self.divisor {
            self.headroom += last.max(self.period());
            if self.headroom > SPEED_UP_AFTER {
                self.divisor -= 1;
                self.headroom = 0.0;
            }
        } else {
            self.headroom = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(p: &mut Pacer, busy: f64, n: usize) {
        for _ in 0..n {
            p.busy.push(busy);
            if p.busy.len() > WINDOW {
                p.busy.remove(0);
            }
            p.choose(busy);
        }
    }

    #[test]
    fn slows_to_a_divisor_that_fits_and_speeds_up_slowly() {
        let mut p = Pacer::new(144.0);
        feed(&mut p, 0.005, 30);
        assert_eq!(p.divisor, 1);
        // 18ms 프레임: 144Hz 주사 세 번(20.8ms)
        feed(&mut p, 0.018, 120);
        assert_eq!(p.divisor, 3);
        // 다시 가벼워져도 바로 빨라지지 않는다
        feed(&mut p, 0.005, 60);
        assert_eq!(p.divisor, 3);
        feed(&mut p, 0.005, 2000);
        assert_eq!(p.divisor, 1);
    }

    #[test]
    fn caps_and_background_slow_down() {
        let mut p = Pacer::new(144.0);
        assert_eq!(p.target_fps(), 144.0);
        p.cap = 60;
        assert_eq!(p.target_fps(), 48.0, "144Hz에서 60 상한: 주사 3번에 한 번");
        let mut p = Pacer::new(60.0);
        p.cap = 30;
        assert_eq!(p.target_fps(), 30.0);
        p.cap = 60;
        assert_eq!(p.target_fps(), 60.0);
        p.background = true;
        assert_eq!(p.target_fps(), 15.0);
    }
}
