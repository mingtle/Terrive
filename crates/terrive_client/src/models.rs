//! Blender로 만든 모델(.glb)을 불러와 그릴 조각(Part)으로 바꾼다.
//!
//! 모델 파일은 tools/blender/props.py가 만든다 (우리 오리지널 에셋).
//! 물체 이름 규칙: "light" → 밤에 켜지는 불, "window" → 밤에 일부 켜지는 창,
//! "noline" → 외곽선 없음, "tint" → 게임이 색을 바꿔 칠함.
//!
//! 같은 색·같은 규칙의 조각들은 불러올 때 메시 하나로 합친다.
//! 모델 하나가 수십 조각이어도 그리기 호출은 재질 수만큼만 든다.

use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, Renderer, Rgb, Surface, load_glb, load_glb_markers};
use terrive_shared::avatar::Field;
use terrive_shared::components::Emote;
use terrive_shared::map::FurnitureKind;

use crate::components::{NightLight, Part};
use crate::skeleton::{BONE_COUNT, Bone};
use terrive_render::Material;

mod boutique;
mod clay;
mod hair;
mod hands;
mod seam;
pub mod tailor;

pub use boutique::bow;

const STREET_LAMP: &[u8] = include_bytes!("../../../assets/models/street_lamp.glb");
const FISH_STALL: &[u8] = include_bytes!("../../../assets/models/fish_stall.glb");
const SEED_STALL: &[u8] = include_bytes!("../../../assets/models/seed_stall.glb");
const CHARACTER: &[u8] = include_bytes!("../../../assets/models/character.glb");
/// 내 캐릭터: 만화풍 세일러복 소녀 (tools/characters/anime_girl.py가 만들고 내보냄)
const GIRL_A: &[u8] = include_bytes!("../../../assets/models/girl_a.glb");
/// 주인공과 같은 틀로 만든 남자 (tools/characters/anime_girl.py, CHAR=boy)
const BOY_A: &[u8] = include_bytes!("../../../assets/models/boy_a.glb");
/// 마을 사람들 (Kenney Mini Characters, CC0 → tools/blender/kenney_characters.py로 바꿈)
const PEOPLE: [(&str, &[u8]); 12] = [
    (
        "female-a",
        include_bytes!("../../../assets/models/people/female-a.glb"),
    ),
    (
        "female-b",
        include_bytes!("../../../assets/models/people/female-b.glb"),
    ),
    (
        "female-c",
        include_bytes!("../../../assets/models/people/female-c.glb"),
    ),
    (
        "female-d",
        include_bytes!("../../../assets/models/people/female-d.glb"),
    ),
    (
        "female-e",
        include_bytes!("../../../assets/models/people/female-e.glb"),
    ),
    (
        "female-f",
        include_bytes!("../../../assets/models/people/female-f.glb"),
    ),
    (
        "male-a",
        include_bytes!("../../../assets/models/people/male-a.glb"),
    ),
    (
        "male-b",
        include_bytes!("../../../assets/models/people/male-b.glb"),
    ),
    (
        "male-c",
        include_bytes!("../../../assets/models/people/male-c.glb"),
    ),
    (
        "male-d",
        include_bytes!("../../../assets/models/people/male-d.glb"),
    ),
    (
        "male-e",
        include_bytes!("../../../assets/models/people/male-e.glb"),
    ),
    (
        "male-f",
        include_bytes!("../../../assets/models/people/male-f.glb"),
    ),
];
const GRASS_TUFT: &[u8] = include_bytes!("../../../assets/models/grass_tuft.glb");
const FENCE: &[u8] = include_bytes!("../../../assets/models/fence.glb");
const STEPPING_STONE: &[u8] = include_bytes!("../../../assets/models/stepping_stone.glb");

/// 가구 모델: 종류, 파일, 만든 크기 (가로, 세로). props.py와 같은 크기여야 한다.
const FURNITURE: [(FurnitureKind, &str, &[u8], f32, f32); 11] = [
    (
        FurnitureKind::Desk,
        "desk",
        include_bytes!("../../../assets/models/desk.glb"),
        1.8,
        0.9,
    ),
    (
        FurnitureKind::Chair,
        "chair",
        include_bytes!("../../../assets/models/chair.glb"),
        0.6,
        0.6,
    ),
    (
        FurnitureKind::MeetingTable,
        "meeting_table",
        include_bytes!("../../../assets/models/meeting_table.glb"),
        4.0,
        1.6,
    ),
    (
        FurnitureKind::Counter,
        "counter",
        include_bytes!("../../../assets/models/counter.glb"),
        3.0,
        0.8,
    ),
    (
        FurnitureKind::Sofa,
        "sofa",
        include_bytes!("../../../assets/models/sofa.glb"),
        2.2,
        0.9,
    ),
    (
        FurnitureKind::Table,
        "table",
        include_bytes!("../../../assets/models/table.glb"),
        1.4,
        0.9,
    ),
    (
        FurnitureKind::Rug,
        "rug",
        include_bytes!("../../../assets/models/rug.glb"),
        2.4,
        1.6,
    ),
    (
        FurnitureKind::Lamp,
        "lamp",
        include_bytes!("../../../assets/models/lamp.glb"),
        0.5,
        0.5,
    ),
    (
        FurnitureKind::Bookshelf,
        "bookshelf",
        include_bytes!("../../../assets/models/bookshelf.glb"),
        1.2,
        0.4,
    ),
    (
        FurnitureKind::Bed,
        "bed",
        include_bytes!("../../../assets/models/bed.glb"),
        1.4,
        2.1,
    ),
    (
        FurnitureKind::Plant,
        "plant",
        include_bytes!("../../../assets/models/plant.glb"),
        0.7,
        0.7,
    ),
];

/// 불러온 모델 하나. 비어 있으면(파일이 잘못됐으면) 기본 도형으로 그린다.
#[derive(Debug, Clone, Default)]
pub struct Asset {
    parts: Vec<Part>,
    /// 게임이 색을 바꿔 칠하는 조각 번호
    tint: Vec<usize>,
}

