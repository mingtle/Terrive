//! 사진 같은 재질: 색(albedo), 노멀, 거칠기·AO 텍스처를 재질마다 한 장씩 텍스처 배열에 담는다.
//!
//! 물체에는 UV가 없어도 된다. 셰이더가 위치로 텍스처 좌표를 만든다:
//! 평평한 면(땅, 벽, 지붕)은 면을 따라 펼치고, 둥근 것(나무껍질, 바위, 옷)은 세 방향에서 비춰 섞는다.
//! 옷처럼 움직이는 것은 모델 좌표로 펼쳐 텍스처가 몸에 붙어 다닌다.

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// 재질 배열의 칸 수 (0번은 텍스처 없음)
pub(crate) const MAX_MATERIALS: u32 = 20;
/// 재질 텍스처 한 변 크기
pub(crate) const TEXTURE_SIZE: u32 = 1024;

/// 물체 표면의 재질. `Draw::color`가 텍스처 색에 곱해진다 (흰색이면 텍스처 그대로).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Material {
    /// 텍스처 없이 색만
    #[default]
    Plain,
    Grass,
    Dirt,
    Cobble,
    /// 칠한 벽 (색은 게임이)
    Plaster,
    /// 기와 (색은 게임이)
    RoofTiles,
    Wood,
    Bark,
    Rock,
    Sand,
    /// 콘크리트 벽 (색은 게임이)
    Concrete,
    /// 옷감 (색은 게임이, 몸에 붙어 다님)
    Cloth,
    /// 뜨개 (모자, 색은 게임이, 몸에 붙어 다님)
    Knit,
    /// 아스팔트 (찻길)
    Asphalt,
    /// 보도블록
    Paving,
    /// 잎 카드: 잔가지에 달린 잎 사진을 정점 텍스처 좌표로 오려 붙인다 (arm.b가 잎 모양, 그 밖은 뚫림)
    Foliage,
    /// 벽돌 벽 (사진 색 그대로)
    Brick,
    /// 칠한 금속 (가로등, 벤치 다리, 차): 텍스처 없이 매끈하고 색이 반사에 묻어난다
    Metal,
    /// 만화풍(셀) 셰이딩: 사람의 피부·머리카락·옷. 명암이 두세 단으로 딱 끊기고 외곽선이 늘 그려진다.
    ToonSkin,
    ToonHair,
    ToonCloth,
    /// 무늬가 있는 만화풍 옷감 (모델 좌표로 그려 몸에 붙어 다닌다): 가로 줄, 세로 줄, 체크, 물방울, 물들임
    ToonStripe,
    ToonPinstripe,
    ToonCheck,
    ToonDot,
    ToonDip,
    /// 별, 하트, 마름모, 얼룩, 큰 체크, 꽃
    ToonStar,
    ToonHeart,
    ToonArgyle,
    ToonCamo,
    ToonPlaid,
    ToonFloral,
    /// 피부: 텍스처 없이 부드럽게 빛이 스민다
    Skin,
    /// 풀잎·들꽃: 뿌리는 땅에 붙어 있고 끝만 흔들리며, 뿌리 쪽이 어둡다.
    /// 그림자를 드리우지 않고 카메라에서 멀면 땅속으로 잦아든다 (`BLADE_DISTANCE`).
    Blades,
    /// 잎 갓 (지름 1 메시): 속으로 갈수록 잎에 가려 어둡다
    Leaves,
    /// 머리카락: 결을 따라 가는 줄무늬와 띠 모양 윤기
    Hair,
    /// 유리창: 유리 너머에 방이 보이고 하늘이 비친다. 밤에는 군데군데 불이 켜진다.
    /// 텍스처 좌표는 (칸, 층), 정점 색은 (쓰임 0 집·1 가게·2 사무실 + 씨앗 0~0.9, 칸 너비 m, 칸 높이 m).
    Glass,
    /// 실내 벽: 칠한 벽과 같지만 그림자를 드리우지 않는다 (방이 늘 환하게)
    Inner,
}

/// 풀잎을 그리는 거리 (m). 그 밖은 잔디 텍스처만.
pub const BLADE_DISTANCE: f32 = 55.0;

impl Material {
    /// 만화풍(셀) 재질: 외곽선이 늘 그려진다
    pub fn is_toon(self) -> bool {
        matches!(
            self,
            Material::ToonSkin
                | Material::ToonHair
                | Material::ToonCloth
                | Material::ToonStripe
                | Material::ToonPinstripe
                | Material::ToonCheck
                | Material::ToonDot
                | Material::ToonDip
                | Material::ToonStar
                | Material::ToonHeart
                | Material::ToonArgyle
                | Material::ToonCamo
                | Material::ToonPlaid
                | Material::ToonFloral
        )
    }

    pub const TEXTURED: [Material; 16] = [
        Material::Grass,
        Material::Dirt,
        Material::Cobble,
        Material::Plaster,
        Material::RoofTiles,
        Material::Wood,
        Material::Bark,
        Material::Rock,
        Material::Sand,
        Material::Concrete,
        Material::Cloth,
        Material::Knit,
        Material::Asphalt,
        Material::Paving,
        Material::Foliage,
        Material::Brick,
    ];

