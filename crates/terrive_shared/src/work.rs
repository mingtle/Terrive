//! 일: 출근·퇴근 기록, 근무 시간, 시급. 서버가 판정하고, 클라이언트는 화면에 보여 줄 때 같은 규칙을 쓴다.
//!
//! - 회사(사무실 구역)에 들어가면 출근, 나가면 퇴근으로 기록한다. 06시부터 출근할 수 있다.
//! - 근무 시간(09~18시)에 책상 의자나 회의 의자에 앉아 있으면 일한 것으로 센다.
//! - 일한 게임 시간 10분마다 시급을 나눠 바로 지급한다.

/// 근무 시간 시작·끝 (게임 시각)
pub const WORK_START_HOUR: f64 = 9.0;
pub const WORK_END_HOUR: f64 = 18.0;
/// 이 시각부터 출근 기록을 남긴다
pub const CLOCK_IN_FROM_HOUR: f64 = 6.0;
/// 게임 시간 1시간 일한 값
pub const WAGE_PER_HOUR: i64 = 60;
/// 이 게임 시간(분)마다 나눠서 지급한다
pub const PAY_STEP_MINUTES: u32 = 10;

pub fn is_work_hour(hour: f64) -> bool {
    (WORK_START_HOUR..WORK_END_HOUR).contains(&hour)
}

/// 하루 근무 기록
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorkDay {
    pub day: u64,
    /// 출근 시각 (자정부터 분)
    pub clock_in: Option<u16>,
    /// 마지막 퇴근 시각 (다시 들어오면 지운다)
    pub clock_out: Option<u16>,
    /// 일한 게임 시간 (초)
    pub worked_seconds: u32,
    /// 오늘 받은 돈
    pub earned: i64,
}

impl WorkDay {
    pub fn new(day: u64) -> Self {
        Self {
            day,
            ..Default::default()
        }
    }

    /// 근무 시작 시각보다 늦게 출근했는지
    pub fn late(&self) -> bool {
        self.clock_in
            .is_some_and(|m| m as f64 > WORK_START_HOUR * 60.0)
    }

    /// 일한 시간을 더하고, 이번에 지급할 돈을 돌려준다 (지급 단위를 넘을 때마다)
    pub fn add_work(&mut self, game_seconds: f64) -> i64 {
        let step = PAY_STEP_MINUTES * 60;
        let before = self.worked_seconds / step;
        self.worked_seconds = self
            .worked_seconds
            .saturating_add(game_seconds.max(0.0).round() as u32);
        let after = self.worked_seconds / step;
        let pay = (after - before) as i64 * WAGE_PER_HOUR * PAY_STEP_MINUTES as i64 / 60;
        self.earned += pay;
        pay
    }
}

/// 자정부터 분 → "9:05"
pub fn format_clock(minutes: u16) -> String {
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

/// 초 → "2시간 10분" / "40분"
pub fn format_duration(seconds: u32) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}분"),
        (h, 0) => format!("{h}시간"),
        (h, m) => format!("{h}시간 {m}분"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_hours() {
        assert!(!is_work_hour(8.99));
        assert!(is_work_hour(9.0));
        assert!(is_work_hour(17.99));
        assert!(!is_work_hour(18.0));
    }

    #[test]
    fn pay_comes_every_step() {
        let mut d = WorkDay::new(3);
        // 게임 시간 1초씩 (60틱 = 현실 1초 = 게임 1분)
        let mut paid = 0;
        for _ in 0..(9 * 60) {
            paid += d.add_work(1.0);
        }
        assert_eq!(paid, 0, "아직 10분이 안 됨");
        paid += d.add_work(60.0);
        assert_eq!(paid, 10, "10분 = 시급 60의 1/6");
        paid += d.add_work(50.0 * 60.0);
        assert_eq!(paid, WAGE_PER_HOUR, "1시간 = 시급");
        assert_eq!(d.earned, WAGE_PER_HOUR);
        assert_eq!(d.add_work(-5.0), 0);
    }

    #[test]
    fn lateness_and_formatting() {
        let mut d = WorkDay::new(0);
        assert!(!d.late());
        d.clock_in = Some(8 * 60 + 55);
        assert!(!d.late());
        d.clock_in = Some(9 * 60 + 1);
        assert!(d.late());
        assert_eq!(format_clock(9 * 60 + 5), "9:05");
        assert_eq!(format_duration(130 * 60), "2시간 10분");
        assert_eq!(format_duration(40 * 60 + 59), "40분");
        assert_eq!(format_duration(3 * 3600), "3시간");
    }
}