impl Asset {
    pub fn parts(&self) -> Option<Vec<Part>> {
        (!self.parts.is_empty()).then(|| self.parts.clone())
    }

    /// "tint" 조각을 이 색으로 칠한 조각들
    pub fn tinted(&self, color: Rgb) -> Option<Vec<Part>> {
        let mut parts = self.parts()?;
        for &i in &self.tint {
            parts[i].color = color;
        }
        Some(parts)
    }
}

/// 사람마다 다르게 칠하는 부위
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    /// 게임이 정하는 색 하나 (의자 천 등)
    Any,
    Skin,
    Outfit,
    Pants,
    Hat,
    /// 머리카락
    Hair,
    /// 머리 가닥 몇 개 (브리지)
    Streak,
    /// 눈동자 (캐릭터의 왼쪽인지)
    Eye {
        left: bool,
    },
    /// 다리 살 (타이츠를 신으면 양말 색)
    Leg,
    Sock,
    Shoe,
    /// 눈썹
    Brow,
    /// 이 항목에서 고른 색으로 (밝기 %)
    Dye(Field, u8),
    /// 화장: 이 항목의 색을 살색에 섞는 정도 (%)
    Makeup(Field, u8),
    /// 볼 화장: 살색에 섞는 정도 (%)
    Blush(u8),
    Glasses,
    Scarf,
    Backpack,
    /// 건물 벽 색
    Wall,
    /// 건물 지붕 색
    Roof,
}

/// 캐릭터 부위 중 게임이 따로 움직이거나 골라 쓰는 것
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Feature {
    #[default]
    None,
    /// 눈과 반짝이: 깜빡일 때 납작해진다
    Blink,
    /// 모자 방울: 움직임에 따라 흔들린다
    Pompom,
    /// 다문 입 (평소)
    MouthSmile,
    /// 벌린 입 (신날 때)
    MouthOpen,
    Glasses,
    Scarf,
    Backpack,
    /// 표정 하나의 얼굴 그림 (그 표정일 때만 그린다). blink: 깜빡이는 뜬 눈
    Face {
        expr: crate::expression::Expression,
        blink: bool,
    },
    /// 손 모양 하나 (그 모양일 때만 그린다)
    Hand(HandShape),
    /// 머리 모양 하나 (HAIR_STYLES의 번호, 사람마다 하나만 그린다)
    HairStyle(u8),
    /// 옷 한 벌 (OUTFIT_STYLES의 번호, 사람마다 한 벌만 그린다)
    Outfit(u8),
    /// 반팔 소매 (팔만. 위팔 가운데에서 끝난다), 그때 드러나는 맨팔 전체, 긴소매 속의 맨팔
    ShortSleeve(u8),
    BareArm,
    SleevedArm,
    /// 치마 속에 넣어 입은 윗옷과 겉옷의 몸판 (바지에는 골반까지 내려오는 것을 그린다)
    TuckedOutfit(u8),
    TuckedOuter(u8),
    /// 셔츠 깃
    Collar,
    /// 옷에 달린 리본·넥타이·끈
    Trim(u8),
    /// 아래옷 (avatar의 부품 이름)
    Bottom(&'static str),
    /// 다리 살 (긴 바지를 입으면 감춘다)
    Bare,
    /// 치마 안에 늘 입는 속바지
    Under,
    /// 이 항목에서 이 번호를 고르면 걸치는 것 (겉옷, 신발, 장신구…)
    Pick(Field, u8),
    /// 이 항목에서 색을 고르면 그리는 화장
    Paint(Field),
    /// 눈동자 속 그림 (그 표정일 때만)
    Pupil {
        expr: crate::expression::Expression,
        kind: u8,
    },
    /// 양말: 0 발목까지, 1 정강이, 2 허벅지
    Sock(u8),
    /// 볼 화장, 얼굴 장식 (avatar의 번호)
    Blush(u8),
    Mark(u8),
}

impl Feature {
    /// 넣어 입은 옷도 같은 옷으로 친다 (색과 무늬를 고를 때)
    pub fn garment(self) -> Feature {
        match self {
            Feature::TuckedOutfit(i) | Feature::ShortSleeve(i) => Feature::Outfit(i),
            Feature::TuckedOuter(n) => Feature::Pick(Field::Outer, n),
            f => f,
        }
    }
}

/// 머리 모양 이름 (모델의 `opt_hair_<이름>`): 단발 · 긴 생머리 · 포니테일 · 남자 짧은 머리 · 남자 덮은 머리
/// 뒤의 다섯은 boutique.rs가 만든다
pub const HAIR_STYLES: [&str; 16] = [
    "bob", "long", "pony", "short", "mid", "bun", "twin", "braid", "odango", "cap", "crop",
    "dandy", "parted", "swept", "spiky", "wolf",
];
/// 바지 위로 골반까지 내려오는 겉옷 (치마를 입으면 허리에서 끝난다)
pub const LONG_OUTERS: [&str; 3] = ["cardigan", "jacket", "gilet"];
/// 옷 종류 이름 (모델의 `opt_outfit_<이름>`): 세일러복 · 스웨터 차림 · 남자 교복 셔츠 · 후드티
pub const OUTFIT_STYLES: [&str; 4] = ["sailor", "sweater", "shirt", "hoodie"];

/// 손 모양. 앞의 셋은 모델에 들어 있고 (`hand_<이름>`), 나머지는 hands.rs가 빚는다
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HandShape {
    /// 살짝 오므린 편 손 (평소)
    #[default]
    Open,
    /// 주먹 (달릴 때)
    Fist,
    /// 막대를 쥔 손 (낚싯대, 벽 잡기)
    Grip,
    /// 손가락을 벌려 활짝 편 손 (손 흔들기, 손 들기)
    Palm,
    /// 손가락을 붙여 곧게 편 손 (경례, 박수)
    Flat,
    /// 엄지만 세운 주먹 (최고)
    Thumb,
    /// 검지만 뻗은 주먹 (가리키기)
    Point,
    /// 엄지와 검지로 턱을 받치는 손 (생각하기)
    Chin,
}

impl HandShape {
    /// 모델 파일에 들어 있는 것
    pub const BUNDLED: [HandShape; 3] = [HandShape::Open, HandShape::Fist, HandShape::Grip];
    /// hands.rs가 빚는 것
    pub const SCULPTED: [HandShape; 5] = [
        HandShape::Palm,
        HandShape::Flat,
        HandShape::Thumb,
        HandShape::Point,
        HandShape::Chin,
    ];

    pub fn name(self) -> &'static str {
        match self {
            HandShape::Open => "open",
            HandShape::Fist => "fist",
            HandShape::Grip => "grip",
            HandShape::Palm => "palm",
            HandShape::Flat => "flat",
            HandShape::Thumb => "thumb",
            HandShape::Point => "point",
            HandShape::Chin => "chin",
        }
    }

    /// 지금 동작에 맞는 [왼손, 오른손]
    pub fn for_motion(blend: &crate::skeleton::Blend) -> [HandShape; 2] {
        use HandShape::*;
        if blend.climb > 0.5 || blend.fish > 0.5 {
            return [Grip; 2];
        }
        if blend.wave > 0.5 {
            return [Open, Palm];
        }
        if blend.clap > 0.5 {
            return [Flat; 2];
        }
        if blend.emote > 0.5
            && let Some((e, _)) = blend.emote_now
        {
            return match e {
                Emote::Salute => [Flat; 2],
                Emote::ThumbsUp => [Open, Thumb],
                Emote::Point => [Open, Point],
                Emote::Think => [Open, Chin],
                Emote::Cheer | Emote::StepDance => [Fist; 2],
                Emote::HandsUp | Emote::SwayDance | Emote::Stretch => [Palm; 2],
                Emote::Heart => [Flat; 2],
                _ => [Open; 2],
            };
        }
        let still = blend.prone + blend.vault + blend.dance + blend.resting() + blend.air > 0.5;
        if blend.speed > 3.5 && !still {
            [Fist; 2]
        } else {
            [Open; 2]
        }
    }
}

