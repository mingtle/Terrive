//! 집 꾸미기: 가구를 놓는 자리 계산과 놓인 가구 기록.

use std::f32::consts::FRAC_PI_2;

use terrive_math::Vec3;

use crate::items::{self, ItemId, Placeable};
use crate::map::{FurnitureKind, HOME_HALF_X, HOME_HALF_Z, Rect};

/// 문 앞(나가는 곳, 들어와 서는 곳)은 이만큼 비워 둔다 (가구로 막혀 갇히지 않게)
const DOORWAY_CLEAR: f32 = 0.6;

/// 한 집에 놓을 수 있는 가구 수
pub const MAX_DECOR: usize = 40;
/// 이 거리 안의 가구만 집어넣을 수 있다
pub const PICKUP_REACH: f32 = 2.5;
/// 가구를 놓는 칸 간격 (m)
const GRID: f32 = 0.25;
/// 캐릭터 앞 이만큼 떨어진 곳에 놓는다
const PLACE_AHEAD: f32 = 1.4;

/// 집에 놓인 가구 하나 (HOME 틀 좌표)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecorPiece {
    /// 그 집 안에서의 번호
    pub id: u32,
    pub item: ItemId,
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
}

impl DecorPiece {
    pub fn position(&self) -> Vec3 {
        Vec3::new(self.x, 0.0, self.z)
    }
}

/// 캐릭터 위치·방향에서 가구를 놓을 자리: 앞쪽, 칸에 맞춰, 방향은 90도 단위, 벽 안쪽으로
pub fn placement(position: Vec3, yaw: f32, shape: &Placeable) -> (f32, f32, f32) {
    let quarter = (yaw / FRAC_PI_2).round();
    let snapped_yaw = quarter * FRAC_PI_2;
    let (mut x, mut z) = (
        position.x + yaw.sin() * PLACE_AHEAD,
        position.z + yaw.cos() * PLACE_AHEAD,
    );
    x = (x / GRID).round() * GRID;
    z = (z / GRID).round() * GRID;
    // 옆으로 돌리면 가로·세로가 바뀐다
    let (w, d) = if (quarter as i32).rem_euclid(2) == 1 {
        (shape.depth, shape.width)
    } else {
        (shape.width, shape.depth)
    };
    let lx = (HOME_HALF_X - w / 2.0).max(0.0);
    let lz = (HOME_HALF_Z - d / 2.0).max(0.0);
    (x.clamp(-lx, lx), z.clamp(-lz, lz), snapped_yaw)
}

/// 바닥에서 가구가 차지하는 사각형 (90도 단위로 돌린 것을 반영)
pub fn footprint(x: f32, z: f32, yaw: f32, shape: &Placeable) -> Rect {
    let quarter = (yaw / FRAC_PI_2).round() as i32;
    let (w, d) = if quarter.rem_euclid(2) == 1 {
        (shape.depth, shape.width)
    } else {
        (shape.width, shape.depth)
    };
    Rect::centered(x, z, w, d)
}

/// 몸이 부딪히는 가구들의 사각형 (러그처럼 밟고 지나가는 것은 빼고)
pub fn decor_boxes(pieces: &[DecorPiece]) -> Vec<Rect> {
    pieces
        .iter()
        .filter_map(|p| {
            let shape = items::item(p.item)?.furniture?;
            (shape.kind != FurnitureKind::Rug).then(|| footprint(p.x, p.z, p.yaw, &shape))
        })
        .collect()
}

/// 이 자리에 놓으면 문 앞을 막는지 (`spots`: 나가는 곳, 들어와 서는 곳)
pub fn blocks_doorway(x: f32, z: f32, yaw: f32, shape: &Placeable, spots: &[Vec3]) -> bool {
    shape.kind != FurnitureKind::Rug
        && spots.iter().any(|s| {
            footprint(x, z, yaw, shape)
                .grow(DOORWAY_CLEAR)
                .contains(s.x, s.z)
        })
}

/// 비어 있는 가장 작은 번호
pub fn next_id(pieces: &[DecorPiece]) -> u32 {
    (1..)
        .find(|id| pieces.iter().all(|p| p.id != *id))
        .unwrap_or(1)
}

/// 집 꾸미기 점수: 가구 하나에 10점, 다른 종류마다 25점 더
pub fn score(pieces: &[DecorPiece]) -> u32 {
    let mut kinds: Vec<ItemId> = pieces.iter().map(|p| p.item).collect();
    kinds.sort_unstable();
    kinds.dedup();
    pieces.len() as u32 * 10 + kinds.len() as u32 * 25
}

/// 점수에 따른 이름
pub fn grade(score: u32) -> &'static str {
    match score {
        0 => "빈 집",
        1..=99 => "이사 온 집",
        100..=199 => "아늑한 집",
        200..=349 => "멋진 집",
        _ => "마을의 자랑",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::FurnitureKind;

    const SOFA: Placeable = Placeable {
        kind: FurnitureKind::Sofa,
        width: 2.2,
        depth: 0.9,
    };

    #[test]
    fn variety_scores_more_than_many_of_one() {
        let piece = |id, item| DecorPiece {
            id,
            item,
            x: 0.0,
            z: 0.0,
            yaw: 0.0,
        };
        let same: Vec<_> = (0..4).map(|i| piece(i, items::CHAIR)).collect();
        let mixed: Vec<_> = [items::CHAIR, items::RUG, items::LAMP, items::BED]
            .iter()
            .enumerate()
            .map(|(i, item)| piece(i as u32, *item))
            .collect();
        assert!(score(&mixed) > score(&same));
        assert_eq!(grade(score(&[])), "빈 집");
        assert_ne!(grade(score(&mixed)), grade(score(&same)));
    }

    #[test]
    fn placed_ahead_on_grid_and_inside() {
        let (x, z, yaw) = placement(Vec3::new(0.1, 0.0, 0.0), 0.05, &SOFA);
        assert_eq!((x, z), (0.25, 1.5));
        assert_eq!(yaw, 0.0);
        // 벽 쪽을 보고 놓으면 벽 안쪽으로 당겨진다
        let (x, _, yaw) = placement(Vec3::new(5.5, 0.0, 0.0), FRAC_PI_2, &SOFA);
        assert!((yaw - FRAC_PI_2).abs() < 1e-6);
        assert!(
            x <= HOME_HALF_X - 0.45 + 1e-6,
            "돌려 놓으면 깊이가 x 방향: {x}"
        );
    }

    #[test]
    fn boxes_skip_rugs_and_turn_with_yaw() {
        let piece = |item, yaw| DecorPiece {
            id: 1,
            item,
            x: 1.0,
            z: 2.0,
            yaw,
        };
        let boxes = decor_boxes(&[piece(items::SOFA, FRAC_PI_2), piece(items::RUG, 0.0)]);
        assert_eq!(boxes.len(), 1, "러그는 밟고 지나간다");
        let b = boxes[0];
        assert!((b.width() - 0.9).abs() < 1e-5 && (b.depth() - 2.2).abs() < 1e-5);

        let door = Vec3::new(0.0, 0.0, 4.2);
        assert!(blocks_doorway(0.0, 3.5, 0.0, &SOFA, &[door]));
        assert!(!blocks_doorway(0.0, -2.0, 0.0, &SOFA, &[door]));
    }

    #[test]
    fn ids_fill_gaps() {
        let piece = |id| DecorPiece {
            id,
            item: 1,
            x: 0.0,
            z: 0.0,
            yaw: 0.0,
        };
        assert_eq!(next_id(&[]), 1);
        assert_eq!(next_id(&[piece(1), piece(3)]), 2);
    }
}
