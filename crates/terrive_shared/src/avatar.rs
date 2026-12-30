//! 외형: 얼굴 · 머리 · 옷 · 하의 · 장식 · 체형.
//!
//! 고를 수 있는 것은 항목마다 번호 하나(1바이트)다: 부품, 색, 또는 막대로 고르는 정도.
//! 새 항목은 끝에 더한다 (예전에 저장한 외형이 그대로 읽힌다). 스냅샷에는 짧은 도장(`tag`)만 싣고,
//! 도장이 바뀐 사람의 외형은 이름과 함께 따로 물어본다.
//! 가게에서 파는 옷은 가방에 있어야 입을 수 있다.

use terrive_core::rng::Rng;

use crate::items::{self, ItemId};

/// 고칠 수 있는 항목 (꾸미기 창의 줄)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Field {
    Body,
    Height,
    Skin,
    Expression,
    Eyes,
    EyeLeft,
    Blush,
    Mark,
    Hair,
    HairColor,
    Streak,
    Outfit,
    OutfitColor,
    Pattern,
    BottomLength,
    BottomColor,
    BottomPattern,
    Socks,
    SockColor,
    ShoeColor,
    Head,
    HeadColor,
    Glasses,
    GlassesColor,
    Back,
    BackColor,
    Figure,
    Legs,
    HeadSize,
    Shoulders,
    Build,
    Waist,
    Arms,
    Neck,
    EyeSize,
    EyeHeight,
    EyeGap,
    EyeTilt,
    EyeLevel,
    BrowLevel,
    BrowTilt,
    MouthWidth,
    MouthLevel,
    NoseLevel,
    FaceWidth,
    Chin,
    Cheek,
    Pupil,
    EyeShadow,
    Lip,
    BrowColor,
    HairAdd,
    HairLength,
    HairVolume,
    HairTip,
    TrimColor,
    PatternColor,
    Outer,
    OuterColor,
    Shoes,
    Ears,
    Necklace,
    JewelColor,
    Wings,
    WingColor,
    Tail,
    TailColor,
    Wrist,
    GloveColor,
    ArmWidth,
    LegWidth,
    Hands,
    Feet,
    BrowGap,
    MouthHeight,
    NoseSize,
    Muscle,
    Fat,
    Belly,
    Torso,
    Ribs,
    Pelvis,
    Thigh,
    Calf,
    NeckWidth,
    ShoulderSlope,
    Deltoid,
    Traps,
    ChestDepth,
    Lats,
    BackDepth,
    WaistHeight,
    HipDepth,
    UpperArm,
    Elbow,
    ForearmWidth,
    WristWidth,
    ForearmLength,
    Knee,
    Ankle,
    ShinLength,
    Posture,
    Beard,
    /// 등신: 머리·다리·몸통·팔을 함께
    Heads,
    /// 앳된 얼굴 ~ 어른스러운 얼굴: 눈·코·입·턱·볼을 함께
    Age,
    FaceLength,
    JawWidth,
    BrowThick,
    BrowLength,
    NoseBridge,
    /// 눈매: 네 귀퉁이를 함께 정한 모양. 아래 넷은 거기서 더 다듬는 막대
    EyeShape,
    EyeOuter,
    EyeInner,
    LidTop,
    LidBottom,
    /// 위팔 근육(앞뒤로 솟는다)과 위팔 살(아래쪽으로 붙는다), 아래팔의 굴곡
    ArmMuscle,
    ArmFat,
    ForearmShape,
}

pub const FIELDS: usize = 118;

/// 꾸미기 창의 쪽
pub const TABS: [(&str, &[Field]); 28] = [
    ("인상", &[Field::Skin, Field::Age, Field::Expression]),
    (
        "얼굴형",
        &[
            Field::FaceWidth,
            Field::FaceLength,
            Field::Cheek,
            Field::JawWidth,
            Field::Chin,
        ],
    ),
    (
        "눈 모양",
        &[
            Field::EyeShape,
            Field::EyeSize,
            Field::EyeHeight,
            Field::EyeTilt,
            Field::EyeOuter,
            Field::EyeInner,
            Field::LidTop,
            Field::LidBottom,
            Field::EyeGap,
            Field::EyeLevel,
        ],
    ),
    ("눈동자", &[Field::Eyes, Field::EyeLeft, Field::Pupil]),
    (
        "눈썹",
        &[
            Field::BrowColor,
            Field::BrowThick,
            Field::BrowLength,
            Field::BrowTilt,
            Field::BrowLevel,
            Field::BrowGap,
        ],
    ),
    (
        "코",
        &[Field::NoseSize, Field::NoseBridge, Field::NoseLevel],
    ),
    (
        "입",
        &[Field::MouthWidth, Field::MouthHeight, Field::MouthLevel],
    ),
    (
        "머리 모양",
        &[Field::Hair, Field::HairLength, Field::HairVolume],
    ),
    ("묶음·덧머리", &[Field::HairAdd]),
    (
        "머리 색",
        &[Field::HairColor, Field::HairTip, Field::Streak],
    ),
    ("수염", &[Field::Beard]),
    (
        "체형",
        &[
            Field::Body,
            Field::Figure,
            Field::Build,
            Field::Muscle,
            Field::Fat,
            Field::Posture,
        ],
    ),
    (
        "비율",
        &[
            Field::Heads,
            Field::Height,
            Field::HeadSize,
            Field::Neck,
            Field::Torso,
            Field::Legs,
            Field::ShinLength,
        ],
    ),
    (
        "목과 어깨",
        &[
            Field::NeckWidth,
            Field::Traps,
            Field::Shoulders,
            Field::ShoulderSlope,
            Field::Deltoid,
        ],
    ),
    (
        "가슴과 등",
        &[
            Field::Ribs,
            Field::ChestDepth,
            Field::Lats,
            Field::BackDepth,
        ],
    ),
    (
        "허리와 골반",
        &[
            Field::Waist,
            Field::WaistHeight,
            Field::Belly,
            Field::Pelvis,
            Field::HipDepth,
        ],
    ),
    (
        "팔과 손",
        &[
            Field::ArmWidth,
            Field::UpperArm,
            Field::ArmMuscle,
            Field::ArmFat,
            Field::Elbow,
            Field::ForearmWidth,
            Field::ForearmShape,
            Field::WristWidth,
            Field::Arms,
            Field::ForearmLength,
            Field::Hands,
        ],
    ),
    (
        "다리와 발",
        &[
            Field::LegWidth,
            Field::Thigh,
            Field::Knee,
            Field::Calf,
            Field::Ankle,
            Field::Feet,
        ],
    ),
    (
        "상의",
        &[
            Field::Outfit,
            Field::OutfitColor,
            Field::TrimColor,
            Field::Pattern,
            Field::PatternColor,
        ],
    ),
    (
        "하의",
        &[
            Field::BottomLength,
            Field::BottomColor,
            Field::BottomPattern,
        ],
    ),
    ("겉옷", &[Field::Outer, Field::OuterColor]),
    (
        "양말과 신발",
        &[
            Field::Socks,
            Field::SockColor,
            Field::Shoes,
            Field::ShoeColor,
        ],
    ),
    ("화장", &[Field::EyeShadow, Field::Lip, Field::Blush]),
    ("점·스티커", &[Field::Mark]),
    (
        "모자·안경",
        &[
            Field::Head,
            Field::HeadColor,
            Field::Glasses,
            Field::GlassesColor,
        ],
    ),
    (
        "장신구",
        &[
            Field::Ears,
            Field::Necklace,
            Field::Wrist,
            Field::JewelColor,
            Field::GloveColor,
        ],
    ),
    ("목도리·가방", &[Field::Back, Field::BackColor]),
    (
        "날개·꼬리",
        &[
            Field::Wings,
            Field::WingColor,
            Field::Tail,
            Field::TailColor,
        ],
    ),
];

