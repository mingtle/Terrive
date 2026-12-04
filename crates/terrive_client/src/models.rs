//! Blender로 만든 모델(.glb)을 불러와 그릴 조각(Part)으로 바꾼다.
//!
//! 모델 파일은 tools/blender/props.py가 만든다 (우리 오리지널 에셋).
//! 물체 이름 규칙: "light" → 밤에 켜지는 불, "window" → 밤에 일부 켜지는 창,
//! "noline" → 외곽선 없음, "tint" → 게임이 색을 바꿔 칠함.
//!
//! 같은 색·같은 규칙의 조각들은 불러올 때 메시 하나로 합친다.
//! 모델 하나가 수십 조각이어도 그리기 호출은 재질 수만큼만 든다.

use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, Renderer, Rgb, Surface, load_glb};
use terrive_shared::map::FurnitureKind;

use crate::components::{NightLight, Part};
use crate::skeleton::{BONE_COUNT, Bone};
use terrive_render::Material;

const STREET_LAMP: &[u8] = include_bytes!("../../../assets/models/street_lamp.glb");
const FISH_STALL: &[u8] = include_bytes!("../../../assets/models/fish_stall.glb");
const SEED_STALL: &[u8] = include_bytes!("../../../assets/models/seed_stall.glb");
const CHARACTER: &[u8] = include_bytes!("../../../assets/models/character.glb");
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
const BUILDING_KIT: &[u8] = include_bytes!("../../../assets/models/building_kit.glb");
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
    /// 건물 벽 색
    Wall,
    /// 건물 지붕 색
    Roof,
}

/// 칠하는 방식이 붙은 조각
type TintedPart = (Part, Option<Tint>);

/// 건물 부품 모음: 부품 이름마다 조각들 (게임이 벽에 붙여 조립한다)
#[derive(Debug, Clone, Default)]
pub struct Kit {
    pieces: Vec<(String, Vec<TintedPart>)>,
}

/// 건물 부품을 칠할 색
#[derive(Debug, Clone, Copy)]
pub struct KitColors {
    pub wall: Rgb,
    pub roof: Rgb,
    /// 덧창·처마·차양 색
    pub accent: Rgb,
}

impl Kit {
    /// 부품 하나를 `at` 자리에 놓은 조각들
    pub fn place(&self, name: &str, at: Mat4, colors: KitColors, out: &mut Vec<Part>) -> bool {
        let Some((_, parts)) = self.pieces.iter().find(|(n, _)| n == name) else {
            return false;
        };
        for (part, tint) in parts {
            let mut p = *part;
            p.local = at * p.local;
            p.color = match tint {
                Some(Tint::Wall) => colors.wall,
                Some(Tint::Roof) => colors.roof,
                Some(_) => colors.accent,
                None => p.color,
            };
            out.push(p);
        }
        true
    }

    pub fn has(&self, name: &str) -> bool {
        self.pieces.iter().any(|(n, _)| n == name)
    }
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
}