impl Feature {
    fn of(name: &str) -> Self {
        if let Some(i) = name
            .split_once("opt_outfit_")
            .and_then(|(_, rest)| OUTFIT_STYLES.iter().position(|s| rest.starts_with(s)))
        {
            Feature::Outfit(i as u8)
        } else if let Some(i) = name
            .split_once("opt_hair_")
            .and_then(|(_, rest)| HAIR_STYLES.iter().position(|s| rest.starts_with(s)))
        {
            Feature::HairStyle(i as u8)
        } else if let Some(shape) = HandShape::BUNDLED
            .into_iter()
            .find(|h| name.contains(&format!("hand_{}_", h.name())))
        {
            Feature::Hand(shape)
        } else if let Some(expr) = crate::expression::Expression::from_part_name(name) {
            Feature::Face {
                expr,
                blink: name.contains("blink"),
            }
        } else if name.contains("blink") {
            Feature::Blink
        } else if name.contains("pompom") {
            Feature::Pompom
        } else if name.contains("mouth_smile") {
            Feature::MouthSmile
        } else if name.contains("mouth_open") {
            Feature::MouthOpen
        } else if name.contains("acc_glasses") {
            Feature::Glasses
        } else if name.contains("acc_scarf") {
            Feature::Scarf
        } else if name.contains("acc_backpack") {
            Feature::Backpack
        } else {
            Feature::None
        }
    }
}

/// 캐릭터 부위 하나: 붙은 뼈, 조각, 칠하는 방식, 따로 다루는 부위
#[derive(Debug, Clone, Copy)]
pub struct RigPart {
    /// 주로 따르는 뼈 (화면 밖 고르기). 정점마다 따르는 뼈는 메시의 스킨에 있다
    pub bone: Bone,
    pub part: Part,
    pub tint: Option<Tint>,
    pub feature: Feature,
}

/// 뼈대가 있는 캐릭터 모델
#[derive(Debug, Clone)]
pub struct CharacterRig {
    pub parts: Vec<RigPart>,
    /// 관절 위치 (모델 좌표, 서 있는 기본 자세)
    pub pivots: [Vec3; BONE_COUNT],
    /// 머리 꼭대기 높이 (이름표 자리)
    pub height: f32,
    /// 얼굴 막대와 날개·꼬리가 움직일 뼈를 둘 자리
    pub marks: crate::face::Marks,
    /// 두 눈 가운데 (깜빡일 때 이 높이를 중심으로 납작해진다)
    pub eye_center: Vec3,
    /// 사람마다 다르게 칠하는 부위(tint)를 어떻게 칠할지
    pub paint: Paint,
    /// 머리 모양마다 정수리 옆이 단발보다 부푼 정도 (1이면 같다): 머리띠와 모자가 파묻히지 않게
    pub puff: Vec<f32>,
    /// 이 모델에 든 머리 모양들 (HAIR_STYLES 번호, 첫째가 기본)
    pub hair_styles: Vec<u8>,
    /// 이 모델에 든 옷 종류들 (OUTFIT_STYLES 번호, 첫째가 기본)
    pub outfits: Vec<u8>,
}

/// 캐릭터 모델을 칠하는 방식
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Paint {
    /// tint 부위는 그 사람의 색 그대로 (마을 사람 모델)
    #[default]
    Look,
    /// 모델의 색을 그 사람의 색 쪽으로 바꿔 칠한다 (주인공 모델로 그리는 마을 사람)
    Recolor,
}

impl Default for CharacterRig {
    fn default() -> Self {
        Self {
            parts: Vec::new(),
            pivots: crate::skeleton::default_pivots(),
            height: 2.0,
            marks: Default::default(),
            eye_center: Vec3::new(0.0, 1.41, 0.385),
            paint: Paint::Look,
            hair_styles: Vec::new(),
            puff: vec![1.0; HAIR_STYLES.len()],
            outfits: Vec::new(),
        }
    }
}