/// 쪽들의 묶음: (이름, 첫 쪽, 끝 쪽의 다음)
pub const GROUPS: [(&str, usize, usize); 5] = [
    ("얼굴", 0, 7),
    ("머리", 7, 11),
    ("몸", 11, 18),
    ("옷", 18, 22),
    ("꾸밈", 22, 28),
];

/// 이 항목이 있는 쪽 (1부터. 0은 추천 모습)
pub fn tab_of(f: Field) -> usize {
    TABS.iter()
        .position(|(_, list)| list.contains(&f))
        .map_or(0, |i| i + 1)
}

/// 고를 수 있는 것 하나: (이름, 모델 안의 부품 이름, 가게에서 사야 하는 물건)
type Choice = (&'static str, &'static str, Option<ItemId>);

const fn free(name: &'static str, part: &'static str) -> Choice {
    (name, part, None)
}

const fn sold(name: &'static str, part: &'static str, item: ItemId) -> Choice {
    (name, part, Some(item))
}

const BODIES: &[Choice] = &[free("여자", "girl"), free("남자", "boy")];
/// 체형: 첫째가 모델 그대로의 비율
const FIGURES: &[Choice] = &[
    free("기본", ""),
    free("아담한", ""),
    free("날씬한", ""),
    free("늘씬한", ""),
    free("듬직한", ""),
    free("탄탄한", ""),
    free("근육질", ""),
    free("거구", ""),
    free("통통한", ""),
    free("푸근한", ""),
    free("다부진", ""),
    free("훤칠한", ""),
    free("깡마른", ""),
    free("처음 몸", ""),
];
const EXPRESSIONS: &[Choice] = &[
    free("또렷한", "neutral"),
    free("웃는", "smile"),
    free("수줍은", "shy"),
    free("졸린", "sleepy"),
    free("새침한", "angry"),
    free("울상", "sad"),
];
const BLUSHES: &[Choice] = &[
    free("기본", ""),
    free("복숭아", "peach"),
    free("장미", "rose"),
    free("추운 날", "cold"),
    free("주근깨", "freckles"),
];
const MARKS: &[Choice] = &[
    free("없음", ""),
    free("눈물점", "tear"),
    free("입가 점", "lip"),
    free("반창고", "bandage"),
    free("별", "star"),
    free("하트", "heart"),
    free("볼 줄무늬", "stripes"),
    free("흉터", "scar"),
    free("눈물방울", "drop"),
    free("꽃", "flower"),
];
const BEARDS: &[Choice] = &[
    free("없음", ""),
    free("콧수염", "mustache"),
    free("턱수염", "goatee"),
    free("둘 다", "both"),
    free("까칠하게", "stubble"),
];
/// 몸마다 첫째가 그 몸의 기본 (두 몸이 같은 머리통이라 서로의 머리 모양을 쓸 수 있다)
const HAIRS: [&[Choice]; 2] = [
    &[
        free("단발", "bob"),
        free("긴 생머리", "long"),
        free("포니테일", "pony"),
        free("똥머리", "bun"),
        free("양갈래", "twin"),
        free("땋은 머리", "braid"),
        free("만두 머리", "odango"),
        free("숏컷", "short"),
        free("덮은 머리", "mid"),
        free("올림머리", "cap"),
        free("스포츠머리", "crop"),
        free("댄디컷", "dandy"),
        free("가르마", "parted"),
        free("올백", "swept"),
        free("뾰족 머리", "spiky"),
        free("울프컷", "wolf"),
    ],
    &[
        free("댄디컷", "dandy"),
        free("덮은 머리", "mid"),
        free("단발", "bob"),
        free("긴 생머리", "long"),
        free("포니테일", "pony"),
        free("똥머리", "bun"),
        free("양갈래", "twin"),
        free("땋은 머리", "braid"),
        free("만두 머리", "odango"),
        free("올림머리", "cap"),
        free("스포츠머리", "crop"),
        free("숏컷", "short"),
        free("가르마", "parted"),
        free("올백", "swept"),
        free("뾰족 머리", "spiky"),
        free("울프컷", "wolf"),
    ],
];
/// 눈매. 몸마다 어울리는 것부터 놓는다 (첫째는 두 몸 모두 원래 눈)
const EYE_SHAPES: [&[Choice]; 2] = [
    &[
        free("기본", ""),
        free("동그란", "round"),
        free("커다란", "big"),
        free("강아지", "puppy"),
        free("고양이", "cat"),
        free("아몬드", "almond"),
        free("반달", "crescent"),
        free("여우", "fox"),
        free("나른한", "lazy"),
        free("담백한", "slim"),
        free("차분한", "calm"),
        free("날카로운", "sharp"),
        free("매서운", "fierce"),
    ],
    &[
        free("기본", ""),
        free("담백한", "slim"),
        free("날카로운", "sharp"),
        free("매서운", "fierce"),
        free("차분한", "calm"),
        free("나른한", "lazy"),
        free("강아지", "puppy"),
        free("반달", "crescent"),
        free("여우", "fox"),
        free("아몬드", "almond"),
        free("고양이", "cat"),
        free("동그란", "round"),
        free("커다란", "big"),
    ],
];
const OUTFITS: [&[Choice]; 2] = [
    &[
        free("세일러 교복", "sailor"),
        sold("니트 스웨터", "sweater", items::SWEATER),
        free("하복 세일러", "sailor_summer"),
        free("반팔 티", "tee"),
        sold("니트 조끼", "vest", items::SWEATER),
        free("리본 블라우스", "blouse"),
        free("셔츠와 넥타이", "shirt"),
        sold("후드티", "hoodie", items::HOODIE),
        free("하복 셔츠", "shirt_summer"),
        sold("후드 조끼", "hood_vest", items::HOODIE),
        free("편한 셔츠", "shirt_open"),
        free("긴팔 티", "long_tee"),
        free("래글런 티", "raglan"),
    ],
    &[
        free("셔츠와 넥타이", "shirt"),
        sold("후드티", "hoodie", items::HOODIE),
        free("하복 셔츠", "shirt_summer"),
        free("반팔 티", "tee"),
        sold("후드 조끼", "hood_vest", items::HOODIE),
        free("편한 셔츠", "shirt_open"),
        free("세일러 교복", "sailor"),
        sold("니트 스웨터", "sweater", items::SWEATER),
        free("하복 세일러", "sailor_summer"),
        sold("니트 조끼", "vest", items::SWEATER),
        free("리본 블라우스", "blouse"),
        free("긴팔 티", "long_tee"),
        free("래글런 티", "raglan"),
    ],
];
const PATTERNS: &[Choice] = &[
    free("민무늬", ""),
    free("가로 줄", ""),
    free("세로 줄", ""),
    free("체크", ""),
    free("물방울", ""),
    free("물들임", ""),
    free("별무늬", ""),
    free("하트", ""),
    free("마름모", ""),
    free("얼룩", ""),
    free("큰 체크", ""),
    free("꽃무늬", ""),
];
const LENGTHS: [&[Choice]; 2] = [
    &[
        free("기본 치마", "skirt0"),
        free("긴 치마", "skirt1"),
        free("아주 긴 치마", "skirt2"),
        free("긴 바지", "pants"),
        free("통넓은 바지", "wide"),
        free("반바지", "shorts"),
        free("드레스 자락", "skirt3"),
    ],
    &[
        free("긴 바지", "pants"),
        free("통넓은 바지", "wide"),
        free("반바지", "shorts"),
        free("치마", "skirt0"),
        free("긴 치마", "skirt1"),
        free("아주 긴 치마", "skirt2"),
        free("드레스 자락", "skirt3"),
    ],
];
const SOCKS: &[Choice] = &[
    free("긴 양말", ""),
    free("무릎 양말", ""),
    free("발목 양말", ""),
    free("타이츠", ""),
];
const SHOES: &[Choice] = &[
    free("단화", ""),
    free("운동화", "sneaker"),
    free("발목 부츠", "ankle"),
    free("긴 부츠", "tall"),
    free("끈 구두", "strap"),
];
const PUPILS: &[Choice] = &[
    free("기본", ""),
    free("별", ""),
    free("하트", ""),
    free("고양이", ""),
    free("꽃", ""),
    free("고리", ""),
    free("십자", ""),
    free("은하수", ""),
];
/// 머리에 덧붙이는 묶음 (어떤 머리 모양에나)
const HAIR_ADDS: &[Choice] = &[
    free("없음", ""),
    free("똥머리", "bun"),
    free("만두 머리", "odango"),
    free("양갈래", "twin"),
    free("낮은 양갈래", "lowtwin"),
    free("땋은 양갈래", "braid"),
    free("외갈래 땋기", "onebraid"),
    free("옆 묶음", "side"),
    free("높은 묶음", "high"),
    free("돌돌 양갈래", "drill"),
    free("더듬이", "ahoge"),
    free("땋은 머리띠", "crownbraid"),
];
const OUTERS: &[Choice] = &[
    free("없음", ""),
    free("가디건", "cardigan"),
    free("재킷", "jacket"),
    free("긴 코트", "coat"),
    free("조끼", "gilet"),
    free("망토", "cape"),
    free("앞치마", "apron"),
];
const EARS: &[Choice] = &[
    free("없음", ""),
    free("구슬", "stud"),
    free("고리", "hoop"),
    free("별", "star"),
    free("물방울", "drop"),
    free("하트", "heart"),
    free("초승달", "moon"),
    free("긴 보석", "long"),
    free("샹들리에", "chandelier"),
];
const NECKLACES: &[Choice] = &[
    free("없음", ""),
    free("초커", "choker"),
    free("방울 초커", "bell"),
    free("펜던트", "pendant"),
    free("진주", "pearl"),
    free("별 목걸이", "starlace"),
    free("나비넥타이", "bowtie"),
    free("겹 목걸이", "layers"),
    free("보석 목걸이", "gems"),
];
const WINGS: &[Choice] = &[
    free("없음", ""),
    free("천사", "angel"),
    free("나비", "butterfly"),
    free("요정", "fairy"),
    free("박쥐", "bat"),
];
const TAILS: &[Choice] = &[
    free("없음", ""),
    free("고양이", "cat"),
    free("여우", "fox"),
    free("토끼", "bunny"),
    free("작은 용", "dragon"),
];
const WRISTS: &[Choice] = &[
    free("없음", ""),
    free("시계", "watch"),
    free("구슬 팔찌", "beads"),
    free("팔찌", "bangle"),
    free("보석 팔찌", "gembangle"),
];
/// 머리 장식. 처음 셋은 가게에서 판다
const HEADS: &[Choice] = &[
    free("없음", ""),
    sold("밀짚모자", "straw", items::STRAW_HAT),
    sold("꽃 머리핀", "pin", items::FLOWER_PIN),
    sold("베레모", "beret", items::BERET),
    free("큰 리본", "ribbon"),
    free("머리띠", "band"),
    free("고양이 귀", "cat"),
    free("토끼 귀", "rabbit"),
    free("비니", "beanie"),
    free("야구 모자", "cap"),
    free("헤드폰", "phones"),
    free("화관", "wreath"),
    free("왕관", "crown"),
    free("작은 뿔", "horns"),
    free("천사 고리", "halo"),
    free("마녀 모자", "witch"),
    free("고글", "goggles"),
    free("옆 리본", "sidebow"),
    free("여우 귀", "foxears"),
    free("별 머리핀", "starpin"),
    free("중절모", "fedora"),
    free("티아라", "tiara"),
];
const GLASSES: &[Choice] = &[
    free("없음", ""),
    sold("안경", "glasses", items::GLASSES),
    free("동그란 테", "round"),
    free("네모 테", "square"),
    free("선글라스", "shades"),
    free("하트 안경", "hearts"),
    free("안대", "patch"),
];
const BACKS: &[Choice] = &[
    free("없음", ""),
    sold("목도리", "scarf", items::SCARF),
    sold("책가방", "backpack", items::BACKPACK),
];

