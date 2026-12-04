//! 재질 텍스처 (assets/textures, Poly Haven CC0): 실행 파일에 넣어 두고 시작할 때 렌더러에 올린다.

use terrive_render::{Material, MaterialImages, Renderer};

macro_rules! material {
    ($m:expr, $name:literal) => {
        MaterialImages {
            material: $m,
            albedo: include_bytes!(concat!("../../../assets/textures/", $name, "_albedo.jpg")),
            normal: include_bytes!(concat!("../../../assets/textures/", $name, "_normal.jpg")),
            arm: include_bytes!(concat!("../../../assets/textures/", $name, "_arm.jpg")),
        }
    };
}

fn all() -> Vec<MaterialImages<'static>> {
    vec![
        material!(Material::Grass, "grass"),
        material!(Material::Dirt, "dirt"),
        material!(Material::Cobble, "cobble"),
        material!(Material::Plaster, "plaster"),
        material!(Material::RoofTiles, "roof"),
        material!(Material::Wood, "wood"),
        material!(Material::Bark, "bark"),
        material!(Material::Rock, "rock"),
        material!(Material::Sand, "sand"),
        material!(Material::Concrete, "concrete"),
        material!(Material::Cloth, "cloth"),
        material!(Material::Knit, "knit"),
        material!(Material::Asphalt, "asphalt"),
        material!(Material::Paving, "paving"),
        material!(Material::Foliage, "foliage"),
        material!(Material::Brick, "brick"),
    ]
}

/// 재질 텍스처를 올린다. 실패하면 알리고 텍스처 없이 그린다.
pub fn load(renderer: &mut Renderer) {
    if let Err(e) = renderer.load_materials(&all()) {
        eprintln!("[textures] 재질 텍스처를 읽지 못함 (단색으로 그림): {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 텍스처를 쓰는 재질은 모두 파일이 있다
    #[test]
    fn every_textured_material_is_bundled() {
        let bundled: Vec<Material> = all().iter().map(|m| m.material).collect();
        for m in Material::TEXTURED {
            assert!(bundled.contains(&m), "{m:?}");
        }
    }
}
