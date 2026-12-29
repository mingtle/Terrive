//! 클라이언트 전용 컴포넌트 (화면 표시용). 월드 규칙은 terrive_shared::components에 있다.

use terrive_math::Mat4;
use terrive_render::{MeshId, Rgb, Surface};
use terrive_shared::avatar::{Avatar, Field, GRID_COLS, GRID_ROWS};

use crate::expression::Expression;

/// 고정된 모양: 여러 도형 조각을 엔티티 기준 위치에 붙여 그린다.
#[derive(Debug, Clone, Default)]
pub struct Model {
    pub parts: Vec<Part>,
}

/// 이 거리(m, 수평) 밖에서는 그리지 않는다 (도시가 넓어 먼 작은 것은 건너뛴다)
#[derive(Debug, Clone, Copy)]
pub struct ViewRange(pub f32);

/// 한쪽에서만 보이는 것 (방의 벽): 카메라가 `at`에서 `out` 쪽에 있을 때만 그린다
#[derive(Debug, Clone, Copy)]
pub struct Facing {
    pub at: terrive_math::Vec3,
    pub out: terrive_math::Vec3,
}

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
    /// 고른 부품과 색의 번호들
    pub avatar: Avatar,
    /// 기본 도형 캐릭터의 색
    pub outfit: Rgb,
    pub skin: Rgb,
    pub hat: Rgb,
    pub hair: Rgb,
    /// 0 여자, 1 남자 모델
    pub body: u8,
    /// models::HAIR_STYLES의 번호
    pub hair_style: u8,
    pub outfit_cut: Cut,
    /// 평소 얼굴
    pub face: Expression,
}

/// 옷 한 벌을 이루는 조각들: 두 벌의 몸판과 소매를 섞어 새 옷을 만든다
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    /// 몸판과 소매를 가져올 옷 (models::OUTFIT_STYLES의 번호)
    pub body: u8,
    pub arms: u8,
    /// 반팔
    pub short: bool,
    /// 리본·넥타이·끈을 단다
    pub trim: bool,
    /// 소매를 리본·깃 색으로 칠한다 (래글런)
    pub dyed_arms: bool,
    /// "기본" 색일 때의 색 (None이면 모델에 칠해진 색)
    pub base: Option<Rgb>,
}

/// 옷 이름 (avatar의 부품 이름) → 조각들
fn cut_of(part: &str) -> Cut {
    let id = |name: &str| {
        crate::models::OUTFIT_STYLES
            .iter()
            .position(|s| *s == name)
            .unwrap_or(0) as u8
    };
    let cut = |body, arms, short, trim, base| Cut {
        body: id(body),
        arms: id(arms),
        short,
        trim,
        dyed_arms: false,
        base,
    };
    const WHITE: Rgb = [0.93, 0.93, 0.92];
    match part {
        "sweater" => cut("sweater", "sweater", false, true, None),
        "sailor_summer" => cut("sailor", "sailor", true, true, None),
        "tee" => cut("sweater", "sweater", true, false, Some(WHITE)),
        "vest" => cut("sweater", "sailor", false, true, Some([0.16, 0.20, 0.34])),
        "blouse" => cut("sweater", "sweater", false, true, Some(WHITE)),
        "shirt" => cut("shirt", "shirt", false, true, None),
        "hoodie" => cut("hoodie", "hoodie", false, true, None),
        "shirt_summer" => cut("shirt", "shirt", true, true, None),
        "boy_tee" => cut("sweater", "sweater", true, false, Some([0.30, 0.42, 0.60])),
        "hood_vest" => cut("hoodie", "shirt", false, true, None),
        "shirt_open" => cut("shirt", "shirt", false, false, Some([0.62, 0.74, 0.90])),
        "long_tee" => cut("sweater", "sweater", false, false, Some([0.60, 0.72, 0.60])),
        "raglan" => Cut {
            dyed_arms: true,
            ..cut("sweater", "shirt", false, false, Some(WHITE))
        },
        _ => cut("sailor", "sailor", false, true, None),
    }
}