/// 색 항목의 색 이름. "기본"은 부품에 원래 칠해진 색 (실제 색은 클라이언트가 안다)
pub const SKIN_COLORS: &[&str] = &[
    "밝은 톤",
    "보통 톤",
    "그을린 톤",
    "짙은 톤",
    "아주 밝은 톤",
    "분홍 톤",
    "올리브 톤",
    "깊은 톤",
];
pub const HAIR_COLORS: &[&str] = &[
    "기본 갈색",
    "검정",
    "밤색",
    "금발",
    "붉은 갈색",
    "은회색",
    "분홍",
    "하늘",
    "연보라",
    "민트",
    "백금발",
    "꿀색",
    "주황",
    "와인",
    "산호",
    "남색",
    "파랑",
    "초록",
    "보라",
    "흰색",
];
pub const EYE_COLORS: &[&str] = &[
    "기본 갈색",
    "호박",
    "금빛",
    "초록",
    "옥색",
    "하늘",
    "파랑",
    "보라",
    "분홍",
    "빨강",
    "회색",
    "검정",
];
/// 화장 색
pub const MAKEUP_COLORS: &[&str] = &[
    "벚꽃", "장미", "체리", "산호", "벽돌", "살구", "보라", "하늘", "금빛", "숯",
];
pub const CLOTH_COLORS: &[&str] = &[
    "기본", "다홍", "파랑", "노랑", "연두", "보라", "분홍", "청록", "크림", "하양", "검정", "남색",
    "회색", "갈색", "카키", "와인", "하늘", "주황",
];

/// 색 항목은 정해진 색 뒤에 색상표(색상 18 × 단계 9)가 이어진다
pub const GRID_COLS: u8 = 18;
pub const GRID_ROWS: u8 = 9;
/// 막대로 고르는 항목의 번호 수: 예전의 열다섯 칸(0이 가운데) 뒤에 잘게 나눈 백한 자리가 이어진다
pub const STEPS: u8 = 15 + 101;
/// 막대의 끝: 가운데에서 양쪽으로 50칸
pub const REACH: i8 = 50;

/// 외형: 항목마다 고른 번호. 모두 0이면 그 몸의 기본 모습
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Avatar([u8; FIELDS]);

