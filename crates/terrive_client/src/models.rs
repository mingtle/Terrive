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
use crate::skeleton::Bone;

const STREET_LAMP: &[u8] = include_bytes!("../../../assets/models/street_lamp.glb");
const FISH_STALL: &[u8] = include_bytes!("../../../assets/models/fish_stall.glb");
const SEED_STALL: &[u8] = include_bytes!("../../../assets/models/seed_stall.glb");
const CHARACTER: &[u8] = include_bytes!("../../../assets/models/character.glb");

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
}

/// 뼈대가 있는 캐릭터 모델: 부위마다 붙은 뼈와 칠하는 방식
#[derive(Debug, Clone, Default)]
pub struct CharacterRig {
    pub parts: Vec<(Bone, Part, Option<Tint>)>,
}

/// 불러온 모델들
#[derive(Default, Clone)]
pub struct Models {
    pub character: Option<CharacterRig>,
    pub street_lamp: Asset,
    pub fish_stall: Asset,
    pub seed_stall: Asset,
    furniture: Vec<(FurnitureKind, Asset, f32, f32)>,
}

impl Models {
    pub fn upload(renderer: &mut Renderer) -> Self {
        Self {
            character: rig(renderer, "character", CHARACTER),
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
}

fn look_of(name: &str, color: Rgb) -> Look {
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
        } else if name.contains("tint") {
            Some(Tint::Any)
        } else {
            None
        },
        bone: Bone::from_name(name),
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

/// 모델 조각들을 생김새별로 메시 하나씩으로 합친다 (변환은 정점에 굽는다)
fn merge(parts: Vec<terrive_render::ModelPart>) -> Vec<(Look, MeshData)> {
    let mut groups: Vec<(Look, MeshData)> = Vec::new();
    for p in parts {
        let look = look_of(&p.name, p.color);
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

/// 캐릭터 모델: 뼈 이름이 붙은 부위만 쓴다
fn rig(renderer: &mut Renderer, label: &str, bytes: &[u8]) -> Option<CharacterRig> {
    let model = match load_glb(bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("[models] {label} 모델을 읽지 못함 (기본 도형으로 그림): {e}");
            return None;
        }
    };
    let mut rig = CharacterRig::default();
    for (look, mesh) in merge(model) {
        let Some(bone) = look.bone else {
            continue;
        };
        rig.parts.push((
            bone,
            Part {
                mesh: renderer.upload_mesh(&mesh),
                local: Mat4::IDENTITY,
                color: look.color,
                outline: look.outline,
                night: look.night,
                surface: look.surface,
            },
            look.tint,
        ));
    }
    (!rig.parts.is_empty()).then_some(rig)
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
        for tint in [Tint::Skin, Tint::Outfit, Tint::Pants, Tint::Hat] {
            assert!(groups.iter().any(|(l, _)| l.tint == Some(tint)), "{tint:?}");
        }
    }
}