impl Feature {
    fn of(name: &str) -> Self {
        if name.contains("blink") {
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
}

impl Default for CharacterRig {
    fn default() -> Self {
        Self {
            parts: Vec::new(),
            pivots: crate::skeleton::default_pivots(),
            height: 2.0,
        }
    }
}

impl CharacterRig {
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
    pub building_kit: Kit,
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
        Self {
            character: rig(renderer, "character", CHARACTER).map(|(r, _)| r),
            people: PEOPLE
                .iter()
                .filter_map(|(label, bytes)| {
                    let (mut r, bounds) = rig(renderer, label, bytes)?;
                    r.fit_pivots(&bounds);
                    Some(r)
                })
                .collect(),
            building_kit: kit(renderer, "building_kit", BUILDING_KIT),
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
#[derive(PartialEq)]
struct Look {
    color: Rgb,
    outline: bool,
    night: NightLight,
    tint: Option<Tint>,
    surface: Surface,
    /// 캐릭터 부위가 붙은 뼈
    bone: Option<Bone>,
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
        tint: if name.contains("tint_skin") {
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
        feature: Feature::of(name),
        material: material_of(name),
        surface: if name.contains("leaves") || name.contains("sway") {
            Surface::Foliage
        } else if name.contains("awning") || name.contains("scallop") || name.contains("cloth") {
            Surface::Cloth
        } else if name.contains("water") {
            Surface::Water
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
        .chain([Material::Skin])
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
        let i = match groups.iter().position(|(l, _)| *l == look) {
            Some(i) => i,
            None => {
                groups.push((look, MeshData::default()));
                groups.len() - 1
            }
        };
        groups[i].1.append(&p.mesh, p.transform);
    }
    groups
}

/// 캐릭터 모델: 뼈 이름이 붙은 부위만 쓴다. 부위마다 크기(뼈, 최소, 최대)도 돌려준다.
type PartBounds = Vec<(Bone, Vec3, Vec3)>;

fn rig(renderer: &mut Renderer, label: &str, bytes: &[u8]) -> Option<(CharacterRig, PartBounds)> {
    let model = match load_glb(bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("[models] {label} 모델을 읽지 못함 (기본 도형으로 그림): {e}");
            return None;
        }
    };
    let mut rig = CharacterRig::default();
    let mut bounds = Vec::new();
    for (look, mesh) in merge(model) {
        let Some(bone) = look.bone else {
            continue;
        };
        if let Some((lo, hi)) = mesh.bounds() {
            bounds.push((bone, lo, hi));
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
    (!rig.parts.is_empty()).then_some((rig, bounds))
}

impl Models {
    /// 이 사람의 캐릭터 모델: 마을 사람 모델 중 생김새로 하나를 고른다
    pub fn rig_for(&self, look: &crate::components::CharacterLook) -> Option<&CharacterRig> {
        if self.people.is_empty() {
            return self.character.as_ref();
        }
        let i = (crate::character::look_index(look) as usize) % self.people.len();
        self.people.get(i)
    }
}

/// 건물 부품 모음: 조각을 부품 이름("부품__설명"의 앞)별로 나눠 합친다
fn kit(renderer: &mut Renderer, label: &str, bytes: &[u8]) -> Kit {
    let model = match load_glb(bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("[models] {label} 모델을 읽지 못함 (기본 도형으로 그림): {e}");
            return Kit::default();
        }
    };
    let mut kit = Kit::default();
    for (name, parts) in split_pieces(model) {
        let parts = merge(parts)
            .into_iter()
            .map(|(look, mesh)| {
                (
                    Part {
                        mesh: renderer.upload_mesh(&mesh),
                        local: Mat4::IDENTITY,
                        color: look.color,
                        outline: look.outline,
                        night: look.night,
                        surface: look.surface,
                        material: look.material,
                    },
                    look.tint,
                )
            })
            .collect();
        kit.pieces.push((name, parts));
    }
    kit
}

fn split_pieces(
    model: Vec<terrive_render::ModelPart>,
) -> Vec<(String, Vec<terrive_render::ModelPart>)> {
    let mut pieces: Vec<(String, Vec<terrive_render::ModelPart>)> = Vec::new();
    for p in model {
        let name = p.name.split("__").next().unwrap_or("").to_string();
        match pieces.iter_mut().find(|(n, _)| *n == name) {
            Some((_, list)) => list.push(p),
            None => pieces.push((name, vec![p])),
        }
    }
    pieces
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

    /// 건물 부품: 조립에 쓰는 부품이 다 있고, 창문 틀은 밤에 켜지지 않는다 (유리만 켜짐)
    #[test]
    fn building_kit_has_pieces() {
        let pieces = split_pieces(load_glb(BUILDING_KIT).unwrap());
        for name in crate::scenery::KIT_PIECES {
            assert!(pieces.iter().any(|(n, _)| n == name), "{name}");
        }
        let (_, window) = pieces.iter().find(|(n, _)| n == "house_window").unwrap();
        let groups = merge(window.clone());
        let lit = groups
            .iter()
            .filter(|(l, _)| l.night == NightLight::Window)
            .count();
        assert_eq!(lit, 1);
        let (_, roof) = pieces.iter().find(|(n, _)| n == "gable_roof").unwrap();
        let groups = merge(roof.clone());
        assert!(groups.iter().any(|(l, _)| l.tint == Some(Tint::Wall)));
        assert!(groups.iter().any(|(l, _)| l.tint == Some(Tint::Roof)));
    }

    /// 캐릭터 부위는 모두 뼈에 붙어 있고, 뼈 11개가 다 쓰이며, 피부·옷·바지·모자를 칠할 수 있다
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
        for bone in crate::skeleton::BONES {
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