impl Default for Avatar {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Field {
    pub const ALL: [Field; FIELDS] = [
        Field::Body,
        Field::Height,
        Field::Skin,
        Field::Expression,
        Field::Eyes,
        Field::EyeLeft,
        Field::Blush,
        Field::Mark,
        Field::Hair,
        Field::HairColor,
        Field::Streak,
        Field::Outfit,
        Field::OutfitColor,
        Field::Pattern,
        Field::BottomLength,
        Field::BottomColor,
        Field::BottomPattern,
        Field::Socks,
        Field::SockColor,
        Field::ShoeColor,
        Field::Head,
        Field::HeadColor,
        Field::Glasses,
        Field::GlassesColor,
        Field::Back,
        Field::BackColor,
        Field::Figure,
        Field::Legs,
        Field::HeadSize,
        Field::Shoulders,
        Field::Build,
        Field::Waist,
        Field::Arms,
        Field::Neck,
        Field::EyeSize,
        Field::EyeHeight,
        Field::EyeGap,
        Field::EyeTilt,
        Field::EyeLevel,
        Field::BrowLevel,
        Field::BrowTilt,
        Field::MouthWidth,
        Field::MouthLevel,
        Field::NoseLevel,
        Field::FaceWidth,
        Field::Chin,
        Field::Cheek,
        Field::Pupil,
        Field::EyeShadow,
        Field::Lip,
        Field::BrowColor,
        Field::HairAdd,
        Field::HairLength,
        Field::HairVolume,
        Field::HairTip,
        Field::TrimColor,
        Field::PatternColor,
        Field::Outer,
        Field::OuterColor,
        Field::Shoes,
        Field::Ears,
        Field::Necklace,
        Field::JewelColor,
        Field::Wings,
        Field::WingColor,
        Field::Tail,
        Field::TailColor,
        Field::Wrist,
        Field::GloveColor,
        Field::ArmWidth,
        Field::LegWidth,
        Field::Hands,
        Field::Feet,
        Field::BrowGap,
        Field::MouthHeight,
        Field::NoseSize,
        Field::Muscle,
        Field::Fat,
        Field::Belly,
        Field::Torso,
        Field::Ribs,
        Field::Pelvis,
        Field::Thigh,
        Field::Calf,
        Field::NeckWidth,
        Field::ShoulderSlope,
        Field::Deltoid,
        Field::Traps,
        Field::ChestDepth,
        Field::Lats,
        Field::BackDepth,
        Field::WaistHeight,
        Field::HipDepth,
        Field::UpperArm,
        Field::Elbow,
        Field::ForearmWidth,
        Field::WristWidth,
        Field::ForearmLength,
        Field::Knee,
        Field::Ankle,
        Field::ShinLength,
        Field::Posture,
        Field::Beard,
        Field::Heads,
        Field::Age,
        Field::FaceLength,
        Field::JawWidth,
        Field::BrowThick,
        Field::BrowLength,
        Field::NoseBridge,
        Field::EyeShape,
        Field::EyeOuter,
        Field::EyeInner,
        Field::LidTop,
        Field::LidBottom,
        Field::ArmMuscle,
        Field::ArmFat,
        Field::ForearmShape,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Field::Body => "몸",
            Field::Height => "키",
            Field::Heads => "등신",
            Field::Age => "나이 인상",
            Field::FaceLength => "얼굴 길이",
            Field::JawWidth => "턱 너비",
            Field::BrowThick => "눈썹 굵기",
            Field::BrowLength => "눈썹 길이",
            Field::NoseBridge => "콧대",
            Field::EyeShape => "눈매",
            Field::EyeOuter => "눈꼬리",
            Field::EyeInner => "눈 앞머리",
            Field::LidTop => "윗눈꺼풀",
            Field::LidBottom => "아랫눈꺼풀",
            Field::Skin => "피부",
            Field::Expression => "인상",
            Field::Eyes => "눈 색",
            Field::EyeLeft => "왼쪽 눈 색",
            Field::Blush => "볼",
            Field::Mark => "얼굴 장식",
            Field::Hair => "머리 모양",
            Field::HairColor => "머리 색",
            Field::Streak => "브리지",
            Field::Outfit => "윗옷",
            Field::OutfitColor => "윗옷 색",
            Field::Pattern => "윗옷 무늬",
            Field::BottomLength => "아래옷",
            Field::BottomColor => "아래옷 색",
            Field::BottomPattern => "아래옷 무늬",
            Field::Socks => "양말",
            Field::SockColor => "양말 색",
            Field::ShoeColor => "신발 색",
            Field::Head => "머리 장식",
            Field::HeadColor => "머리 장식 색",
            Field::Glasses => "안경",
            Field::GlassesColor => "안경테 색",
            Field::Back => "목과 등",
            Field::BackColor => "목과 등 색",
            Field::Figure => "체형",
            Field::Legs => "다리 길이",
            Field::HeadSize => "머리 크기",
            Field::Shoulders => "어깨 너비",
            Field::Build => "몸집",
            Field::Waist => "허리",
            Field::Arms => "팔 길이",
            Field::Neck => "목 길이",
            Field::EyeSize => "눈 크기",
            Field::EyeHeight => "눈 세로",
            Field::EyeGap => "눈 사이",
            Field::EyeTilt => "눈꼬리",
            Field::EyeLevel => "눈 높이",
            Field::BrowLevel => "눈썹 높이",
            Field::BrowTilt => "눈썹 기울기",
            Field::MouthWidth => "입 너비",
            Field::MouthLevel => "입 높이",
            Field::NoseLevel => "코 높이",
            Field::FaceWidth => "얼굴 너비",
            Field::Chin => "턱 길이",
            Field::Cheek => "볼살",
            Field::Pupil => "눈동자 모양",
            Field::EyeShadow => "눈 화장",
            Field::Lip => "입술",
            Field::BrowColor => "눈썹 색",
            Field::HairAdd => "묶음 더하기",
            Field::HairLength => "머리 길이",
            Field::HairVolume => "머리 숱",
            Field::HairTip => "끝 물들임",
            Field::TrimColor => "리본·깃 색",
            Field::PatternColor => "무늬 색",
            Field::Outer => "겉옷",
            Field::OuterColor => "겉옷 색",
            Field::Shoes => "신발",
            Field::Ears => "귀걸이",
            Field::Necklace => "목걸이",
            Field::JewelColor => "장신구 색",
            Field::Wings => "날개",
            Field::WingColor => "날개 색",
            Field::Tail => "꼬리",
            Field::TailColor => "꼬리 색",
            Field::Wrist => "손목",
            Field::GloveColor => "장갑 색",
            Field::ArmWidth => "팔 전체 굵기",
            Field::LegWidth => "다리 굵기",
            Field::Hands => "손 크기",
            Field::Feet => "발 크기",
            Field::BrowGap => "눈썹 사이",
            Field::MouthHeight => "입 세로",
            Field::NoseSize => "코 크기",
            Field::Muscle => "근육",
            Field::Fat => "살집",
            Field::Belly => "배",
            Field::Torso => "몸통 길이",
            Field::Ribs => "가슴통",
            Field::Pelvis => "골반 너비",
            Field::Thigh => "허벅지",
            Field::Calf => "종아리",
            Field::NeckWidth => "목 굵기",
            Field::ShoulderSlope => "어깨 높이",
            Field::Deltoid => "어깨 근육",
            Field::Traps => "승모근",
            Field::ChestDepth => "가슴 두께",
            Field::Lats => "등 너비",
            Field::BackDepth => "등 두께",
            Field::WaistHeight => "허리 위치",
            Field::HipDepth => "골반 두께",
            Field::UpperArm => "위팔뚝 굵기",
            Field::Elbow => "팔꿈치",
            Field::ForearmWidth => "아래팔뚝 굵기",
            Field::WristWidth => "손목 굵기",
            Field::ForearmLength => "아래팔뚝 길이",
            Field::ArmMuscle => "위팔뚝 근육",
            Field::ArmFat => "위팔뚝 살",
            Field::ForearmShape => "아래팔뚝 굴곡",
            Field::Knee => "무릎",
            Field::Ankle => "발목",
            Field::ShinLength => "종아리 길이",
            Field::Posture => "자세",
            Field::Beard => "수염",
        }
    }

    /// 색을 고르는 항목이면 색 이름들. 두 번째 값이 있으면 0번은 그 이름이고 색은 1번부터
    pub fn colors(self) -> Option<(&'static [&'static str], Option<&'static str>)> {
        Some(match self {
            Field::Skin => (SKIN_COLORS, None),
            Field::Eyes => (EYE_COLORS, None),
            Field::EyeLeft => (EYE_COLORS, Some("오른쪽과 같게")),
            Field::HairColor => (HAIR_COLORS, None),
            Field::Streak | Field::HairTip => (HAIR_COLORS, Some("없음")),
            Field::BrowColor => (HAIR_COLORS, Some("기본")),
            Field::EyeShadow | Field::Lip => (MAKEUP_COLORS, Some("없음")),
            Field::GloveColor => (CLOTH_COLORS, Some("맨손")),
            Field::PatternColor => (CLOTH_COLORS, Some("저절로")),
            Field::OutfitColor
            | Field::BottomColor
            | Field::SockColor
            | Field::ShoeColor
            | Field::HeadColor
            | Field::GlassesColor
            | Field::BackColor
            | Field::TrimColor
            | Field::OuterColor
            | Field::JewelColor
            | Field::WingColor
            | Field::TailColor => (CLOTH_COLORS, None),
            _ => return None,
        })
    }

    /// 막대로 정도를 고르는 항목인지
    pub fn slides(self) -> bool {
        use Field::*;
        matches!(
            self,
            Height
                | Legs
                | HeadSize
                | Shoulders
                | Build
                | Waist
                | Arms
                | Neck
                | EyeSize
                | EyeHeight
                | EyeGap
                | EyeTilt
                | EyeLevel
                | BrowLevel
                | BrowTilt
                | MouthWidth
                | MouthLevel
                | NoseLevel
                | FaceWidth
                | Chin
                | Cheek
                | HairLength
                | HairVolume
                | ArmWidth
                | LegWidth
                | Hands
                | Feet
                | BrowGap
                | MouthHeight
                | NoseSize
                | Muscle
                | Fat
                | Belly
                | Torso
                | Ribs
                | Pelvis
                | Thigh
                | Calf
                | NeckWidth
                | ShoulderSlope
                | Deltoid
                | Traps
                | ChestDepth
                | Lats
                | BackDepth
                | WaistHeight
                | HipDepth
                | UpperArm
                | Elbow
                | ForearmWidth
                | WristWidth
                | ForearmLength
                | Knee
                | Ankle
                | ShinLength
                | Posture
                | Heads
                | Age
                | FaceLength
                | JawWidth
                | BrowThick
                | BrowLength
                | NoseBridge
                | EyeOuter
                | EyeInner
                | LidTop
                | LidBottom
                | ArmMuscle
                | ArmFat
                | ForearmShape
        )
    }
}

