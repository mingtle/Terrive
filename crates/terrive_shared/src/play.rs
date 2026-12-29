//! 놀이 규칙: 낚시(연못), 공차기(운동장), 저녁 광장 축제.
//! 서버가 판정하고, 클라이언트는 같은 값으로 화면을 그린다.

use terrive_math::Vec3;

use crate::items::{self, ItemId};
use crate::map::{OUTDOOR, Rect, ZoneId, horizontal_distance};
use crate::season::Season;

// ───────── 낚시 ─────────

/// 연못 (마을 동남쪽)
pub const POND_CENTER: Vec3 = Vec3::new(36.0, 0.0, 22.0);
pub const POND_RADIUS: f32 = 6.0;
/// 연못 가장자리에서 이 거리 안이면 낚시할 수 있다
pub const FISH_REACH: f32 = 2.2;
/// 낚싯대를 던진 뒤 물고기가 무는 데 걸리는 시간 (초)
pub const BITE_MIN_SECS: f32 = 3.0;
pub const BITE_MAX_SECS: f32 = 8.0;
/// 물고기가 문 뒤 이 시간 안에 당겨야 잡는다 (초)
pub const BITE_WINDOW_SECS: f32 = 1.5;

/// 연못가에 서 있는지
pub fn near_pond(zone: ZoneId, position: Vec3) -> bool {
    zone == OUTDOOR && horizontal_distance(position, POND_CENTER) <= POND_RADIUS + FISH_REACH
}

pub struct FishDef {
    pub item: ItemId,
    /// 잡힐 확률의 몫 (클수록 흔하다)
    pub weight: u32,
    /// 크기 범위 (cm)
    pub min_cm: u16,
    pub max_cm: u16,
}

pub const FISH: [FishDef; 5] = [
    FishDef {
        item: items::MINNOW,
        weight: 40,
        min_cm: 3,
        max_cm: 7,
    },
    FishDef {
        item: items::CRUCIAN,
        weight: 30,
        min_cm: 12,
        max_cm: 30,
    },
    FishDef {
        item: items::CARP,
        weight: 18,
        min_cm: 30,
        max_cm: 70,
    },
    FishDef {
        item: items::TROUT,
        weight: 10,
        min_cm: 25,
        max_cm: 55,
    },
    FishDef {
        item: items::GOLDEN_CARP,
        weight: 2,
        min_cm: 40,
        max_cm: 90,
    },
];

/// 계절마다 하나씩 더 잡히는 물고기 (봄, 여름, 가을, 겨울)
pub const SEASON_FISH: [FishDef; 4] = [
    FishDef {
        item: items::BLOSSOM_FISH,
        weight: 18,
        min_cm: 10,
        max_cm: 24,
    },
    FishDef {
        item: items::SWEETFISH,
        weight: 18,
        min_cm: 12,
        max_cm: 28,
    },
    FishDef {
        item: items::SALMON,
        weight: 12,
        min_cm: 45,
        max_cm: 95,
    },
    FishDef {
        item: items::SMELT,
        weight: 22,
        min_cm: 6,
        max_cm: 14,
    },
];

/// 0~1 사이 값 두 개로 잡히는 물고기와 크기를 정한다
pub fn roll_fish(season: Season, kind: f32, size: f32) -> (&'static FishDef, u16) {
    let here = || {
        FISH.iter()
            .chain(std::iter::once(&SEASON_FISH[season as usize]))
    };
    let total: u32 = here().map(|f| f.weight).sum();
    let mut pick = (kind.clamp(0.0, 0.9999) * total as f32) as u32;
    let fish = here()
        .find(|f| {
            if pick < f.weight {
                true
            } else {
                pick -= f.weight;
                false
            }
        })
        .unwrap_or(&FISH[0]);
    let cm = fish.min_cm as f32 + (fish.max_cm - fish.min_cm) as f32 * size.clamp(0.0, 1.0);
    (fish, cm.round() as u16)
}

// ───────── 공차기 ─────────

