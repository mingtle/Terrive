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
    /// 걷기 키를 누르는 동안 (천천히 걷는다)
    pub stroll_speed: f32,
    pub run_speed: f32,
    /// 웅크리고 걷기, 웅크리고 뛰기
    pub crouch_speed: f32,
    pub crouch_run_speed: f32,
    /// 엎드려 기기, 빨리 기기
    pub prone_speed: f32,
    pub prone_run_speed: f32,
    pub jump_speed: f32,
    pub body_radius: f32,
}

impl Default for Mover {
    fn default() -> Self {
        Self {
            walk_speed: 5.0,
            stroll_speed: 2.0,
            run_speed: 9.0,
            crouch_speed: 2.4,
            crouch_run_speed: 3.8,
            prone_speed: 0.9,
            prone_run_speed: 1.4,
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
    /// 하고 싶은 자세 (서기·웅크리기·엎드리기)
    pub stance: Stance,
    /// 보고 있는 방향 (카메라가 보는 곳). 없으면 몸이 향하는 쪽
    pub look: Option<Look>,
    /// 몸이 보는 쪽을 향한 채 옆걸음·뒷걸음 (어깨 너머 시점)
    pub face_look: bool,
    /// 몸 기울이기: -1 왼쪽, 1 오른쪽
    pub lean: i8,
    /// 하고 싶은 동작. 움직이거나 뛰면 취소된다.
    pub action: Action,
}

/// 보고 있는 방향 (라디안). yaw는 몸의 yaw와 같은 기준, pitch는 +가 위쪽
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Look {
    pub yaw: f32,
    pub pitch: f32,
}

impl Look {
    /// 네트워크로 보내는 자리수에 맞춘다: 보내기 전 예측과 받은 뒤 판정이 똑같은 값을 쓴다
    pub fn to_wire(self) -> (u16, i8) {
        use std::f32::consts::TAU;
        let yaw = (self.yaw.rem_euclid(TAU) / TAU * 65536.0).round() as u32 as u16;
        let pitch = (self.pitch.clamp(-1.5, 1.5) / 1.5 * 127.0).round() as i8;
        (yaw, pitch)
    }

    pub fn from_wire(yaw: u16, pitch: i8) -> Self {
        Self {
            yaw: yaw as f32 / 65536.0 * std::f32::consts::TAU,
            pitch: pitch as f32 / 127.0 * 1.5,
        }
    }

    pub fn rounded(self) -> Self {
        let (y, p) = self.to_wire();
        Self::from_wire(y, p)
    }
}

/// 몸 자세
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stance {
    #[default]
    Stand,
    /// 웅크리기
    Crouch,
    /// 엎드려 기기
    Prone,
}

impl Stance {
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        [Stance::Stand, Stance::Crouch, Stance::Prone]
            .get(code as usize)
            .copied()
    }
}

/// 낮은 장애물을 짚고 넘거나 올라서는 중. 매 틱 여기 담긴 값만으로 이어 가므로
/// 서버 상태에서 다시 예측해도 똑같이 이어진다.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vault {
    /// 내려설 곳
    pub to: Vec3,
    /// 넘는 동안 발이 올라가는 높이
    pub over: f32,
    /// 남은 시간 (초)
    pub left: f32,
}

/// 감정 표현. 번호는 네트워크로 오가므로 뒤에만 더한다
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Emote {
    Bow,
    Salute,
    Point,
    Cheer,
    Laugh,
    Sad,
    HandsUp,
    ThumbsUp,
    CrossArms,
    Think,
    Heart,
    Stretch,
    StepDance,
    SwayDance,
}

impl Emote {
    pub const ALL: [Emote; 14] = [
        Emote::Bow,
        Emote::Salute,
        Emote::Point,
        Emote::Cheer,
        Emote::Laugh,
        Emote::Sad,
        Emote::HandsUp,
        Emote::ThumbsUp,
        Emote::CrossArms,
        Emote::Think,
        Emote::Heart,
        Emote::Stretch,
        Emote::StepDance,
        Emote::SwayDance,
    ];

    /// 저절로 끝나는 시간 (초). 없으면 움직일 때까지 이어진다
    pub fn length(self) -> Option<f32> {
        Some(match self {
            Emote::Bow => 2.0,
            Emote::Salute => 2.6,
            Emote::Point => 2.6,
            Emote::ThumbsUp => 2.4,
            Emote::Cheer => 3.2,
            Emote::Laugh => 3.2,
            Emote::Heart => 3.2,
            Emote::Stretch => 3.8,
            _ => return None,
        })
    }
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
    /// 그 자리에 엎드려 쉰다
    Lie,
    /// 그 밖의 감정 표현
    Emote(Emote),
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
    /// 엎드려 쉬기
    Lie,
    Emote(Emote),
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
            Action::Emote(e) => Pose::Emote(e),
        }
    }
}

impl Pose {
    pub fn code(self) -> u8 {
        match self {
            Pose::Stand => 0,
            Pose::Wave => 1,
            Pose::Clap => 2,
            Pose::Dance => 3,
            Pose::Sit => 4,
            Pose::Fish => 5,
            Pose::SitGround => 6,
            Pose::Lie => 7,
            Pose::Emote(e) => 8 + e as u8,
        }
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
            c => Pose::Emote(*Emote::ALL.get(c as usize - 8)?),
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
    pub stance: Stance,
    /// 장애물을 넘는 중
    pub vault: Option<Vault>,
    pub look: Option<Look>,
    pub face_look: bool,
    pub lean: i8,
    /// 지금 실제로 하고 있는 동작 (자리가 없거나 멀면 None이 된다)
    pub action: Action,
}
