//! 고정 간격 시뮬레이션: 프레임 속도와 무관하게 같은 간격으로 월드를 진행한다.

#[derive(Debug, Clone)]
pub struct FixedTimestep {
    step: f64,
    accumulator: f64,
}

impl FixedTimestep {
    pub fn from_rate(ticks_per_second: u32) -> Self {
        Self {
            step: 1.0 / ticks_per_second as f64,
            accumulator: 0.0,
        }
    }

    pub fn step(&self) -> f64 {
        self.step
    }

    /// 경과 시간을 누적하고, 이번에 실행해야 할 틱 수를 돌려준다.
    pub fn accumulate(&mut self, dt: f64) -> u32 {
        self.accumulator += dt;
        let ticks = (self.accumulator / self.step).floor();
        self.accumulator -= ticks * self.step;
        ticks as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_ticks() {
        let mut t = FixedTimestep::from_rate(20);
        assert_eq!(t.accumulate(0.12), 2);
        assert_eq!(t.accumulate(0.03), 1);
    }
}