/// avatar::HAIR_COLORS와 같은 순서 (첫째는 모델의 색: 창에 보이는 값일 뿐이다)
pub const HAIRS: [Rgb; 20] = [
    [0.067, 0.045, 0.042],
    [0.020, 0.017, 0.021],
    [0.23, 0.085, 0.035],
    [0.72, 0.45, 0.17],
    [0.27, 0.045, 0.026],
    [0.50, 0.52, 0.58],
    [0.80, 0.30, 0.42],
    [0.20, 0.42, 0.72],
    [0.37, 0.27, 0.68],
    [0.20, 0.56, 0.42],
    [0.86, 0.74, 0.50],
    [0.46, 0.22, 0.06],
    [0.76, 0.20, 0.035],
    [0.17, 0.012, 0.03],
    [0.80, 0.20, 0.14],
    [0.028, 0.045, 0.14],
    [0.045, 0.13, 0.55],
    [0.04, 0.18, 0.07],
    [0.13, 0.04, 0.27],
    [0.84, 0.84, 0.86],
];
/// avatar::EYE_COLORS와 같은 순서 (눈동자의 밝은 부분 색)
pub const EYES: [Rgb; 12] = [
    [0.285, 0.137, 0.060],
    [0.44, 0.17, 0.03],
    [0.48, 0.33, 0.05],
    [0.07, 0.27, 0.07],
    [0.04, 0.32, 0.27],
    [0.12, 0.33, 0.48],
    [0.04, 0.10, 0.45],
    [0.20, 0.08, 0.42],
    [0.46, 0.13, 0.27],
    [0.42, 0.03, 0.03],
    [0.21, 0.22, 0.25],
    [0.035, 0.03, 0.035],
];
/// avatar::CLOTH_COLORS와 같은 순서 (첫째 "기본"은 부품마다 다르다)
pub const CLOTHS: [Rgb; 18] = [
    [0.5, 0.5, 0.5],
    [0.80, 0.14, 0.08],
    [0.08, 0.24, 0.72],
    [0.92, 0.62, 0.10],
    [0.32, 0.60, 0.20],
    [0.38, 0.17, 0.62],
    [0.90, 0.38, 0.50],
    [0.05, 0.44, 0.44],
    [0.88, 0.78, 0.58],
    [0.93, 0.93, 0.92],
    [0.035, 0.035, 0.042],
    [0.035, 0.055, 0.17],
    [0.30, 0.31, 0.34],
    [0.22, 0.10, 0.045],
    [0.18, 0.19, 0.08],
    [0.24, 0.02, 0.045],
    [0.34, 0.62, 0.88],
    [0.90, 0.32, 0.05],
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
/// avatar::SKIN_COLORS와 같은 순서 (첫째가 모델의 살색)
pub const SKINS: [Rgb; 8] = [
    [1.00, 0.84, 0.70],
    [0.92, 0.72, 0.56],
    [0.75, 0.55, 0.40],
    [0.55, 0.38, 0.28],
    [1.02, 0.90, 0.80],
    [1.00, 0.76, 0.66],
    [0.78, 0.64, 0.42],
    [0.34, 0.21, 0.15],
];

/// avatar::MAKEUP_COLORS와 같은 순서
pub const MAKEUPS: [Rgb; 10] = [
    [0.86, 0.36, 0.44],
    [0.72, 0.14, 0.24],
    [0.56, 0.03, 0.06],
    [0.90, 0.30, 0.20],
    [0.42, 0.10, 0.06],
    [0.90, 0.48, 0.28],
    [0.42, 0.18, 0.62],
    [0.22, 0.46, 0.80],
    [0.80, 0.54, 0.16],
    [0.06, 0.05, 0.07],
];

/// 고른 옷감 색 ("기본"이면 None)
pub fn cloth(n: u8) -> Option<Rgb> {
    color_of(Field::OutfitColor, n)
}

/// 색상표의 i번째 색: 첫 줄(가로)은 무채색, 나머지는 색상. 위는 옅고 아래는 짙다
pub fn grid(i: u8) -> Rgb {
    let (col, row) = (i % GRID_COLS, (i / GRID_COLS).min(GRID_ROWS - 1) as usize);
    let linear = |v: f32| v.powf(2.2);
    if col == 0 {
        let v = [0.98, 0.88, 0.78, 0.67, 0.56, 0.44, 0.33, 0.22, 0.12][row];
        return [linear(v); 3];
    }
    let (s, v) = [
        (0.16, 0.99),
        (0.32, 0.97),
        (0.50, 0.95),
        (0.70, 0.92),
        (0.88, 0.84),
        (0.55, 0.70),
        (0.85, 0.60),
        (0.60, 0.42),
        (0.85, 0.28),
    ][row];
    let h = (col - 1) as f32 / (GRID_COLS - 1) as f32 * 6.0;
    [5.0f32, 3.0, 1.0].map(|n| {
        let k = (n + h) % 6.0;
        linear(v - v * s * k.min(4.0 - k).clamp(0.0, 1.0))
    })
}

/// 색 항목의 n번째 색 (정해진 색이 없는 "기본", "없음"이면 None)
pub fn color_of(f: Field, n: u8) -> Option<Rgb> {
    use Field::*;
    let (table, first): (&[Rgb], u8) = match f {
        Skin => (&SKINS, 0),
        Eyes => (&EYES, 0),
        EyeLeft => (&EYES, 1),
        HairColor => (&HAIRS, 0),
        Streak | HairTip | BrowColor => (&HAIRS, 1),
        EyeShadow | Lip => (&MAKEUPS, 1),
        GloveColor | PatternColor => (&CLOTHS[1..], 1),
        // 첫째가 "기본"이다
        _ => (&CLOTHS[1..], 1),
    };
    let i = n.checked_sub(first)? as usize;
    Some(match table.get(i) {
        Some(c) => *c,
        None => grid((i - table.len()) as u8),
    })
}

impl CharacterLook {
    /// 외형 → 모델 부품과 색
    pub fn from_avatar(a: Avatar) -> Self {
        let a = a.sanitized();
        let hair_style = crate::models::HAIR_STYLES
            .iter()
            .position(|n| *n == a.part(Field::Hair))
            .unwrap_or(0) as u8;
        let body = a.get(Field::Body);
        let part = match (body, a.part(Field::Outfit)) {
            (1, "tee") => "boy_tee",
            (_, part) => part,
        };
        Self {
            avatar: a,
            outfit: OUTFITS[a.get(Field::OutfitColor) as usize % OUTFITS.len()],
            hat: HATS[(a.tag() as u32).wrapping_mul(0x9E37_79B9) as usize >> 29],
            skin: color_of(Field::Skin, a.get(Field::Skin)).unwrap_or(SKINS[0]),
            hair: color_of(Field::HairColor, a.get(Field::HairColor)).unwrap_or(HAIRS[0]),
            body,
            hair_style,
            outfit_cut: cut_of(part),
            face: Expression::ALL
                .into_iter()
                .find(|e| e.name() == a.part(Field::Expression))
                .unwrap_or_default(),
        }
    }

    /// 번호로 정하는 생김새 (화면 찍기)
    pub fn from_index(i: u8) -> Self {
        Self::from_avatar(Avatar::from_seed(i))
    }
}

/// 마을 주민 번호 (사람이 조종하지 않는다)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resident(pub u8);

/// 가게 점원 (지도의 가게 번호). 서버를 거치지 않고 클라이언트가 세워 둔다
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keeper {
    pub shop: u16,
    /// 지금 하는 몸짓과 남은 시간
    pub act: Option<(terrive_shared::components::Pose, f32)>,
}

/// 서버가 알려 준 외형의 도장 (바뀌면 새 외형을 물어본다)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookTag(pub u32);

/// 서버의 엔티티 번호 (말 걸기, 친구 신청)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetId(pub u64);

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
    /// 치마·코트 자락
    pub cloth: crate::cloth::Cloth,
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