impl CharacterRig {
    /// 모델 안의 "pivot__뼈" 표시점을 관절 자리로 쓴다 (팔꿈치·무릎까지 나뉜 모델)
    fn read_pivots(&mut self, bytes: &[u8]) {
        let Ok(markers) = load_glb_markers(bytes) else {
            return;
        };
        for (name, at) in markers {
            if let Some(bone) = name.strip_prefix("pivot__").and_then(Bone::from_name) {
                self.pivots[bone.index()] = at;
            }
        }
    }

    /// 부위 모양으로 관절 자리를 정한다 (팔·다리가 한 덩어리인 모델용):
    /// 몸통·머리는 아래 가운데, 팔은 위쪽 몸 가까이, 다리는 위 가운데. 아래팔·정강이는 팔다리 가운데.
    fn fit_pivots(&mut self, bounds: &[(Bone, Vec3, Vec3)]) {
        let span = |bone: Bone| {
            bounds.iter().filter(|(b, ..)| *b == bone).fold(
                None,
                |acc: Option<(Vec3, Vec3)>, (_, lo, hi)| {
                    Some(match acc {
                        None => (*lo, *hi),
                        Some((a, b)) => (
                            Vec3::new(a.x.min(lo.x), a.y.min(lo.y), a.z.min(lo.z)),
                            Vec3::new(b.x.max(hi.x), b.y.max(hi.y), b.z.max(hi.z)),
                        ),
                    })
                },
            )
        };
        let mid = |lo: Vec3, hi: Vec3| (lo + hi) * 0.5;
        if let Some((lo, hi)) = span(Bone::Chest) {
            let p = Vec3::new(0.0, lo.y + 0.02, mid(lo, hi).z);
            self.pivots[Bone::Hips.index()] = p;
            self.pivots[Bone::Chest.index()] = p + Vec3::Y * 0.05;
        }
        if let Some((lo, hi)) = span(Bone::Head) {
            self.pivots[Bone::Head.index()] = Vec3::new(0.0, lo.y, mid(lo, hi).z);
            self.height = hi.y;
        }
        for (arm, fore) in [(Bone::ArmL, Bone::ForearmL), (Bone::ArmR, Bone::ForearmR)] {
            if let Some((lo, hi)) = span(arm) {
                let c = mid(lo, hi);
                let inner = if c.x > 0.0 { lo.x } else { hi.x };
                let x = inner + (c.x - inner) * 0.6;
                self.pivots[arm.index()] = Vec3::new(x, hi.y - (hi.x - lo.x) * 0.45, c.z);
                self.pivots[fore.index()] = c;
            }
        }
        for (thigh, shin) in [(Bone::ThighL, Bone::ShinL), (Bone::ThighR, Bone::ShinR)] {
            if let Some((lo, hi)) = span(thigh) {
                let c = mid(lo, hi);
                self.pivots[thigh.index()] = Vec3::new(c.x, hi.y, c.z);
                self.pivots[shin.index()] = c;
            }
        }
    }
}

/// 불러온 모델들
#[derive(Default, Clone)]
pub struct Models {
    pub character: Option<CharacterRig>,
    /// 마을 사람 모델 여럿 (사람마다 하나를 고른다)
    pub people: Vec<CharacterRig>,
    /// 주인공 모델을 사람마다 바꿔 칠하는 마을 사람용
    pub townsgirl: Option<CharacterRig>,
    /// 남자 마을 사람용 (같은 만화풍 남자 모델을 사람마다 바꿔 칠한다)
    pub townsboy: Option<CharacterRig>,
    /// 머리 장식
    pub gear: Vec<crate::gear::Gear>,
    pub grass_tuft: Asset,
    pub bush: Asset,
    pub bush_flowers: Asset,
    pub fence: Asset,
    pub stepping_stone: Asset,
    pub street_lamp: Asset,
    pub fish_stall: Asset,
    pub seed_stall: Asset,
    furniture: Vec<(FurnitureKind, Asset, f32, f32)>,
}

impl Models {
    pub fn upload(renderer: &mut Renderer) -> Self {
        let mut groups = [("girl_a", GIRL_A), ("boy_a", BOY_A)]
            .map(|(label, bytes)| read_groups(label, bytes).unwrap_or_default());
        let [girl, boy] = &mut groups;
        let [girl_marks, boy_marks] = tailor::fit(girl, boy);
        let [girl, boy] = groups;
        let mut person = |groups: tailor::Groups, bytes, marks| {
            let hair = hair_sides(&groups);
            build_rig(renderer, groups).map(|(mut r, bounds)| {
                r.fit_pivots(&bounds);
                r.read_pivots(bytes);
                r.paint = Paint::Recolor;
                r.marks = marks;
                r.puff = puffs(&hair, r.height, r.eye_center.y);
                r
            })
        };
        let townsgirl = person(girl, GIRL_A, girl_marks);
        let townsboy = person(boy, BOY_A, boy_marks);
        let people: Vec<_> = PEOPLE
            .iter()
            .filter_map(|(label, bytes)| {
                let (mut r, bounds) = rig(renderer, label, bytes)?;
                r.fit_pivots(&bounds);
                Some(r)
            })
            .collect();
        Self {
            character: rig(renderer, "character", CHARACTER).map(|(r, _)| r),
            townsgirl,
            townsboy,
            gear: crate::gear::upload(renderer),
            people,
            grass_tuft: asset(renderer, "grass_tuft", GRASS_TUFT),
            // 덤불은 사진 잎 카드로 (trees.rs)
            bush: leaf_bush(renderer, 0x6275_7368, [0.9, 1.0, 0.85]),
            bush_flowers: leaf_bush(renderer, 0x666c_7772, [1.05, 1.0, 0.8]),
            fence: asset(renderer, "fence", FENCE),
            stepping_stone: asset(renderer, "stepping_stone", STEPPING_STONE),
            street_lamp: asset(renderer, "street_lamp", STREET_LAMP),
            fish_stall: asset(renderer, "fish_stall", FISH_STALL),
            seed_stall: asset(renderer, "seed_stall", SEED_STALL),
            furniture: FURNITURE
                .iter()
                .map(|&(kind, label, bytes, w, d)| (kind, asset(renderer, label, bytes), w, d))
                .collect(),
        }
    }