/// 막대의 자리(-7..=7) → 저장하는 번호 (0이 가운데가 되도록 번갈아 센다)
pub const fn step(at: i8) -> u8 {
    if at > 0 {
        at as u8 * 2 - 1
    } else {
        (-at) as u8 * 2
    }
}

/// 저장하는 번호 → 막대의 자리
pub const fn place(n: u8) -> i8 {
    if n % 2 == 1 {
        (n / 2 + 1) as i8
    } else {
        -((n / 2) as i8)
    }
}

/// 막대의 자리(-50..=50) → 저장하는 번호. 가운데는 늘 0이라 기본 모습과 같다
pub const fn at_percent(p: i8) -> u8 {
    if p == 0 { 0 } else { (p + REACH) as u8 + 15 }
}

/// 저장하는 번호 → 막대의 자리(-50..=50)
pub const fn percent(n: u8) -> i8 {
    if n >= 15 {
        (n - 15) as i8 - REACH
    } else {
        // 예전 칸은 가장 가까운 자리로 보인다
        let p = place(n) as i32 * 100 / 7;
        ((p + if p > 0 { 1 } else { -1 } * (p != 0) as i32) / 2) as i8
    }
}

impl Avatar {
    pub const fn get(&self, f: Field) -> u8 {
        self.0[f as usize]
    }

    pub const fn with(mut self, f: Field, v: u8) -> Self {
        self.0[f as usize] = v;
        self
    }

    pub const DEFAULT: Avatar = Avatar([0; FIELDS]);

    fn b(&self) -> usize {
        (self.get(Field::Body) as usize).min(1)
    }

