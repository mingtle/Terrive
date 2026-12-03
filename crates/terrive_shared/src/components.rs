//! 서버와 클라이언트가 똑같이 이해하는 컴포넌트.

use terrive_math::{Mat4, Vec3};

/// 월드 속 위치·방향·크기
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub position: Vec3,
    /// Y축 회전 (라디안). 0이면 +Z를 바라본다.
    pub yaw: f32,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            yaw: 0.0,
            scale: Vec3::ONE,
        }
    }
}

impl Transform {
    pub fn at(position: Vec3) -> Self {
        Self {
            position,
            ..Default::default()
        }
    }

    pub fn with_yaw(mut self, yaw: f32) -> Self {
        self.yaw = yaw;
        self
    }

    pub fn matrix(&self) -> Mat4 {
        Mat4::from_trs(self.position, self.yaw, self.scale)
    }
}

/// 이 존재가 있는 구역 (바깥 마을, 건물 실내 등). 없으면 바깥으로 본다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InZone(pub crate::map::ZoneId);

/// 걸어다니는 존재 (플레이어, 나중에는 NPC)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mover {
    pub walk_speed: f32,
    pub run_speed: f32,
    pub jump_speed: f32,
    pub body_radius: f32,
}

impl Default for Mover {
    fn default() -> Self {
        Self {
            walk_speed: 5.0,
            run_speed: 9.0,
            jump_speed: 7.0,
            body_radius: 0.4,
        }
    }
}

/// 이번 틱에 하려는 움직임. 클라이언트 입력이나 NPC 판단이 채운다.
/// (3단계에서 이 값이 네트워크로 서버에 전달된다.)
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MoveInput {
    /// 월드 기준 수평 방향, 길이 0~1
    pub direction: Vec3,
    pub run: bool,
    pub jump: bool,
}

/// 이동 결과 상태 (애니메이션·동기화용)
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Motion {
    pub vertical_speed: f32,
    /// 현재 수평 속력 (m/s)
    pub ground_speed: f32,
    pub on_ground: bool,
}