    /// 가구 조각. 자리 크기가 모델과 다르면 가로·세로로 늘려 맞춘다.
    pub fn furniture(
        &self,
        kind: FurnitureKind,
        width: f32,
        depth: f32,
        tint: Rgb,
    ) -> Option<Vec<Part>> {
        let (_, asset, w, d) = self.furniture.iter().find(|(k, ..)| *k == kind)?;
        let mut parts = asset.tinted(tint)?;
        let (sx, sz) = (width / w, depth / d);
        if (sx - 1.0).abs() > 0.01 || (sz - 1.0).abs() > 0.01 {
            let scale = Mat4::from_scale(Vec3::new(sx, 1.0, sz));
            for p in &mut parts {
                p.local = scale * p.local;
            }
        }
        Some(parts)
    }
}

/// 합칠 수 있는 조각인지 가르는 열쇠: 색, 외곽선, 밤 불빛, 색 바꾸기
#[derive(Clone, Copy, PartialEq)]
struct Look {
    color: Rgb,
    outline: bool,
    night: NightLight,
    tint: Option<Tint>,
    surface: Surface,
    /// 캐릭터 부위가 붙은 뼈
    bone: Option<Bone>,
    /// 관절 둘레가 함께 휘는 두 번째 뼈 (이름의 "bend_<뼈>")
    bend: Option<Bone>,
    feature: Feature,
    material: Material,
}

fn look_of(full: &str, color: Rgb) -> Look {
    // 성질은 "부품__설명"의 설명에서 읽는다 (부품 이름이 성질을 바꾸지 않게)
    let name = full.split_once("__").map_or(full, |(_, desc)| desc);
    Look {
        color,
        outline: !name.contains("noline"),
        night: if name.contains("light") {
            NightLight::Lamp
        } else if name.contains("window") {
            NightLight::Window
        } else {
            NightLight::None
        },
        tint: if name.contains("acc_glasses") {
            Some(Tint::Glasses)
        } else if name.contains("acc_scarf") {
            Some(Tint::Scarf)
        } else if name.contains("acc_backpack") {
            Some(Tint::Backpack)
        } else if name.contains("tint_skin") || name.contains("face_mat_skin") {
            Some(Tint::Skin)
        } else if name.contains("tint_outfit") {
            Some(Tint::Outfit)
        } else if name.contains("tint_pants") {
            Some(Tint::Pants)
        } else if name.contains("tint_hat") {
            Some(Tint::Hat)
        } else if name.contains("tint_hair") {
            Some(Tint::Hair)
        } else if name.contains("tint_wall") {
            Some(Tint::Wall)
        } else if name.contains("tint_roof") {
            Some(Tint::Roof)
        } else if name.contains("tint") {
            Some(Tint::Any)
        } else {
            None
        },
        bone: Bone::from_name(full),
        bend: name
            .split_once("bend_")
            .and_then(|(_, rest)| Bone::from_prefix(rest)),
        feature: Feature::of(name),
        material: material_of(name),
        surface: if name.contains("leaves") || name.contains("sway") {
            Surface::Foliage
        } else if name.contains("awning") || name.contains("scallop") || name.contains("cloth") {
            Surface::Cloth
        } else if name.contains("water") {
            Surface::Water
        } else if name.contains("fine") {
            Surface::Fine
        } else {
            Surface::Solid
        },
    }
}

/// 물체 이름의 "mat_<재질>"로 텍스처 재질을 고른다 (예: "wall_mat_plaster")
fn material_of(name: &str) -> Material {
    let Some((_, rest)) = name.split_once("mat_") else {
        return Material::Plain;
    };
    let key = rest.split(['_', '.']).next().unwrap_or("");
    Material::TEXTURED
        .into_iter()
        .chain([Material::Skin, Material::Hair])
        .find(|m| m.file_name() == key)
        .unwrap_or(Material::Plain)
}

/// Blender 재질 이름으로 사진 재질을 고른다 (props.py의 재질 이름들)
fn material_from_blender(name: &str) -> Material {
    // Blender가 같은 이름을 다시 쓰면 "wood.001"처럼 붙인다
    let name = name.split('.').next().unwrap_or("");
    match name {
        "wood" | "plank" | "post" | "crate" | "slat" | "counter" | "desk" | "leg" => Material::Wood,
        "stone" => Material::Rock,
        "soil" => Material::Dirt,
        "wall_tint" => Material::Plaster,
        "roof_tint" => Material::RoofTiles,
        "tint_outfit" | "tint_pants" | "sofa" | "rug" | "bedding" | "pillow" => Material::Cloth,
        "tint_hat" | "pom" | "sock" => Material::Knit,
        "tint_skin" | "cheek" => Material::Skin,
        "tint_hair" => Material::Hair,
        _ => Material::Plain,
    }
}

/// 모델 조각들을 생김새별로 메시 하나씩으로 합친다 (변환은 정점에 굽는다)
fn merge(parts: Vec<terrive_render::ModelPart>) -> Vec<(Look, MeshData)> {
    let mut groups: Vec<(Look, MeshData)> = Vec::new();
    for p in parts {
        let mut look = look_of(&p.name, p.color);
        if look.material == Material::Plain {
            look.material = material_from_blender(&p.material);
        }
        // 캐릭터 부위: 정점 뼈 번호를 게임 뼈 번호(팔레트 자리)로 바꾼다.
        // glTF 스킨은 뼈 이름으로, 옛 "bend_" 조각은 (붙은 뼈, 휘는 쪽 뼈)로, 뼈 없는 조각은 붙은 뼈 하나로
        let mut mesh = p.mesh;
        if let Some(bone) = look.bone {
            let names = &p.joints;
            let bend = look.bend.unwrap_or(bone);
            mesh.map_joints(
                |j| {
                    let b = if names.is_empty() {
                        if j == 1 { bend } else { bone }
                    } else {
                        names
                            .get(j as usize)
                            .and_then(|n| Bone::from_name(n))
                            .unwrap_or(bone)
                    };
                    b.index() as u8
                },
                bone.index() as u8,
            );
        }
        let i = match groups.iter().position(|(l, _)| *l == look) {
            Some(i) => i,
            None => {
                groups.push((look, MeshData::default()));
                groups.len() - 1
            }
        };
        groups[i].1.append(&mesh, p.transform);
    }
    groups
}