    /// 모양을 고르는 항목의 선택지 (색 항목이면 빈 목록)
    pub fn choices(&self, f: Field) -> &'static [Choice] {
        match f {
            Field::Body => BODIES,
            Field::Figure => FIGURES,
            Field::Expression => EXPRESSIONS,
            Field::Blush => BLUSHES,
            Field::Mark => MARKS,
            Field::Beard => BEARDS,
            Field::EyeShape => EYE_SHAPES[self.b()],
            Field::Hair => HAIRS[self.b()],
            Field::Outfit => OUTFITS[self.b()],
            Field::Pattern | Field::BottomPattern => PATTERNS,
            Field::BottomLength => LENGTHS[self.b()],
            Field::Socks => SOCKS,
            Field::Shoes => SHOES,
            Field::Pupil => PUPILS,
            Field::HairAdd => HAIR_ADDS,
            Field::Outer => OUTERS,
            Field::Ears => EARS,
            Field::Necklace => NECKLACES,
            Field::Wings => WINGS,
            Field::Tail => TAILS,
            Field::Wrist => WRISTS,
            Field::Head => HEADS,
            Field::Glasses => GLASSES,
            Field::Back => BACKS,
            _ => &[],
        }
    }

    /// 단추를 놓는 차례. 새 머리는 번호로는 끝에 있지만 (저장한 외형을 지킨다) 남자에게는 앞에 보인다
    pub fn order(&self, f: Field) -> Vec<u8> {
        let mut all: Vec<u8> = (0..self.count(f)).collect();
        if f == Field::Hair && self.b() == 1 {
            const SHORT: [&str; 6] = ["dandy", "crop", "parted", "swept", "spiky", "wolf"];
            all.sort_by_key(|n| !SHORT.contains(&HAIRS[1][*n as usize].1));
        }
        all
    }

    /// 이 항목에서 고를 수 있는 수
    pub fn count(&self, f: Field) -> u8 {
        if f.slides() {
            return STEPS;
        }
        match f.colors() {
            Some(_) => self.named(f) + GRID_COLS * GRID_ROWS,
            None => self.choices(f).len() as u8,
        }
    }

    /// 색 항목에서 이름이 있는 색의 수 (그 뒤로는 색상표)
    pub fn named(&self, f: Field) -> u8 {
        f.colors().map_or(0, |(names, first)| {
            (names.len() + first.is_some() as usize) as u8
        })
    }

    /// 막대 항목에서 고른 정도 (-1 ~ 1)
    pub fn amount(&self, f: Field) -> f32 {
        match self.get(f) {
            n if n < 15 => place(n) as f32 / 7.0,
            n => percent(n) as f32 / REACH as f32,
        }
    }

    /// 없는 번호를 고친다 (망가진 저장값, 조작된 패킷)
    pub fn sanitized(mut self) -> Self {
        for f in Field::ALL {
            if self.get(f) >= self.count(f) {
                self.0[f as usize] = 0;
            }
        }
        self
    }

    /// n번째 선택의 이름
    pub fn name_of(&self, f: Field, n: u8) -> &'static str {
        if f.colors().is_some() && n >= self.named(f) {
            return "직접 고른 색";
        }
        match f.colors() {
            Some((names, Some(first))) => match n {
                0 => first,
                n => names.get(n as usize - 1).copied().unwrap_or(first),
            },
            Some((names, None)) => names.get(n as usize).copied().unwrap_or(names[0]),
            None => self.choices(f).get(n as usize).map_or("", |c| c.0),
        }
    }

    /// 지금 고른 부품의 이름 (모델에서 찾을 때)
    pub fn part(&self, f: Field) -> &'static str {
        self.choices(f)
            .get(self.get(f) as usize)
            .map_or("", |c| c.1)
    }

    /// n번째 선택에 필요한 물건 (없으면 누구나 고를 수 있다)
    pub fn needs(&self, f: Field, n: u8) -> Option<ItemId> {
        self.choices(f).get(n as usize).and_then(|c| c.2)
    }

    /// 고른다. 몸을 바꾸면 몸마다 다른 항목은 그 몸의 기본으로
    pub fn choose(&mut self, f: Field, n: u8) {
        if n >= self.count(f) {
            return;
        }
        let changed = self.get(f) != n;
        let eyes = self.part(Field::EyeShape);
        self.0[f as usize] = n;
        if f == Field::Body && changed {
            // 눈매는 놓인 차례만 다르다: 같은 것을 찾아 그대로 둔다
            let same = self
                .choices(Field::EyeShape)
                .iter()
                .position(|c| c.1 == eyes);
            self.0[Field::EyeShape as usize] = same.unwrap_or(0) as u8;
            for f in [Field::Hair, Field::Outfit, Field::BottomLength] {
                self.0[f as usize] = 0;
            }
        }
    }

    /// 갖고 있지 않은 옷·장신구는 기본으로 되돌린다
    pub fn allowed(self, has: impl Fn(ItemId) -> bool) -> Self {
        let mut a = self.sanitized();
        for f in Field::ALL {
            if a.needs(f, a.get(f)).is_some_and(|i| !has(i)) {
                a.0[f as usize] = 0;
            }
        }
        a
    }

    /// 이 물건을 입는다. 입고 있었으면 벗는다. (새 외형, 입었는지).
    /// 옷이 아니거나 이 몸에 맞지 않으면 None
    pub fn wear(self, item: ItemId) -> Option<(Self, bool)> {
        for f in [Field::Outfit, Field::Head, Field::Glasses, Field::Back] {
            let uses = |n: u8| self.needs(f, n) == Some(item);
            if uses(self.get(f)) {
                return Some((self.with(f, 0), false));
            }
            if let Some(n) = (0..self.count(f)).find(|n| uses(*n)) {
                return Some((self.with(f, n), true));
            }
        }
        None
    }

    /// 저장·전송용 바이트 (항목 순서대로)
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// 항목이 적거나 많은 다른 판의 바이트도 읽는다
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut a = Self::default();
        for (slot, b) in a.0.iter_mut().zip(bytes) {
            *slot = *b;
        }
        a.sanitized()
    }

    /// 외형의 도장: 같은 외형이면 같은 값 (스냅샷에 실어 바뀐 것을 알아챈다)
    pub fn tag(&self) -> u16 {
        // 자리마다 다른 홀수를 곱해 더한다: 항목 하나만 바뀌면 번호가 반드시 달라진다
        self.0.iter().zip(1u32..).fold(0u16, |h, (b, i)| {
            let odd = (i.wrapping_mul(0x9E37_79B1) >> 15) as u16 | 1;
            h.wrapping_add((*b as u16).wrapping_mul(odd))
        })
    }

    /// 비트로 묶던 옛 외형 (PC에 남은 캐릭터 카드)
    pub fn from_packed(v: u128) -> Self {
        const BITS: [u32; 31] = [
            1, 3, 3, 3, 4, 4, 3, 3, 4, 5, 5, 3, 5, 3, 2, 5, 3, 2, 5, 5, 4, 5, 1, 5, 2, 5, 3, 3, 3,
            3, 3,
        ];
        let mut at = 0;
        let mut a = Self::default();
        for (i, bits) in BITS.into_iter().enumerate() {
            let n = ((v >> at) & ((1 << bits) - 1)) as u8;
            at += bits;
            // 다섯 단계(보통, 아주 작게, 작게, 크게, 아주 크게)였던 항목은 막대 자리로
            a.0[i] = if Field::ALL[i].slides() {
                step([0, -7, -4, 4, 7].get(n as usize).copied().unwrap_or(0))
            } else {
                n
            };
        }
        a.sanitized()
    }

    /// 번호로 정하는 생김새 (아직 외형을 고르지 않은 사람)
    pub fn from_seed(i: u8) -> Self {
        let n = i as u32;
        let body = (n % 2) as u8;
        // 마을 사람들의 체형: 여러 몸이 고루 섞인다
        const FIGURE: [u8; 11] = [0, 8, 3, 2, 9, 4, 11, 5, 1, 12, 6];
        Self::default()
            .with(Field::Body, body)
            .with(Field::Hair, ((n / 2) % [3, 2][body as usize]) as u8)
            .with(Field::HairColor, ((n * 3 + n / 4) % 5) as u8)
            .with(Field::Skin, ((n / 2) % 3) as u8)
            .with(Field::OutfitColor, ((n / 3) % 9) as u8)
            .with(Field::Eyes, ((n * 5) % 8) as u8)
            .with(Field::Figure, FIGURE[(n * 7 / 2) as usize % FIGURE.len()])
    }

    /// 무작위 외형. 몸은 그대로 두고, 가진 것 안에서 어울리게 고른다
    pub fn random(self, seed: u64, has: impl Fn(ItemId) -> bool) -> Self {
        let mut rng = Rng::new(seed);
        let mut a = Self::default().with(Field::Body, self.get(Field::Body));
        for f in Field::ALL {
            // 늘 바꾸면 요란해지는 항목은 가끔만
            let often = match f {
                Field::Body | Field::Back | Field::Wings | Field::Tail | Field::Beard => 0.0,
                Field::Neck | Field::HeadSize | Field::Heads | Field::EyeGap | Field::EyeLevel => {
                    0.0
                }
                Field::Hands | Field::Feet | Field::BrowGap | Field::NoseSize => 0.0,
                Field::Muscle | Field::Fat | Field::Belly => 0.12,
                Field::EyeLeft => 0.06,
                Field::Streak | Field::Mark | Field::HairTip | Field::GloveColor => 0.15,
                Field::EyeShadow | Field::Lip | Field::Pupil | Field::Wrist => 0.25,
                Field::BrowColor | Field::PatternColor => 0.0,
                Field::Outer | Field::HairAdd | Field::Ears | Field::Necklace => 0.35,
                Field::Skin => 0.7,
                // 부위마다의 세밀한 막대는 가끔만 (모두 바뀌면 몸이 들쭉날쭉해진다)
                f if f as usize >= Field::ShoulderSlope as usize && f.slides() => 0.08,
                f if f.slides() => 0.4,
                Field::Pattern | Field::BottomPattern => 0.35,
                Field::Blush | Field::Expression | Field::EyeShape => 0.5,
                Field::Head | Field::Figure => 0.55,
                _ => 0.9,
            };
            if rng.chance(often) {
                a.0[f as usize] = if f.slides() {
                    // 가운데 가까이가 자주 나온다
                    step((rng.index(5) + rng.index(5)) as i8 - 4)
                } else if f.colors().is_some() {
                    // 어울리는 색은 이름 있는 색에 모여 있다
                    rng.index(a.named(f) as usize) as u8
                } else {
                    rng.index(a.count(f) as usize) as u8
                };
            }
        }
        a.allowed(has)
    }
}

/// 입는 물건인지
pub fn wearable(item: ItemId) -> bool {
    [0, 1].into_iter().any(|body| {
        Avatar::default()
            .with(Field::Body, body)
            .wear(item)
            .is_some()
    })
}

/// 스냅샷에 싣는 값: 외형의 도장과 주민 번호
pub fn resident_tag(avatar: Avatar, index: u8) -> u32 {
    avatar.tag() as u32 | (index as u32 + 1) << 16
}

/// 주민이면 번호
pub fn resident_index(tag: u32) -> Option<u8> {
    ((tag >> 16) as u8).checked_sub(1)
}

