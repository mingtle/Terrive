//! 매일 들어올 이유: 오늘의 할 일 세 가지(현실 하루마다, 모두에게 같다), 연속 참여, 도감.

use crate::items::{self, ItemId};

/// 할 일의 종류
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Task {
    Fish,
    Work,
    Water,
    Harvest,
    Talk,
    Favour,
    Race,
    Dance,
    Decorate,
    Beach,
    Lake,
    Coffee,
}

impl Task {
    pub const ALL: [Task; 12] = [
        Task::Fish,
        Task::Work,
        Task::Water,
        Task::Harvest,
        Task::Talk,
        Task::Favour,
        Task::Race,
        Task::Dance,
        Task::Decorate,
        Task::Beach,
        Task::Lake,
        Task::Coffee,
    ];

    /// 채워야 하는 수
    pub fn goal(self) -> u16 {
        match self {
            Task::Fish => 3,
            Task::Work => 2,
            Task::Water => 2,
            Task::Talk => 3,
            Task::Dance => 3,
            _ => 1,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Task::Fish => "물고기 세 마리 낚기",
            Task::Work => "회사에서 두 시간 일하기",
            Task::Water => "화분에 물 두 번 주기 (이웃집도 좋아요)",
            Task::Harvest => "텃밭에서 거두기",
            Task::Talk => "주민 세 명과 이야기하기",
            Task::Favour => "주민의 부탁 들어주기",
            Task::Race => "달리기 경주 완주하기",
            Task::Dance => "저녁 축제에서 춤추기",
            Task::Decorate => "집에 가구 놓기",
            Task::Beach => "해변까지 산책하기",
            Task::Lake => "호수 공원까지 산책하기",
            Task::Coffee => "커피 한 잔 마시기",
        }
    }
}

pub const TASKS_PER_DAY: usize = 3;
pub const TASK_REWARD: i64 = 80;
pub const ALL_REWARD: i64 = 150;
/// 연속으로 다 채운 날마다 더해지는 보너스와 최대
pub const STREAK_STEP: i64 = 30;
pub const STREAK_MAX: u16 = 7;

/// 현실 날짜 번호 (한국 시간 자정에 바뀐다)
pub fn real_day(unix_seconds: u64) -> u32 {
    ((unix_seconds + 9 * 3600) / 86_400) as u32
}

/// 그날의 할 일
pub fn tasks_of(day: u32) -> [Task; TASKS_PER_DAY] {
    let mut rng = terrive_core::Rng::new(0x6461_696C_7900 ^ day as u64);
    let mut left = Task::ALL.to_vec();
    std::array::from_fn(|_| left.swap_remove(rng.index(left.len())))
}

/// 한 사람의 오늘 진행
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Daily {
    pub day: u32,
    pub progress: [u16; TASKS_PER_DAY],
    /// 연속으로 다 채운 날 수와, 마지막으로 다 채운 날
    pub streak: u16,
    pub last_full: u32,
}

/// 진행을 더한 결과
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gained {
    pub changed: bool,
    /// 이번에 채운 할 일
    pub finished: Option<Task>,
    /// 셋을 다 채웠다
    pub all: bool,
    pub coins: i64,
}

impl Daily {
    /// 날이 바뀌었으면 새로 시작한다
    pub fn roll(&mut self, today: u32) -> bool {
        if self.day == today {
            return false;
        }
        if self.last_full + 1 < today {
            self.streak = 0;
        }
        self.day = today;
        self.progress = [0; TASKS_PER_DAY];
        true
    }

    pub fn done(&self, i: usize) -> bool {
        tasks_of(self.day)
            .get(i)
            .is_some_and(|t| self.progress[i] >= t.goal())
    }

    pub fn advance(&mut self, today: u32, task: Task, by: u16) -> Gained {
        let mut out = Gained {
            changed: self.roll(today),
            ..Default::default()
        };
        let tasks = tasks_of(self.day);
        let Some(i) = tasks.iter().position(|t| *t == task) else {
            return out;
        };
        if self.done(i) {
            return out;
        }
        self.progress[i] = (self.progress[i] + by).min(task.goal());
        out.changed = true;
        if self.done(i) {
            out.finished = Some(task);
            out.coins = TASK_REWARD;
            if (0..TASKS_PER_DAY).all(|i| self.done(i)) {
                out.all = true;
                self.streak = (self.streak + 1).min(STREAK_MAX);
                self.last_full = today;
                out.coins += ALL_REWARD + STREAK_STEP * (self.streak as i64 - 1);
            }
        }
        out
    }
}

// ───────── 도감 ─────────

/// 도감에 오르는 물건 (물고기 아홉, 작물 넷)
pub const COLLECTION: [ItemId; 13] = [
    items::MINNOW,
    items::CRUCIAN,
    items::CARP,
    items::TROUT,
    items::GOLDEN_CARP,
    items::BLOSSOM_FISH,
    items::SWEETFISH,
    items::SALMON,
    items::SMELT,
    items::LETTUCE,
    items::TOMATO,
    items::STRAWBERRY,
    items::SUNFLOWER,
];

/// (모은 종류 수, 상금)
pub const MILESTONES: [(usize, i64); 4] = [(3, 150), (6, 300), (10, 600), (13, 1500)];

/// 모은 수. 자리는 COLLECTION 순서
pub type Collection = [u16; COLLECTION.len()];

/// 도감에 더한다: (처음 얻은 종류인지, 받은 상금)
pub fn collect(c: &mut Collection, item: ItemId, n: u16) -> (bool, i64) {
    let Some(i) = COLLECTION.iter().position(|x| *x == item) else {
        return (false, 0);
    };
    let first = c[i] == 0 && n > 0;
    c[i] = c[i].saturating_add(n);
    let kinds = c.iter().filter(|n| **n > 0).count();
    let prize = MILESTONES
        .iter()
        .filter(|(need, _)| first && *need == kinds)
        .map(|m| m.1)
        .sum();
    (first, prize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasks_are_different_and_finish_once() {
        for day in 0..400 {
            let t = tasks_of(day);
            assert!(t[0] != t[1] && t[1] != t[2] && t[0] != t[2]);
        }
        let mut d = Daily::default();
        let t = tasks_of(100);
        let mut coins = 0;
        for task in t {
            let g = d.advance(100, task, task.goal());
            assert_eq!(g.finished, Some(task));
            coins += g.coins;
            assert_eq!(d.advance(100, task, 5).coins, 0, "두 번 받지 않는다");
        }
        assert_eq!(coins, TASK_REWARD * 3 + ALL_REWARD);
        assert_eq!(d.streak, 1);
        // 다음 날도 다 하면 연속, 하루 거르면 처음부터
        for task in tasks_of(101) {
            d.advance(101, task, task.goal());
        }
        assert_eq!(d.streak, 2);
        d.roll(103);
        assert_eq!(d.streak, 0);
    }

    #[test]
    fn collection_pays_each_milestone_once() {
        let mut c = Collection::default();
        let total: i64 = COLLECTION
            .iter()
            .chain(&COLLECTION)
            .map(|i| collect(&mut c, *i, 1).1)
            .sum();
        assert_eq!(total, MILESTONES.iter().map(|m| m.1).sum::<i64>());
        assert_eq!(collect(&mut c, items::COFFEE, 1), (false, 0));
    }

    #[test]
    fn day_changes_at_korean_midnight() {
        assert_eq!(real_day(15 * 3600 - 1) + 1, real_day(15 * 3600));
    }
}