/// 캐릭터 모델: 뼈 이름이 붙은 부위만 쓴다. 부위마다 크기(뼈, 최소, 최대)도 돌려준다.
type PartBounds = Vec<(Bone, Vec3, Vec3)>;

/// 머리 모양마다 귀 위쪽 옆 단면에 놓인 머리카락 자리들
fn hair_sides(groups: &tailor::Groups) -> Vec<Vec<Vec3>> {
    let mut out = vec![Vec::new(); HAIR_STYLES.len()];
    for (l, m) in groups {
        if let Feature::HairStyle(i) = l.feature
            && l.tint == Some(Tint::Hair)
        {
            out[i as usize].extend(m.positions().iter().filter(|p| p.z.abs() < 0.05));
        }
    }
    out
}

/// 머리 장식을 얹는 공보다 머리카락이 얼마나 더 부풀었는지 (머리띠가 지나는 비스듬한 위쪽에서 잰다)
fn puffs(hair: &[Vec<Vec3>], height: f32, eye: f32) -> Vec<f32> {
    /// 장식이 맞게 얹히는 단발의 부피
    const SNUG: f32 = 0.985;
    let r = (height - eye).max(0.05) * 0.81;
    hair.iter()
        .map(|points| {
            let mut far: Vec<f32> = points
                .iter()
                .map(|p| Vec3::new(p.x, p.y - (height - r), 0.0) * (1.0 / r))
                .filter(|q| q.x.abs() > 0.45 && q.y > 0.15 && q.length() < 1.35)
                .map(|q| q.length())
                .collect();
            if far.len() < 12 {
                return 1.0;
            }
            far.sort_unstable_by(f32::total_cmp);
            (far[far.len() * 19 / 20] / SNUG).clamp(1.0, 1.10)
        })
        .collect()
}

fn read_groups(label: &str, bytes: &[u8]) -> Option<tailor::Groups> {
    match load_glb(bytes) {
        Ok(m) => Some(merge(m)),
        Err(e) => {
            eprintln!("[models] {label} 모델을 읽지 못함 (기본 도형으로 그림): {e}");
            None
        }
    }
}

fn rig(renderer: &mut Renderer, label: &str, bytes: &[u8]) -> Option<(CharacterRig, PartBounds)> {
    build_rig(renderer, read_groups(label, bytes)?)
}

fn build_rig(
    renderer: &mut Renderer,
    groups: tailor::Groups,
) -> Option<(CharacterRig, PartBounds)> {
    let mut rig = CharacterRig::default();
    let mut bounds = Vec::new();
    let mut eyes: Option<(Vec3, Vec3)> = None;
    for (look, mesh) in groups {
        let Some(bone) = look.bone else {
            continue;
        };
        if let Some((lo, hi)) = mesh.bounds() {
            // 덧붙인 장식·꼬리는 관절 자리를 재는 데 넣지 않는다 (머리 높이가 달라지지 않게)
            let added = match look.feature {
                Feature::HairStyle(i) => i > 0,
                Feature::Pick(..) | Feature::Paint(_) | Feature::Pupil { .. } => true,
                _ => false,
            };
            if !added {
                bounds.push((bone, lo, hi));
            }
            // 눈 가운데(깜빡임 중심)는 평소 얼굴의 뜬 눈으로 잰다
            let neutral_eye = Feature::Face {
                expr: crate::expression::Expression::Neutral,
                blink: true,
            };
            if look.feature == Feature::Blink || look.feature == neutral_eye {
                eyes = Some(match eyes {
                    None => (lo, hi),
                    Some((a, b)) => (
                        Vec3::new(a.x.min(lo.x), a.y.min(lo.y), a.z.min(lo.z)),
                        Vec3::new(b.x.max(hi.x), b.y.max(hi.y), b.z.max(hi.z)),
                    ),
                });
            }
        }
        rig.parts.push(RigPart {
            bone,
            part: Part {
                mesh: renderer.upload_mesh(&mesh),
                local: Mat4::IDENTITY,
                color: look.color,
                outline: look.outline,
                night: look.night,
                surface: look.surface,
                material: look.material,
            },
            tint: look.tint,
            feature: look.feature,
        });
    }
    if let Some((lo, hi)) = eyes {
        rig.eye_center = (lo + hi) * 0.5;
    }
    for p in &rig.parts {
        if let Feature::HairStyle(i) = p.feature
            && !rig.hair_styles.contains(&i)
        {
            rig.hair_styles.push(i);
        }
    }
    for p in &rig.parts {
        if let Feature::Outfit(i) = p.feature
            && !rig.outfits.contains(&i)
        {
            rig.outfits.push(i);
        }
    }
    rig.hair_styles.sort_unstable();
    rig.outfits.sort_unstable();
    (!rig.parts.is_empty()).then_some((rig, bounds))
}

impl Models {
    /// 이 사람의 캐릭터 모델: 외형에서 고른 몸. 만화풍 모델이 없으면 있는 것 가운데 하나
    pub fn rig_for(&self, look: &crate::components::CharacterLook) -> Option<&CharacterRig> {
        let anime = if look.body == 0 {
            self.townsgirl.as_ref()
        } else {
            self.townsboy.as_ref()
        };
        anime
            .or_else(|| {
                let n = self.people.len().max(1);
                self.people
                    .get(crate::character::look_index(look) as usize % n)
            })
            .or(self.character.as_ref())
    }
}

