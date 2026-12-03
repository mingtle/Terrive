//! 클라이언트 전용 컴포넌트 (화면 표시용). 월드 규칙은 terrive_shared::components에 있다.

use terrive_math::Mat4;
use terrive_render::{MeshId, Rgb};

/// 고정된 모양: 여러 도형 조각을 엔티티 기준 위치에 붙여 그린다.
#[derive(Debug, Clone, Default)]
pub struct Model {
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub mesh: MeshId,
    /// 엔티티 Transform 기준 상대 변환
    pub local: Mat4,
    pub color: Rgb,
    pub outline: bool,
}

/// 사람 캐릭터의 생김새 (모양은 매 프레임 애니메이션과 함께 조립된다)
#[derive(Debug, Clone, Copy)]
pub struct CharacterLook {
    pub outfit: Rgb,
    pub skin: Rgb,
    pub hat: Rgb,
}

/// 걷기 애니메이션 진행 상태
#[derive(Debug, Clone, Copy, Default)]
pub struct WalkAnim {
    pub phase: f32,
}

/// 이 클라이언트의 키보드·마우스로 조종되는 엔티티
#[derive(Debug, Clone, Copy)]
pub struct LocalPlayer;
