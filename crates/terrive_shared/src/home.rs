//! 집 꾸미기: 가구를 놓는 자리 계산과 놓인 가구 기록.

use std::f32::consts::FRAC_PI_2;

use terrive_math::Vec3;

use crate::items::{ItemId, Placeable};
use crate::map::{HOME_HALF_X, HOME_HALF_Z};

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

/// 비어 있는 가장 작은 번호
pub fn next_id(pieces: &[DecorPiece]) -> u32 {
    (1..)
        .find(|id| pieces.iter().all(|p| p.id != *id))
        .unwrap_or(1)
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