/// 운동장 (마을 서남쪽). 공은 이 안에서만 움직이고, 양 끝 골대에 들어가면 골.
pub const FIELD: Rect = Rect {
    min_x: -46.0,
    min_z: 14.0,
    max_x: -26.0,
    max_z: 26.0,
};
/// 골대 입구 폭 (m)
pub const GOAL_WIDTH: f32 = 4.0;
pub const BALL_RADIUS: f32 = 0.35;
/// 사람이 이 거리 안에 닿으면 공을 찬다
const KICK_REACH: f32 = BALL_RADIUS + 0.45;
/// 굴러가는 공이 1초에 잃는 속도 비율
const FRICTION: f32 = 0.9;
const MAX_BALL_SPEED: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ball {
    pub position: Vec3,
    pub velocity: Vec3,
}

impl Default for Ball {
    fn default() -> Self {
        Self {
            position: FIELD.center() + Vec3::Y * BALL_RADIUS,
            velocity: Vec3::ZERO,
        }
    }
}

/// 골이 들어간 쪽
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    /// 서쪽(왼쪽) 골대에 들어감 → 동쪽 팀 점수
    West,
    East,
}

/// 공을 한 틱 움직인다. `players`: 운동장 근처 사람들의 (위치, 이동 속도).
pub fn ball_step(ball: &mut Ball, players: &[(Vec3, f32, f32)], dt: f32) -> Option<Goal> {
    // 차기: 닿은 사람 반대쪽으로 튕겨 나간다. 달려와서 차면 더 세다.
    for &(p, speed, yaw) in players {
        let mut away = ball.position - p;
        away.y = 0.0;
        let d = away.length();
        if d > KICK_REACH {
            continue;
        }
        let dir = if d > 1e-3 {
            away * (1.0 / d)
        } else {
            Vec3::new(yaw.sin(), 0.0, yaw.cos())
        };
        let facing = Vec3::new(yaw.sin(), 0.0, yaw.cos());
        // 바라보는 방향으로 살짝 꺾는다
        let dir = (dir * 0.6 + facing * 0.4).normalize();
        let kick = 2.5 + speed * 1.5;
        let along = ball.velocity.dot(dir);
        if along < kick {
            ball.velocity += dir * (kick - along);
        }
        // 사람 몸 밖으로 밀어 낸다
        ball.position = Vec3::new(p.x, ball.position.y, p.z) + dir * KICK_REACH;
    }
    let speed = ball.velocity.length();
    if speed > MAX_BALL_SPEED {
        ball.velocity = ball.velocity * (MAX_BALL_SPEED / speed);
    }
    ball.position += ball.velocity * dt;
    ball.velocity = ball.velocity * (1.0 - FRICTION * dt).max(0.0);
    if ball.velocity.length() < 0.05 {
        ball.velocity = Vec3::ZERO;
    }
    ball.position.y = BALL_RADIUS;

    // 벽: 골대 입구가 아니면 튕긴다
    let mid_z = (FIELD.min_z + FIELD.max_z) / 2.0;
    let in_mouth = (ball.position.z - mid_z).abs() < GOAL_WIDTH / 2.0;
    let r = BALL_RADIUS;
    if ball.position.x < FIELD.min_x + r {
        if in_mouth {
            *ball = Ball::default();
            return Some(Goal::West);
        }
        ball.position.x = FIELD.min_x + r;
        ball.velocity.x = ball.velocity.x.abs() * 0.7;
    }
    if ball.position.x > FIELD.max_x - r {
        if in_mouth {
            *ball = Ball::default();
            return Some(Goal::East);
        }
        ball.position.x = FIELD.max_x - r;
        ball.velocity.x = -ball.velocity.x.abs() * 0.7;
    }
    if ball.position.z < FIELD.min_z + r {
        ball.position.z = FIELD.min_z + r;
        ball.velocity.z = ball.velocity.z.abs() * 0.7;
    }
    if ball.position.z > FIELD.max_z - r {
        ball.position.z = FIELD.max_z - r;
        ball.velocity.z = -ball.velocity.z.abs() * 0.7;
    }
    None
}

// ───────── 저녁 광장 축제 ─────────