    /// 셰이더에 넘기는 번호 (재질 배열 칸 + 1, 0은 텍스처 없음). 피부는 텍스처 없는 특별 번호.
    pub(crate) fn id(self) -> f32 {
        match self {
            Material::Plain => 0.0,
            Material::Skin => 100.0,
            Material::Blades => 101.0,
            Material::Leaves => 102.0,
            Material::Hair => 103.0,
            Material::Glass => 104.0,
            Material::Metal => 105.0,
            Material::Inner => Material::Plaster.id(),
            Material::ToonSkin => 110.0,
            Material::ToonHair => 111.0,
            Material::ToonCloth => 112.0,
            Material::ToonStripe => 113.0,
            Material::ToonPinstripe => 114.0,
            Material::ToonCheck => 115.0,
            Material::ToonDot => 116.0,
            Material::ToonDip => 117.0,
            Material::ToonStar => 118.0,
            Material::ToonHeart => 119.0,
            Material::ToonArgyle => 120.0,
            Material::ToonCamo => 121.0,
            Material::ToonPlaid => 122.0,
            Material::ToonFloral => 123.0,
            m => (Self::TEXTURED.iter().position(|t| *t == m).unwrap() + 1) as f32,
        }
    }

    /// 파일 이름에 쓰는 이름 (assets/textures/<이름>_albedo.jpg)
    pub fn file_name(self) -> &'static str {
        match self {
            Material::Plain => "plain",
            Material::Grass => "grass",
            Material::Dirt => "dirt",
            Material::Cobble => "cobble",
            Material::Plaster => "plaster",
            Material::RoofTiles => "roof",
            Material::Wood => "wood",
            Material::Bark => "bark",
            Material::Rock => "rock",
            Material::Sand => "sand",
            Material::Concrete => "concrete",
            Material::Cloth => "cloth",
            Material::Knit => "knit",
            Material::Asphalt => "asphalt",
            Material::Paving => "paving",
            Material::Foliage => "foliage",
            Material::Brick => "brick",
            Material::Metal => "metal",
            Material::ToonSkin => "toon_skin",
            Material::ToonHair => "toon_hair",
            Material::ToonCloth => "toon_cloth",
            Material::ToonStripe => "toon_stripe",
            Material::ToonPinstripe => "toon_pinstripe",
            Material::ToonCheck => "toon_check",
            Material::ToonDot => "toon_dot",
            Material::ToonDip => "toon_dip",
            Material::ToonStar => "toon_star",
            Material::ToonHeart => "toon_heart",
            Material::ToonArgyle => "toon_argyle",
            Material::ToonCamo => "toon_camo",
            Material::ToonPlaid => "toon_plaid",
            Material::ToonFloral => "toon_floral",
            Material::Skin => "skin",
            Material::Blades => "blades",
            Material::Leaves => "leaves",
            Material::Hair => "hair",
            Material::Glass => "glass",
            Material::Inner => "inner",
        }
    }
}

/// 재질 하나의 JPEG 세 장
pub struct MaterialImages<'a> {
    pub material: Material,
    pub albedo: &'a [u8],
    pub normal: &'a [u8],
    /// R: AO, G: 거칠기, B: 높이 (시차 매핑)
    pub arm: &'a [u8],
}

/// JPEG → RGBA. 크기가 TEXTURE_SIZE가 아니면 잘못된 파일로 본다.
pub(crate) fn decode_jpeg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(bytes, options);
    let pixels = decoder.decode().map_err(|e| format!("{e:?}"))?;
    let info = decoder.info().ok_or("크기를 모름")?;
    if info.width as u32 != TEXTURE_SIZE || info.height as u32 != TEXTURE_SIZE {
        return Err(format!(
            "크기가 {}x{} (필요: {TEXTURE_SIZE})",
            info.width, info.height
        ));
    }
    Ok(pixels)
}

/// 한 단계 작은 그림 (2x2 평균)
pub(crate) fn half(rgba: &[u8], size: u32) -> Vec<u8> {
    let h = (size / 2).max(1);
    let mut out = vec![0u8; (h * h * 4) as usize];
    for y in 0..h {
        for x in 0..h {
            for c in 0..4 {
                let at = |dx: u32, dy: u32| {
                    let sx = (x * 2 + dx).min(size - 1);
                    let sy = (y * 2 + dy).min(size - 1);
                    rgba[((sy * size + sx) * 4 + c) as usize] as u32
                };
                let sum = at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1);
                out[((y * h + x) * 4 + c) as usize] = (sum / 4) as u8;
            }
        }
    }
    out
}

pub(crate) fn mip_count(size: u32) -> u32 {
    32 - size.leading_zeros()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_fit() {
        let mut ids: Vec<f32> = Material::TEXTURED.iter().map(|m| m.id()).collect();
        ids.sort_by(f32::total_cmp);
        ids.dedup();
        assert_eq!(ids.len(), Material::TEXTURED.len());
        assert!(ids.iter().all(|&i| i >= 1.0 && i < MAX_MATERIALS as f32));
        assert_eq!(Material::Plain.id(), 0.0);
    }

    #[test]
    fn halving_averages() {
        let img = [
            0u8, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 0,
        ];
        assert_eq!(half(&img, 2), vec![127, 127, 127, 127]);
        assert_eq!(mip_count(512), 10);
    }
}