/// 추천 모습: (이름, 고른 것들). 단추 하나로 전체를 바꾼다
pub fn presets() -> Vec<(&'static str, Avatar)> {
    use Field::*;
    let make = |list: &[(Field, u8)]| {
        let mut a = Avatar::default();
        for (f, n) in list {
            a.choose(*f, *n);
        }
        a
    };
    vec![
        (
            "퇴근길 회사원",
            make(&[
                (Hair, 3),
                (HairColor, 1),
                (Age, at_percent(42)),
                (Heads, at_percent(38)),
                (Figure, 3),
                (Outfit, 11),
                (OutfitColor, 9),
                (Outer, 3),
                (OuterColor, 13),
                (BottomLength, 3),
                (BottomColor, 10),
                (Shoes, 2),
                (ShoeColor, 10),
                (Lip, 1),
                (Ears, 1),
            ]),
        ),
        (
            "동네 책방 주인",
            make(&[
                (Hair, 2),
                (HairColor, 2),
                (Age, at_percent(50)),
                (FaceLength, at_percent(12)),
                (Heads, at_percent(30)),
                (Figure, 4),
                (Glasses, 2),
                (GlassesColor, 13),
                (Outfit, 11),
                (OutfitColor, 14),
                (Outer, 1),
                (OuterColor, 13),
                (BottomLength, 4),
                (BottomColor, 11),
                (Shoes, 2),
                (ShoeColor, 13),
            ]),
        ),
        (
            "팀장님",
            make(&[
                (Body, 1),
                (Hair, 12),
                (EyeShape, 1),
                (HairColor, 1),
                (Age, at_percent(45)),
                (JawWidth, at_percent(20)),
                (BrowThick, at_percent(20)),
                (Heads, at_percent(40)),
                (Figure, 4),
                (Outfit, 0),
                (OutfitColor, 9),
                (TrimColor, 11),
                (Outer, 3),
                (OuterColor, 11),
                (BottomLength, 0),
                (BottomColor, 11),
                (Shoes, 2),
                (ShoeColor, 13),
            ]),
        ),
        (
            "카페 사장",
            make(&[
                (Body, 1),
                (Hair, 13),
                (EyeShape, 4),
                (HairColor, 2),
                (Age, at_percent(50)),
                (JawWidth, at_percent(35)),
                (BrowThick, at_percent(30)),
                (Beard, 1),
                (Heads, at_percent(35)),
                (Figure, 5),
                (Outfit, 11),
                (OutfitColor, 14),
                (Outer, 6),
                (OuterColor, 13),
                (BottomLength, 0),
                (BottomColor, 10),
                (Shoes, 2),
                (ShoeColor, 13),
            ]),
        ),
        (
            "벚꽃 산책",
            make(&[
                (Hair, 1),
                (HairColor, 6),
                (HairAdd, 11),
                (Eyes, 8),
                (Outfit, 5),
                (OutfitColor, 9),
                (TrimColor, 6),
                (BottomLength, 1),
                (BottomColor, 6),
                (Outer, 1),
                (OuterColor, 8),
                (Lip, 1),
                (Blush, 1),
                (Ears, 4),
                (JewelColor, 6),
            ]),
        ),
        (
            "바다 소년",
            make(&[
                (Body, 1),
                (Hair, 1),
                (HairColor, 16),
                (HairTip, 8),
                (Eyes, 5),
                (Outfit, 6),
                (BottomLength, 2),
                (BottomColor, 11),
                (Shoes, 1),
                (ShoeColor, 9),
                (Necklace, 3),
                (Figure, 2),
            ]),
        ),
        (
            "별을 보는 사람",
            make(&[
                (Hair, 1),
                (HairColor, 15),
                (HairTip, 19),
                (Pupil, 7),
                (Eyes, 7),
                (Outer, 5),
                (OuterColor, 11),
                (Head, 19),
                (HeadColor, 3),
                (BottomLength, 2),
                (BottomColor, 11),
                (Ears, 6),
                (JewelColor, 3),
                (Figure, 3),
            ]),
        ),
        (
            "숲의 마녀",
            make(&[
                (Hair, 5),
                (HairColor, 17),
                (Eyes, 3),
                (Head, 15),
                (HeadColor, 14),
                (Outfit, 11),
                (OutfitColor, 8),
                (Outer, 5),
                (OuterColor, 14),
                (BottomLength, 2),
                (BottomColor, 13),
                (Blush, 4),
                (Shoes, 2),
                (ShoeColor, 13),
            ]),
        ),
        (
            "도시 산책가",
            make(&[
                (Body, 1),
                (Hair, 1),
                (HairColor, 1),
                (Outfit, 11),
                (OutfitColor, 9),
                (Outer, 3),
                (OuterColor, 13),
                (BottomLength, 1),
                (BottomColor, 10),
                (Glasses, 2),
                (GlassesColor, 3),
                (Figure, 3),
                (Shoes, 2),
                (ShoeColor, 13),
                (Wrist, 1),
            ]),
        ),
        (
            "고양이 카페",
            make(&[
                (Hair, 0),
                (HairColor, 11),
                (Head, 6),
                (HeadColor, 13),
                (Eyes, 2),
                (Pupil, 3),
                (Outfit, 5),
                (Outer, 6),
                (OuterColor, 6),
                (BottomLength, 1),
                (BottomColor, 13),
                (Necklace, 2),
                (Tail, 1),
                (TailColor, 13),
            ]),
        ),
        (
            "꼬마 악마",
            make(&[
                (Hair, 4),
                (HairColor, 13),
                (Eyes, 9),
                (Head, 13),
                (HeadColor, 10),
                (Wings, 4),
                (WingColor, 15),
                (Outfit, 11),
                (OutfitColor, 10),
                (BottomLength, 1),
                (BottomColor, 1),
                (BottomPattern, 3),
                (Socks, 3),
                (Lip, 3),
                (Expression, 4),
            ]),
        ),
        (
            "하늘 천사",
            make(&[
                (Hair, 1),
                (HairColor, 10),
                (Eyes, 5),
                (Head, 14),
                (HeadColor, 3),
                (Wings, 1),
                (Outfit, 5),
                (BottomLength, 2),
                (BottomColor, 9),
                (Expression, 1),
                (Blush, 1),
                (Ears, 1),
            ]),
        ),
        (
            "운동 좋아",
            make(&[
                (Body, 1),
                (HairColor, 12),
                (Outfit, 12),
                (OutfitColor, 9),
                (TrimColor, 1),
                (BottomLength, 2),
                (BottomColor, 10),
                (Shoes, 1),
                (ShoeColor, 1),
                (Head, 9),
                (HeadColor, 1),
                (Figure, 2),
                (Expression, 1),
            ]),
        ),
        (
            "공방 기술자",
            make(&[
                (Hair, 7),
                (HairColor, 4),
                (Head, 16),
                (HeadColor, 13),
                (Outfit, 11),
                (OutfitColor, 8),
                (Outer, 4),
                (OuterColor, 13),
                (BottomLength, 3),
                (BottomColor, 14),
                (Shoes, 3),
                (ShoeColor, 13),
                (GloveColor, 14),
                (Mark, 3),
            ]),
        ),
        (
            "북쪽 전사",
            make(&[
                (Body, 1),
                (Figure, 6),
                (Hair, 2),
                (HairColor, 3),
                (Eyes, 5),
                (Outfit, 5),
                (OutfitColor, 13),
                (Outer, 5),
                (OuterColor, 1),
                (BottomLength, 0),
                (BottomColor, 13),
                (Shoes, 3),
                (ShoeColor, 13),
                (GloveColor, 14),
                (Mark, 5),
                (Expression, 4),
            ]),
        ),
        (
            "산골 대장장이",
            make(&[
                (Body, 1),
                (Figure, 10),
                (Hair, 1),
                (HairColor, 4),
                (Outfit, 11),
                (OutfitColor, 3),
                (Outer, 6),
                (OuterColor, 13),
                (BottomLength, 1),
                (BottomColor, 14),
                (Shoes, 3),
                (GloveColor, 13),
            ]),
        ),
        (
            "푸근한 빵집 주인",
            make(&[
                (Figure, 9),
                (Hair, 3),
                (HairColor, 2),
                (Outfit, 5),
                (OutfitColor, 1),
                (Outer, 6),
                (OuterColor, 9),
                (BottomLength, 2),
                (BottomColor, 13),
                (Blush, 1),
                (Expression, 1),
            ]),
        ),
        (
            "먼 길 나그네",
            make(&[
                (Body, 1),
                (Figure, 11),
                (Hair, 3),
                (HairColor, 10),
                (Eyes, 3),
                (Outfit, 11),
                (OutfitColor, 14),
                (Outer, 3),
                (OuterColor, 11),
                (BottomLength, 0),
                (BottomColor, 14),
                (Shoes, 3),
            ]),
        ),
        (
            "무도회의 밤",
            make(&[
                (Hair, 9),
                (HairColor, 2),
                (Head, 21),
                (HeadColor, 9),
                (Eyes, 7),
                (EyeShadow, 7),
                (Lip, 2),
                (Outfit, 5),
                (OutfitColor, 5),
                (TrimColor, 9),
                (BottomLength, 6),
                (BottomColor, 5),
                (Ears, 8),
                (Necklace, 8),
                (JewelColor, 9),
                (Wrist, 4),
                (GloveColor, 9),
                (Shoes, 4),
                (ShoeColor, 5),
                (Figure, 3),
            ]),
        ),
        (
            "붉은 장미",
            make(&[
                (Hair, 1),
                (HairColor, 1),
                (HairVolume, at_percent(20)),
                (Head, 17),
                (HeadColor, 15),
                (Eyes, 9),
                (EyeShadow, 2),
                (Lip, 3),
                (Outfit, 11),
                (OutfitColor, 10),
                (Outer, 1),
                (OuterColor, 15),
                (BottomLength, 6),
                (BottomColor, 15),
                (Ears, 7),
                (Necklace, 7),
                (JewelColor, 1),
                (GloveColor, 10),
                (Shoes, 4),
                (ShoeColor, 10),
                (Figure, 3),
            ]),
        ),
        (
            "달빛 연주자",
            make(&[
                (Hair, 2),
                (HairColor, 5),
                (HairTip, 16),
                (Head, 21),
                (HeadColor, 16),
                (Eyes, 5),
                (EyeShadow, 8),
                (Lip, 1),
                (Outfit, 5),
                (OutfitColor, 9),
                (TrimColor, 11),
                (Outer, 5),
                (OuterColor, 11),
                (BottomLength, 6),
                (BottomColor, 11),
                (Ears, 7),
                (Necklace, 4),
                (JewelColor, 16),
                (Shoes, 4),
                (ShoeColor, 9),
                (Figure, 2),
            ]),
        ),
        (
            "밤의 신사",
            make(&[
                (Body, 1),
                (Hair, 1),
                (HairColor, 1),
                (Eyes, 10),
                (Outfit, 0),
                (OutfitColor, 9),
                (TrimColor, 15),
                (Outer, 2),
                (OuterColor, 10),
                (BottomLength, 0),
                (BottomColor, 10),
                (Shoes, 2),
                (ShoeColor, 10),
                (Wrist, 1),
                (GloveColor, 9),
                (Figure, 11),
            ]),
        ),
        (
            "학자",
            make(&[
                (Body, 1),
                (Hair, 2),
                (HairColor, 5),
                (Glasses, 2),
                (GlassesColor, 3),
                (Outfit, 5),
                (OutfitColor, 8),
                (Outer, 1),
                (OuterColor, 14),
                (BottomLength, 0),
                (BottomColor, 13),
                (Shoes, 2),
                (ShoeColor, 13),
                (Figure, 2),
            ]),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_survives_the_wire() {
        for (i, f) in Field::ALL.into_iter().enumerate() {
            assert_eq!(f as usize, i, "Field::ALL의 순서");
        }
        for body in 0..2u8 {
            let base = Avatar::default().with(Field::Body, body);
            for f in Field::ALL {
                for n in 0..base.count(f) {
                    let mut a = base;
                    a.choose(f, n);
                    assert_eq!(a.get(f), n);
                    assert!(!a.name_of(f, n).is_empty() || f.slides(), "{f:?} {n}");
                    assert_eq!(Avatar::from_bytes(a.bytes()), a, "{f:?}");
                    if n > 0 && f != Field::Body {
                        assert_ne!(a.tag(), base.tag(), "{f:?} {n}");
                    }
                }
            }
        }
        for i in 0..=255 {
            let a = Avatar::from_seed(i);
            assert_eq!(a, a.sanitized());
            assert_eq!(
                resident_index(resident_tag(a, i.min(200))),
                Some(i.min(200))
            );
            assert_eq!(resident_index(a.tag() as u32), None);
            // 망가진 값도 고쳐 읽는다
            Avatar::from_bytes(&[i; FIELDS + 5]);
            Avatar::from_packed(u128::MAX - i as u128);
        }
        assert_eq!(Avatar::from_bytes(&[]), Avatar::default());
        for at in -7..=7 {
            assert_eq!(place(step(at)), at);
        }
        for p in -REACH..=REACH {
            let a = Avatar::default().with(Field::Legs, at_percent(p));
            assert_eq!(percent(at_percent(p)), p);
            assert_eq!(a.amount(Field::Legs), p as f32 / 50.0);
        }
        assert_eq!(at_percent(0), 0, "가운데는 기본 모습");
        assert_eq!((percent(step(7)), percent(step(-7))), (50, -50));
        assert_eq!((percent(step(4)), percent(step(-1))), (29, -7));
    }

    #[test]
    fn old_cards_keep_their_looks() {
        // 몸 1, 키 "아주 크게"(4), 피부 3, 머리 색 7
        let v = 1u128 | 4 << 1 | 3 << 4 | 7 << 28;
        let a = Avatar::from_packed(v);
        assert_eq!(
            (
                a.get(Field::Body),
                a.get(Field::Skin),
                a.get(Field::HairColor)
            ),
            (1, 3, 7)
        );
        assert_eq!(a.amount(Field::Height), 1.0);
    }

    #[test]
    fn presets_are_free_and_different() {
        let all = presets();
        for (name, a) in &all {
            assert_eq!(a.allowed(|_| false), *a, "{name}에 파는 물건이 있다");
        }
        let mut tags: Vec<_> = all.iter().map(|(_, a)| a.tag()).collect();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), all.len());
    }

    /// 몸을 바꿔도 고른 눈매는 그대로고, 단추 차례에는 모든 머리가 한 번씩 있다
    #[test]
    fn both_bodies_share_eyes_and_hair() {
        for n in 0..Avatar::DEFAULT.count(Field::EyeShape) {
            let mut a = Avatar::DEFAULT.with(Field::EyeShape, n);
            let part = a.part(Field::EyeShape);
            for body in [1, 0] {
                a.choose(Field::Body, body);
                assert_eq!(a.part(Field::EyeShape), part);
            }
        }
        for body in 0..2 {
            let a = Avatar::DEFAULT.with(Field::Body, body);
            let mut order = a.order(Field::Hair);
            assert_eq!(order[0], 0);
            order.sort_unstable();
            assert_eq!(order, (0..a.count(Field::Hair)).collect::<Vec<_>>());
        }
        let ends: Vec<_> = GROUPS.iter().map(|g| g.2).collect();
        let starts: Vec<_> = GROUPS.iter().map(|g| g.1).collect();
        assert_eq!(starts[0], 0);
        assert_eq!(starts[1..], ends[..4]);
        assert_eq!(ends[4], TABS.len());
    }

    #[test]
    fn every_field_is_on_exactly_one_tab() {
        for f in Field::ALL {
            let n = TABS.iter().filter(|(_, fs)| fs.contains(&f)).count();
            assert_eq!(n, 1, "{f:?}");
        }
    }

    #[test]
    fn clothes_must_be_owned() {
        let (a, on) = Avatar::default().wear(items::SWEATER).unwrap();
        assert!(on);
        assert_eq!(a.part(Field::Outfit), "sweater");
        assert_eq!(a.allowed(|_| false).get(Field::Outfit), 0);
        assert_eq!(a.allowed(|i| i == items::SWEATER), a);
        let (off, on) = a.wear(items::SWEATER).unwrap();
        assert!(!on);
        assert_eq!(off.get(Field::Outfit), 0, "다시 쓰면 벗는다");
        assert!(a.wear(items::HOODIE).is_some(), "옷은 두 몸이 함께 입는다");
        assert!(wearable(items::HOODIE) && !wearable(items::COFFEE));
        // 장식은 자리마다 따로라 함께 할 수 있다
        let (b, _) = a.wear(items::GLASSES).unwrap();
        let (b, _) = b.wear(items::BERET).unwrap();
        let (b, _) = b.wear(items::SCARF).unwrap();
        assert_eq!(
            (
                b.part(Field::Glasses),
                b.part(Field::Head),
                b.part(Field::Back)
            ),
            ("glasses", "beret", "scarf")
        );
    }

    #[test]
    fn random_looks_only_use_what_you_have() {
        for seed in 0..300 {
            let body = Avatar::default().with(Field::Body, (seed % 2) as u8);
            let a = body.random(seed, |_| false);
            assert_eq!(a, a.allowed(|_| false));
            assert_eq!(a.get(Field::Body), body.get(Field::Body));
        }
    }
}