/// 매일 이 시간 동안 광장에서 축제가 열린다
pub const FESTIVAL_START_HOUR: f64 = 19.0;
pub const FESTIVAL_END_HOUR: f64 = 21.0;
/// 광장 (마을 한가운데 교차로)
pub const PLAZA_CENTER: Vec3 = Vec3::ZERO;
pub const PLAZA_RADIUS: f32 = 10.0;
/// 축제 중 광장에서 춤추면 게임 시간 10분마다 받는 코인과 하루 최대
pub const FESTIVAL_PAY: i64 = 5;
pub const FESTIVAL_PAY_STEP_MINUTES: u16 = 10;
pub const FESTIVAL_MAX_PER_DAY: i64 = 60;
/// 다른 사람과 이만큼 가까이에서 함께 춤추면 두 배 (하루 최대도 두 배)
pub const DANCE_TOGETHER: f32 = 6.0;
/// 둘 이상이 운동장에 있을 때 골이 나면 모두가 받는 코인과 하루 최대
pub const GOAL_PAY: i64 = 15;
pub const GOAL_MAX_PER_DAY: i64 = 150;

pub fn festival_on(hour: f64) -> bool {
    (FESTIVAL_START_HOUR..FESTIVAL_END_HOUR).contains(&hour)
}

pub fn in_plaza(zone: ZoneId, position: Vec3) -> bool {
    zone == OUTDOOR && horizontal_distance(position, PLAZA_CENTER) <= PLAZA_RADIUS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fish_rolls_cover_the_table() {
        assert_eq!(roll_fish(Season::Spring, 0.0, 0.0).0.item, items::MINNOW);
        for season in Season::ALL {
            // 끝값은 그 계절의 물고기
            let (fish, cm) = roll_fish(season, 0.9999, 1.0);
            assert_eq!(fish.item, season.fish());
            assert_eq!(cm, fish.max_cm);
            // 늘 잡히는 물고기는 어느 계절에나 모두 나온다
            for f in &FISH {
                assert!(
                    (0..1000).any(|i| roll_fish(season, i as f32 / 1000.0, 0.5).0.item == f.item)
                );
            }
        }
        for f in &FISH {
            assert!(items::item(f.item).is_some());
        }
    }

    #[test]
    fn pond_is_clear_of_roads_and_field() {
        assert!(!near_pond(OUTDOOR, Vec3::ZERO));
        assert!(near_pond(
            OUTDOOR,
            POND_CENTER + Vec3::X * (POND_RADIUS + 1.0)
        ));
        assert!(!near_pond(1, POND_CENTER + Vec3::X * (POND_RADIUS + 1.0)));
    }

    #[test]
    fn ball_is_kicked_rolls_and_stops() {
        let mut ball = Ball::default();
        let start = ball.position;
        // 공 바로 서쪽에서 동쪽을 보고 달려온다
        let kicker = (start - Vec3::X * 0.5, 6.0, std::f32::consts::FRAC_PI_2);
        ball_step(&mut ball, &[kicker], 1.0 / 30.0);
        assert!(ball.velocity.x > 5.0, "{:?}", ball.velocity);
        for _ in 0..30 * 20 {
            ball_step(&mut ball, &[], 1.0 / 30.0);
        }
        assert_eq!(ball.velocity, Vec3::ZERO);
        assert!(FIELD.contains(ball.position.x, ball.position.z));
    }

    #[test]
    fn rolling_into_the_goal_scores_and_resets() {
        let mid_z = (FIELD.min_z + FIELD.max_z) / 2.0;
        let mut ball = Ball {
            position: Vec3::new(FIELD.max_x - 1.0, BALL_RADIUS, mid_z),
            velocity: Vec3::new(10.0, 0.0, 0.0),
        };
        let mut goal = None;
        for _ in 0..30 {
            goal = goal.or(ball_step(&mut ball, &[], 1.0 / 30.0));
        }
        assert_eq!(goal, Some(Goal::East));
        // 골대 밖 벽에 맞으면 튕긴다
        let mut ball = Ball {
            position: Vec3::new(FIELD.max_x - 1.0, BALL_RADIUS, FIELD.min_z + 1.0),
            velocity: Vec3::new(10.0, 0.0, 0.0),
        };
        for _ in 0..10 {
            assert_eq!(ball_step(&mut ball, &[], 1.0 / 30.0), None);
        }
        assert!(ball.velocity.x < 0.0);
    }

    #[test]
    fn festival_hours() {
        assert!(!festival_on(18.9));
        assert!(festival_on(19.0));
        assert!(festival_on(20.99));
        assert!(!festival_on(21.0));
    }
}