/// 잎 카드 덤불 (높이 약 1m)
fn leaf_bush(renderer: &mut Renderer, seed: u64, tint: Rgb) -> Asset {
    Asset {
        parts: vec![Part {
            mesh: renderer.upload_mesh(&crate::trees::bush(seed)),
            local: Mat4::IDENTITY,
            color: tint,
            outline: false,
            night: Default::default(),
            surface: Surface::Foliage,
            material: Material::Foliage,
        }],
        tint: Vec::new(),
    }
}

fn asset(renderer: &mut Renderer, label: &str, bytes: &[u8]) -> Asset {
    match load_glb(bytes) {
        Ok(model) => {
            let mut asset = Asset::default();
            for (look, mesh) in merge(model) {
                if look.tint.is_some() {
                    asset.tint.push(asset.parts.len());
                }
                asset.parts.push(Part {
                    mesh: renderer.upload_mesh(&mesh),
                    local: Mat4::IDENTITY,
                    color: look.color,
                    outline: look.outline,
                    night: look.night,
                    surface: look.surface,
                    material: look.material,
                });
            }
            asset
        }
        Err(e) => {
            eprintln!("[models] {label} 모델을 읽지 못함 (기본 도형으로 그림): {e}");
            Asset::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 넣어 둔 모델 파일이 모두 읽히고, 합친 뒤 그리기 횟수가 적당한지
    #[test]
    fn bundled_models_load_and_merge() {
        let mut all: Vec<(&str, &[u8])> = vec![
            ("street_lamp", STREET_LAMP),
            ("fish_stall", FISH_STALL),
            ("seed_stall", SEED_STALL),
            ("grass_tuft", GRASS_TUFT),
            ("fence", FENCE),
            ("stepping_stone", STEPPING_STONE),
        ];
        // 캐릭터는 뼈마다 따로 묶이므로 재질 수 제한 검사 대신 뼈 검사를 한다
        all.extend(FURNITURE.iter().map(|&(_, l, b, _, _)| (l, b)));
        for (label, bytes) in all {
            let parts = load_glb(bytes).unwrap_or_else(|e| panic!("{label}: {e}"));
            let pieces = parts.len();
            let groups = merge(parts);
            assert!(!groups.is_empty(), "{label}");
            assert!(
                groups.len() <= 16,
                "{label}: 재질이 너무 많음 ({} 묶음)",
                groups.len()
            );
            assert!(groups.len() <= pieces);
        }
    }

    /// 의자는 천 색을 바꿀 수 있어야 하고, 스탠드 갓은 밤에 켜진다
    #[test]
    fn naming_rules() {
        let chair = merge(load_glb(FURNITURE[1].2).unwrap());
        assert!(chair.iter().any(|(l, _)| l.tint == Some(Tint::Any)));
        let lamp = merge(load_glb(FURNITURE[7].2).unwrap());
        assert!(lamp.iter().any(|(l, _)| l.night == NightLight::Lamp));
        let rug = merge(load_glb(FURNITURE[6].2).unwrap());
        assert!(rug.iter().all(|(l, _)| !l.outline));
    }

    /// 캐릭터 부위는 모두 뼈에 붙어 있고, 뼈 11개가 다 쓰이며, 피부·옷·바지·모자를 칠할 수 있다
    /// 주인공 모델: 치마는 치마 뼈와 두 허벅지 사이에서 휘고, 머리카락은 머리와 머리카락 뼈 사이에서 휜다
    #[test]
    fn heroine_has_spring_bones() {
        let parts = load_glb(GIRL_A).unwrap();
        let groups = merge(parts);
        // 정점이 따르는 뼈 (팔레트 자리 = Bone::index)
        let follows = |bone: Bone, all: &[Bone]| {
            groups
                .iter()
                .filter(|(l, _)| l.bone == Some(bone))
                .any(|(_, m)| {
                    (0..m.vertex_count()).any(|i| {
                        let s = m.skin_of(i);
                        all.iter().all(|b| {
                            (0..4).any(|k| s.joints[k] as usize == b.index() && s.weights[k] > 0.05)
                        })
                    })
                })
        };
        // 치마 앞 가운데는 치마 뼈와 두 허벅지를 함께 따른다 (뼈 셋)
        assert!(
            follows(Bone::Skirt, &[Bone::Skirt, Bone::ThighL, Bone::ThighR]),
            "치마"
        );
        assert!(follows(Bone::Head, &[Bone::Head, Bone::Hair]), "머리카락");
        let markers = load_glb_markers(GIRL_A).unwrap();
        for name in ["pivot__hair", "pivot__skirt"] {
            assert!(markers.iter().any(|(n, _)| n == name), "{name}");
        }
    }

    /// 주인공은 표정마다 눈과 입이 있고, 깜빡이는 뜬 눈은 감은 눈 표정에는 없다
    #[test]
    fn heroine_has_every_expression() {
        use crate::expression::Expression;
        for model in [GIRL_A, BOY_A] {
            anime_model_is_complete(model, Expression::ALL);
        }
    }

    /// 여자 모델에는 머리 모양 셋(첫째가 주인공의 단발), 남자 모델에는 짧은 머리·덮은 머리
    #[test]
    fn anime_models_have_hair_styles() {
        let styles = |model: &[u8]| {
            let mut v: Vec<u8> = merge(load_glb(model).unwrap())
                .iter()
                .filter_map(|(l, _)| match l.feature {
                    Feature::HairStyle(i) => {
                        assert_eq!(l.bone, Some(Bone::Head));
                        Some(i)
                    }
                    _ => None,
                })
                .collect();
            v.sort_unstable();
            v.dedup();
            v.iter()
                .map(|&i| HAIR_STYLES[i as usize])
                .collect::<Vec<_>>()
        };
        assert_eq!(styles(GIRL_A), ["bob", "long", "pony"]);
        assert_eq!(styles(BOY_A), ["short", "mid"]);
        // 재단사를 거치면 두 몸 모두 고를 수 있는 머리 모양이 다 있다
        let mut girl = merge(load_glb(GIRL_A).unwrap());
        let mut boy = merge(load_glb(BOY_A).unwrap());
        tailor::fit(&mut girl, &mut boy);
        use terrive_shared::avatar::{Avatar, Field};
        for (body, groups) in [(0, &girl), (1, &boy)] {
            let a = Avatar::DEFAULT.with(Field::Body, body);
            let has = |f: Feature| groups.iter().any(|(l, _)| l.feature == f);
            for (name, part, _) in a.choices(Field::Hair) {
                let i = HAIR_STYLES.iter().position(|s| s == part).unwrap();
                assert!(has(Feature::HairStyle(i as u8)), "{body} {name}");
            }
            // 만두 머리와 똥머리는 짧은 머리보다 위로 솟는다
            let top = |style: &str| {
                let i = HAIR_STYLES.iter().position(|s| *s == style).unwrap();
                groups
                    .iter()
                    .filter(|(l, _)| l.feature == Feature::HairStyle(i as u8))
                    .filter_map(|(_, m)| m.bounds())
                    .fold(0.0f32, |t, (_, hi)| t.max(hi.y))
            };
            for up in ["bun", "odango"] {
                assert!(top(up) > top("bob") + 0.02, "{body} {up}");
            }
            for left in [true, false] {
                let tint = Some(Tint::Eye { left });
                assert!(groups.iter().any(|(l, _)| l.tint == tint));
            }
            for n in 1..a.count(Field::Blush) {
                assert!(has(Feature::Blush(n)), "볼 {n}");
            }
            for n in 1..a.count(Field::Mark) {
                assert!(has(Feature::Mark(n)), "얼굴 장식 {n}");
            }
            for tint in [Tint::Sock, Tint::Shoe, Tint::Streak] {
                assert!(groups.iter().any(|(l, _)| l.tint == Some(tint)), "{tint:?}");
            }
        }
        // 옷 두 벌씩 (여자: 세일러복·스웨터, 남자: 셔츠·후드티): 양손 소매와 몸판이 다 있다
        for (model, outfits) in [(GIRL_A, 0..2), (BOY_A, 2..4)] {
            let groups = merge(load_glb(model).unwrap());
            for i in outfits {
                check_outfit(&groups, i);
            }
        }
    }

    fn check_outfit(groups: &[(Look, MeshData)], i: usize) {
        let name = OUTFIT_STYLES[i];
        {
            let parts: Vec<_> = groups
                .iter()
                .filter(|(l, _)| l.feature == Feature::Outfit(i as u8))
                .collect();
            for bone in [Bone::Chest, Bone::ArmL, Bone::ArmR] {
                assert!(
                    parts.iter().any(|(l, _)| l.bone == Some(bone)),
                    "{name} {bone:?}"
                );
            }
        }
    }

    /// 만화풍 사람 모델: 표정마다 눈과 입, 손 모양마다 양손, 칠할 부위(피부·머리·옷·바지)
    fn anime_model_is_complete(model: &[u8], expressions: [crate::expression::Expression; 9]) {
        use crate::expression::Expression;
        let groups = merge(load_glb(model).unwrap());
        for tint in [Tint::Skin, Tint::Hair, Tint::Outfit, Tint::Pants] {
            assert!(groups.iter().any(|(l, _)| l.tint == Some(tint)), "{tint:?}");
        }
        for shape in HandShape::BUNDLED {
            let parts: Vec<_> = groups
                .iter()
                .filter(|(l, _)| l.feature == Feature::Hand(shape))
                .collect();
            // 양손, 아래팔에 붙는다
            assert!(
                parts.iter().any(|(l, _)| l.bone == Some(Bone::ForearmL)),
                "{shape:?}"
            );
            assert!(
                parts.iter().any(|(l, _)| l.bone == Some(Bone::ForearmR)),
                "{shape:?}"
            );
        }
        let face = |e: Expression| {
            groups
                .iter()
                .filter(move |(l, _)| matches!(l.feature, Feature::Face { expr, .. } if expr == e))
        };
        for e in expressions {
            assert!(face(e).count() >= 3, "{e:?}");
            assert!(face(e).all(|(l, _)| l.bone == Some(Bone::Head)), "{e:?}");
            let blinks =
                face(e).any(|(l, _)| matches!(l.feature, Feature::Face { blink: true, .. }));
            assert_eq!(
                blinks,
                !matches!(e, Expression::Laugh | Expression::Wink),
                "{e:?}"
            );
        }
    }

    #[test]
    fn character_parts_are_on_bones() {
        let parts = load_glb(CHARACTER).unwrap();
        for p in &parts {
            assert!(
                Bone::from_name(&p.name).is_some(),
                "뼈 없는 부위: {}",
                p.name
            );
        }
        let groups = merge(parts);
        // 머리카락·치마 용수철 뼈와 발목·손목은 있는 모델에만 (옛 마을 사람 모델에는 없다)
        for bone in crate::skeleton::BONES.into_iter().filter(|b| {
            !matches!(
                b,
                Bone::Hair
                    | Bone::Skirt
                    | Bone::FootL
                    | Bone::FootR
                    | Bone::HandL
                    | Bone::HandR
                    | Bone::ShoulderL
                    | Bone::ShoulderR
            )
        }) {
            assert!(groups.iter().any(|(l, _)| l.bone == Some(bone)), "{bone:?}");
        }
        for tint in [Tint::Skin, Tint::Outfit, Tint::Pants, Tint::Hat, Tint::Hair] {
            assert!(groups.iter().any(|(l, _)| l.tint == Some(tint)), "{tint:?}");
        }
        for feature in [
            Feature::Blink,
            Feature::Pompom,
            Feature::MouthSmile,
            Feature::MouthOpen,
            Feature::Glasses,
            Feature::Scarf,
            Feature::Backpack,
        ] {
            assert!(
                groups.iter().any(|(l, _)| l.feature == feature),
                "{feature:?}"
            );
        }
        // 눈썹은 눈과 색이 같아도 깜빡이지 않는다
        assert!(
            groups
                .iter()
                .filter(|(l, _)| l.feature == Feature::Blink)
                .all(|(l, _)| l.bone == Some(Bone::Head))
        );
    }
}
