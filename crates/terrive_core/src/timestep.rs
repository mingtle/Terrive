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

    /// 다음 틱까지 얼마나 왔는지 (0.0 ~ 1.0). 틱 사이를 이어 그릴 때 쓴다.
    pub fn alpha(&self) -> f64 {
        (self.accumulator / self.step).clamp(0.0, 1.0)
    }

    /// 경과 시간을 누적하고, 이번에 실행해야 할 틱 수를 돌려준다.
    pub fn accumulate(&mut self, dt: f64) -> u32 {
        self.accumulator += dt;
        // 부동소수 오차(예: 0.02 + 0.03 = 0.0499999…) 때문에 경계에서 틱을 놓치지 않도록 여유를 둔다.
        let ticks = ((self.accumulator + EPSILON) / self.step).floor();
        self.accumulator = (self.accumulator - ticks * self.step).max(0.0);
        ticks as u32
    }
}

const EPSILON: f64 = 1e-9;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_ticks() {
        let mut t = FixedTimestep::from_rate(20);
        assert_eq!(t.accumulate(0.12), 2);
        assert_eq!(t.accumulate(0.03), 1);
    }

    #[test]
    fn no_drift_over_long_run() {
        // 60fps로 10분 = 정확히 12000틱이어야 한다
        let mut t = FixedTimestep::from_rate(20);
        let total: u32 = (0..36_000).map(|_| t.accumulate(1.0 / 60.0)).sum();
        assert_eq!(total, 12_000);
    }
}
