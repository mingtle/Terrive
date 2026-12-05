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
    /// 기본 이동 빠르기 (가볍게 뛰는 걸음)
    pub walk_speed: f32,
    /// 걷기 키를 켰을 때 (천천히 걷는다)
    pub stroll_speed: f32,
    pub run_speed: f32,
    pub jump_speed: f32,
    pub body_radius: f32,
}

impl Default for Mover {
    fn default() -> Self {
        Self {
            walk_speed: 5.0,
            stroll_speed: 2.0,
            run_speed: 9.0,
            jump_speed: 7.0,
            body_radius: 0.4,
        }
    }
}

/// 이번 틱에 하려는 움직임. 클라이언트 입력이나 NPC 판단이 채운다.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MoveInput {
    /// 월드 기준 수평 방향, 길이 0~1
    pub direction: Vec3,
    pub run: bool,
    /// 천천히 걷기 (달리기가 우선)
    pub walk: bool,
    /// 이번 틱에 점프를 눌렀다
    pub jump: bool,
    /// 점프 키를 누르고 있다 (오래 누르면 높이, 짧게 누르면 낮게 뛴다)
    pub jump_held: bool,
    /// 하고 싶은 동작. 움직이거나 뛰면 취소된다.
    pub action: Action,
}

/// 감정 표현과 상호작용. 상태처럼 계속 유지되는 동작이라, 입력에 매 틱 실어 보낸다
/// (패킷이 사라져도 다음 입력이 같은 동작을 다시 알린다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Action {
    #[default]
    None,
    Wave,
    Clap,
    Dance,
    /// 지도의 앉을 자리 번호 (WorldMap::seats)
    Sit(u16),
    /// 낚싯대를 드리우고 있다 (연못가에서만 물고기가 문다)
    Fish,
    /// 그 자리 바닥에 앉는다
    SitGround,
    /// 그 자리에 엎드린다
    Lie,
}

/// 보이는 자세 (다른 사람에게 전달되는 동작 종류)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pose {
    #[default]
    Stand,
    Wave,
    Clap,
    Dance,
    Sit,
    Fish,
    /// 바닥에 앉기
    SitGround,
    /// 엎드리기
    Lie,
}

impl Action {
    pub fn pose(self) -> Pose {
        match self {
            Action::None => Pose::Stand,
            Action::Wave => Pose::Wave,
            Action::Clap => Pose::Clap,
            Action::Dance => Pose::Dance,
            Action::Sit(_) => Pose::Sit,
            Action::Fish => Pose::Fish,
            Action::SitGround => Pose::SitGround,
            Action::Lie => Pose::Lie,
        }
    }
}

impl Pose {
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Pose::Stand,
            1 => Pose::Wave,
            2 => Pose::Clap,
            3 => Pose::Dance,
            4 => Pose::Sit,
            5 => Pose::Fish,
            6 => Pose::SitGround,
            7 => Pose::Lie,
            _ => return None,
        })
    }
}

/// 이동 결과 상태 (애니메이션·동기화용)
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Motion {
    /// 수평 속도 (m/s, y는 0). 가속·감속·관성이 이 값으로 이어진다
    pub velocity: Vec3,
    /// 점프를 미리 눌러 둔 남은 시간 (초): 착지 직전에 눌러도 땅에 닿자마자 뛴다
    pub jump_buffer: f32,
    /// 벽을 타는 중이면 그 벽 바깥 방향 (수평, 길이 1). 아니면 0
    pub climb: Vec3,
    pub vertical_speed: f32,
    /// 현재 수평 속력 (m/s)
    pub ground_speed: f32,
    pub on_ground: bool,
    /// 지금 실제로 하고 있는 동작 (자리가 없거나 멀면 None이 된다)
    pub action: Action,
}
