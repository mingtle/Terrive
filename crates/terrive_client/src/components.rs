//! 클라이언트 전용 컴포넌트 (화면 표시용). 월드 규칙은 terrive_shared::components에 있다.

use terrive_math::Mat4;
use terrive_render::{MeshId, Rgb, Surface};

/// 고정된 모양: 여러 도형 조각을 엔티티 기준 위치에 붙여 그린다.
#[derive(Debug, Clone, Default)]
pub struct Model {
    pub parts: Vec<Part>,
}

/// 이 거리(m, 수평) 밖에서는 그리지 않는다 (도시가 넓어 먼 작은 것은 건너뛴다)
#[derive(Debug, Clone, Copy)]
pub struct ViewRange(pub f32);

/// 멀리서는 간단한 모양으로 (집: 벽과 지붕만)
#[derive(Debug, Clone, Default)]
pub struct Lod {
    pub far: Vec<Part>,
    pub distance: f32,
}

/// 부품 크기로 정하는 그리는 거리: 큰 것일수록 멀리서도 보인다
pub fn view_range(parts: &[Part]) -> f32 {
    let r = parts
        .iter()
        .map(|p| {
            let c = &p.local.cols;
            let axis =
                |i: usize| (c[i][0] * c[i][0] + c[i][1] * c[i][1] + c[i][2] * c[i][2]).sqrt();
            let at = (c[3][0] * c[3][0] + c[3][1] * c[3][1] + c[3][2] * c[3][2]).sqrt();
            at + axis(0).max(axis(1)).max(axis(2)) * 0.7
        })
        .fold(0.0f32, f32::max);
    (r * 32.0).clamp(75.0, 3000.0)
}

#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub mesh: MeshId,
    /// 엔티티 Transform 기준 상대 변환
    pub local: Mat4,
    pub color: Rgb,
    pub outline: bool,
    /// 밤에 불이 켜지는가
    pub night: NightLight,
    /// 바람에 흔들리는 잎, 물결치는 물 같은 표면
    pub surface: Surface,
    /// 텍스처 재질
    pub material: terrive_render::Material,
}

/// 밤에 켜지는 불
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NightLight {
    #[default]
    None,
    /// 창문: 집마다 켜진 곳도 있고 꺼진 곳도 있다
    Window,
    /// 가로등: 언제나 켜진다
    Lamp,
}

impl Part {
    pub fn lit_at_night(mut self, kind: NightLight) -> Self {
        self.night = kind;
        self
    }

    pub fn material(mut self, material: terrive_render::Material) -> Self {
        self.material = material;
        self
    }

    pub fn surface(mut self, surface: Surface) -> Self {
        self.surface = surface;
        self
    }
}

/// 사람 캐릭터의 생김새 (모양은 매 프레임 애니메이션과 함께 조립된다)
#[derive(Debug, Clone, Copy)]
pub struct CharacterLook {
    pub outfit: Rgb,
    pub skin: Rgb,
    pub hat: Rgb,
    pub hair: Rgb,
    pub accessory: Accessory,
}

/// 사람마다 하나씩 다는 장식
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Accessory {
    #[default]
    None,
    Glasses,
    Scarf,
    Backpack,
}

const ACCESSORIES: [Accessory; 4] = [
    Accessory::None,
    Accessory::Glasses,
    Accessory::Scarf,
    Accessory::Backpack,
];
pub const HAIRS: [Rgb; 5] = [
    [0.30, 0.20, 0.14],
    [0.12, 0.10, 0.10],
    [0.55, 0.35, 0.18],
    [0.85, 0.65, 0.35],
    [0.60, 0.25, 0.18],
];

const OUTFITS: [Rgb; 8] = [
    [0.95, 0.42, 0.32],
    [0.30, 0.62, 0.95],
    [0.98, 0.78, 0.25],
    [0.55, 0.85, 0.45],
    [0.80, 0.50, 0.95],
    [0.98, 0.60, 0.75],
    [0.35, 0.80, 0.80],
    [0.95, 0.95, 0.92],
];
const HATS: [Rgb; 8] = [
    [0.25, 0.45, 0.95],
    [0.95, 0.35, 0.35],
    [0.40, 0.30, 0.75],
    [0.95, 0.60, 0.20],
    [0.25, 0.65, 0.45],
    [0.30, 0.30, 0.38],
    [0.98, 0.85, 0.35],
    [0.85, 0.30, 0.55],
];
pub const SKINS: [Rgb; 4] = [
    [1.00, 0.84, 0.70],
    [0.92, 0.72, 0.56],
    [0.75, 0.55, 0.40],
    [0.55, 0.38, 0.28],
];

impl CharacterLook {
    /// 서버가 정해준 생김새 번호 → 색 조합
    pub fn from_index(i: u8) -> Self {
        let i = i as usize;
        Self {
            outfit: OUTFITS[i % OUTFITS.len()],
            hat: HATS[i % HATS.len()],
            skin: SKINS[(i / 2) % SKINS.len()],
            hair: HAIRS[(i / 3 + i) % HAIRS.len()],
            accessory: ACCESSORIES[(i * 3 + i / 4) % ACCESSORIES.len()],
        }
    }
}

/// 서버에서 온 다른 플레이어 (서버 엔티티 번호는 NetClient가 기억한다)
#[derive(Debug, Clone, Copy)]
pub struct Remote;

/// 서버가 알려준 지난 상태들. 화면에는 약간 과거 시점을 매끄럽게 이어서 그린다.
#[derive(Debug, Clone, Default)]
pub struct Interpolated {
    pub buffer: terrive_shared::interpolation::InterpolationBuffer,
    /// 마지막 스냅샷 후 지난 시간 (초). 오래되면 사라진 것으로 본다.
    pub age: f32,
}

/// 걷기 애니메이션 진행 상태
#[derive(Debug, Clone, Copy, Default)]
pub struct WalkAnim {
    pub phase: f32,
    /// 계속 흐르는 시간 (감정 표현 애니메이션용)
    pub clock: f32,
    /// 동작별 비중 (처음 그릴 때 정해진다)
    pub blend: Option<crate::skeleton::Blend>,
    /// 온몸 기울기와 착지 충격 (속도 변화·회전·착지에서 생긴다)
    pub body: crate::skeleton::BodyDynamics,
    /// 얼굴 표정
    pub mood: crate::expression::Mood,
}

/// 이 클라이언트의 키보드·마우스로 조종되는 엔티티
#[derive(Debug, Clone, Copy)]
pub struct LocalPlayer;

/// 머리 위에 보이는 이름
#[derive(Debug, Clone, Default)]
pub struct DisplayName(pub String);

/// 머리 위 말풍선 (최근에 한 말)
#[derive(Debug, Clone)]
pub struct ChatBubble {
    pub text: String,
    /// 남은 표시 시간 (초)
    pub remaining: f32,
}

/// 말풍선이 떠 있는 시간
pub const BUBBLE_SECS: f32 = 6.0;

/// 집에 놓인 가구 (그 집 안에서의 번호)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decor(pub u32);

/// 내 낚싯대에 물고기가 물었다 (찌가 들어간다)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FishBite;

/// 운동장 공 엔티티 표시
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BallMarker;
