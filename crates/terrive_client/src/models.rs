//! Blender로 만든 모델(.glb)을 불러와 그릴 조각(Part)으로 바꾼다.
//!
//! 모델 파일은 tools/blender/*.py가 만든다 (우리 오리지널 에셋).
//! 물체 이름 규칙: "light" → 밤에 켜지는 불, "window" → 밤에 일부 켜지는 창, "noline" → 외곽선 없음.

use terrive_render::{Renderer, load_glb};

use crate::components::{NightLight, Part};

const STREET_LAMP: &[u8] = include_bytes!("../../../assets/models/street_lamp.glb");

/// 불러온 모델들. 파일이 잘못됐으면 비어 있고, 그때는 기본 도형으로 그린다.
#[derive(Default)]
pub struct Models {
    pub street_lamp: Vec<Part>,
}

impl Models {
    pub fn upload(renderer: &mut Renderer) -> Self {
        Self {
            street_lamp: parts(renderer, "street_lamp", STREET_LAMP),
        }
    }
}

fn parts(renderer: &mut Renderer, label: &str, bytes: &[u8]) -> Vec<Part> {
    match load_glb(bytes) {
        Ok(model) => model
            .into_iter()
            .map(|p| Part {
                mesh: renderer.upload_mesh(&p.mesh),
                local: p.transform,
                color: p.color,
                outline: !p.name.contains("noline"),
                night: if p.name.contains("light") {
                    NightLight::Lamp
                } else if p.name.contains("window") {
                    NightLight::Window
                } else {
                    NightLight::None
                },
            })
            .collect(),
        Err(e) => {
            eprintln!("[models] {label} 모델을 읽지 못함 (기본 도형으로 그림): {e}");
            Vec::new()
        }
    }
}
