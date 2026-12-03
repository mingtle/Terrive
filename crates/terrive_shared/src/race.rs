//! 달리기 경주: 출발 깃발에서 시작해 마을 네 끝의 깃발을 순서대로 지나 돌아온다.
//! 서버가 순서와 시간을 판정하고, 가장 빠른 기록을 저장한다.

use terrive_math::Vec3;

use crate::map::{OUTDOOR, ZoneId, horizontal_distance};

/// 출발·도착 깃발 (광장 동남쪽 풀밭)
pub const START: Vec3 = Vec3::new(5.0, 0.0, 5.0);
/// 지나야 하는 깃발 (순서대로): 북쪽 길 끝, 동쪽 길 끝, 회사 앞, 서쪽 길 끝
pub const CHECKPOINTS: [Vec3; 4] = [
    Vec3::new(0.0, 0.0, 36.0),
    Vec3::new(42.0, 0.0, 0.0),
    Vec3::new(0.0, 0.0, -20.0),
    Vec3::new(-42.0, 0.0, 0.0),
];
/// 깃발 둘레 이 안에 들어오면 지난 것으로 친다
pub const CHECKPOINT_RADIUS: f32 = 3.0;
/// 출발 깃발 앞에서 F로 시작할 수 있는 거리
pub const START_REACH: f32 = 2.5;
/// 이 시간이 지나도 못 들어오면 경주를 그만둔 것으로 본다 (초)
pub const TIME_LIMIT_SECS: u32 = 300;
/// 순위표에 보이는 사람 수
pub const LEADERBOARD: usize = 5;

pub fn near_start(zone: ZoneId, position: Vec3) -> bool {
    zone == OUTDOOR && horizontal_distance(position, START) <= START_REACH
}

/// `next`번째 목표 (CHECKPOINTS 다음은 출발 깃발로 돌아오기)
pub fn target(next: usize) -> Vec3 {
    CHECKPOINTS.get(next).copied().unwrap_or(START)
}

pub fn reached(next: usize, position: Vec3) -> bool {
    horizontal_distance(target(next), position) <= CHECKPOINT_RADIUS
}

/// 기록을 "1:02.35" 꼴로
pub fn format_time(ms: u32) -> String {
    let (m, s, cs) = (ms / 60_000, (ms / 1000) % 60, (ms % 1000) / 10);
    format!("{m}:{s:02}.{cs:02}")
}

/// 순위표에 기록을 넣는다 (사람마다 가장 빠른 것 하나, 빠른 순)
pub fn insert_record(board: &mut Vec<(u64, String, u32)>, account: u64, name: &str, ms: u32) {
    match board.iter_mut().find(|(a, _, _)| *a == account) {
        Some(entry) if ms < entry.2 => {
            entry.1 = name.to_string();
            entry.2 = ms;
        }
        Some(_) => return,
        None => board.push((account, name.to_string(), ms)),
    }
    board.sort_by_key(|(_, _, ms)| *ms);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_is_walkable() {
        let map = crate::map::WorldMap::build();
        let zone = map.zone(OUTDOOR).unwrap();
        for p in CHECKPOINTS.iter().chain([&START]) {
            assert!(p.x.abs() < zone.half_x - 2.0 && p.z.abs() < zone.half_z - 2.0);
            assert!(
                !zone.boxes.iter().any(|b| b.grow(1.0).contains(p.x, p.z)),
                "깃발이 건물·가판대에 막혀 있음: {p:?}"
            );
            assert!(
                !zone
                    .circles
                    .iter()
                    .any(|(c, r)| horizontal_distance(*c, *p) < r + 0.8),
                "깃발이 나무·연못에 막혀 있음: {p:?}"
            );
        }
        assert!(near_start(OUTDOOR, START));
        assert!(reached(0, CHECKPOINTS[0] + Vec3::X * 2.0));
        assert_eq!(target(CHECKPOINTS.len()), START);
    }

    #[test]
    fn leaderboard_keeps_best_per_person() {
        let mut board = Vec::new();
        insert_record(&mut board, 1, "민트", 70_000);
        insert_record(&mut board, 2, "하늘", 65_000);
        insert_record(&mut board, 1, "민트", 80_000);
        assert_eq!(board[1].2, 70_000, "느린 기록은 바꾸지 않는다");
        insert_record(&mut board, 1, "민트", 60_000);
        assert_eq!(board[0], (1, "민트".to_string(), 60_000));
        assert_eq!(format_time(62_345), "1:02.34");
    }
}
