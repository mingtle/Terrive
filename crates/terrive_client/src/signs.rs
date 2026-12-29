//! 간판: 건물 문 위 벽에 붙은 나무 판, 가판대 기둥 위에 걸린 판.
//!
//! 판은 3D 모델로 세우고(scenery), 이름은 판 앞면에 글자를 눕혀 그린다(hud, `Anchor::Plane`):
//! 멀어지면 작아지고 비스듬히 보면 함께 기운다. 허공에 뜬 이름표처럼 보이지 않게.

use terrive_math::{Mat4, Vec3};
use terrive_render::{Anchor, Rgb, Rgba, Text};
use terrive_shared::map::{FISHING_STALL, SEED_STALL, WorldMap};

use crate::Meshes;
use crate::components::Part;

/// 글자 크기 (m): 건물 간판과 가판대 간판
const BUILDING_EM: f32 = 0.5;
const STALL_EM: f32 = 0.27;
/// 글자를 판에서 띄우는 거리 (판 앞면과 겹쳐 깜빡이지 않게)
const LIFT: f32 = 0.025;
/// 판 두께
const DEPTH: f32 = 0.07;
/// 이보다 멀면 글자를 그리지 않는다 (판은 보인다)
pub const READ_DISTANCE: f32 = 70.0;

const BOARD: Rgb = [0.075, 0.05, 0.035];
const FRAME: Rgb = [0.55, 0.4, 0.22];
/// 장면 안에서 톤 매핑을 거치므로 1보다 밝게
const LETTERS: Rgba = [1.7, 1.55, 1.2, 1.0];
const LETTER_SHADE: Rgba = [0.10, 0.06, 0.03, 0.75];
/// 레이아웃에 쓰는 글자 픽셀 크기 (클수록 가까이서 또렷하다)
const LAYOUT_PX: f32 = 56.0;

/// 간판 하나: 앞면 가운데, 앞을 보는 방향(수평 단위 벡터), 판 크기
#[derive(Debug, Clone)]
pub struct Sign {
    pub text: &'static str,
    pub center: Vec3,
    pub facing: Vec3,
    pub width: f32,
    pub height: f32,
    pub em: f32,
    /// 뒤에도 글자가 있다 (걸린 판)
    pub both_sides: bool,
}

fn board_width(text: &str, em: f32) -> f32 {
    // 한글은 한 글자가 거의 1em, 띄어쓰기는 반 em
    let w: f32 = text
        .chars()
        .map(|c| if c == ' ' { 0.45 } else { 1.0 })
        .sum();
    w * em * 0.92 + em * 1.4
}

/// 지도의 모든 간판
pub fn all(map: &WorldMap) -> Vec<Sign> {
    let mut out = Vec::new();
    for b in &map.buildings {
        let Some(text) = b.sign else { continue };
        let facing = Vec3::new(0.0, 0.0, b.door_side.signum());
        // 문 위, 2층이 있으면 1층 지붕선 아래
        let y = (b.height - 1.0).min(3.75);
        let em = BUILDING_EM;
        // 아파트는 발코니에 가려지지 않게 문 차양 앞끝에 세운다
        let on_canopy = b.kind == terrive_shared::map::BuildingKind::Tower
            && terrive_shared::shops::tower_style(b) == 3;
        let (y, out_by) = if on_canopy {
            (3.12 + em * 0.85, 2.1)
        } else {
            (y, DEPTH)
        };
        out.push(Sign {
            text,
            center: Vec3::new(b.door_x, y, b.door_z()) + facing * out_by,
            facing,
            width: board_width(text, em),
            height: em * 1.7,
            em,
            both_sides: false,
        });
    }
    for (at, text) in [(FISHING_STALL, "낚시터 매점"), (SEED_STALL, "씨앗 가게")] {
        let em = STALL_EM;
        out.push(Sign {
            text,
            // 뒤쪽 두 기둥 위에 가로로 걸린 판
            center: at + Vec3::new(0.0, 2.62, -0.5),
            facing: Vec3::Z,
            width: board_width(text, em).max(1.9),
            height: em * 2.0,
            em,
            both_sides: true,
        });
    }
    out
}

/// 판 모델: 밝은 나무 테두리 위에 짙은 판
pub fn parts(sign: &Sign, meshes: &Meshes) -> Vec<Part> {
    let yaw = sign.facing.x.atan2(sign.facing.z);
    let back = sign.center - sign.facing * (DEPTH * 0.5);
    let place = |scale: Vec3, push: f32, color: Rgb, outline: bool| Part {
        mesh: meshes.cube,
        local: Mat4::from_translation(back + sign.facing * push)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_scale(scale),
        color,
        outline,
        night: Default::default(),
        surface: terrive_render::Surface::Solid,
        material: terrive_render::Material::Plain,
    };
    let (w, h) = (sign.width, sign.height);
    vec![
        place(Vec3::new(w + 0.1, h + 0.1, DEPTH * 0.6), -0.01, FRAME, true),
        place(Vec3::new(w, h, DEPTH), 0.0, BOARD, false),
    ]
}

/// 판 앞면(과 뒷면)에 쓴 이름. 멀면 그리지 않고, 다가올수록 또렷해진다
pub fn texts(sign: &Sign, camera: Vec3, out: &mut Vec<Text>) {
    let d = (camera - sign.center).length();
    if d > READ_DISTANCE {
        return;
    }
    let fade = 1.0 - ((d - READ_DISTANCE * 0.75) / (READ_DISTANCE * 0.25)).clamp(0.0, 1.0);
    let sides: &[f32] = if sign.both_sides {
        &[1.0, -1.0]
    } else {
        &[1.0]
    };
    for &s in sides {
        let facing = sign.facing * s;
        let right = Vec3::Y.cross(facing);
        // 앞면이 판 중심에서 DEPTH/2 앞 (걸린 판의 뒷면도 같은 거리)
        let front = sign.center - sign.facing * (DEPTH * 0.5) + facing * (DEPTH * 0.5 + LIFT);
        let mut t = Text::new(
            sign.text,
            Anchor::Plane {
                center: front,
                right,
                up: Vec3::Y,
                em: sign.em,
            },
            LAYOUT_PX,
            [LETTERS[0], LETTERS[1], LETTERS[2], LETTERS[3] * fade],
        );
        t.outline = Some([
            LETTER_SHADE[0],
            LETTER_SHADE[1],
            LETTER_SHADE[2],
            LETTER_SHADE[3] * fade,
        ]);
        out.push(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_hang_on_the_door_side_and_read_from_the_front() {
        let map = WorldMap::build();
        let signs = all(&map);
        assert!(signs.iter().any(|s| s.text == "낚시터 매점"));
        for s in signs.iter().filter(|s| !s.both_sides) {
            // 글자 가로 × 위 = 앞쪽 (렌더러가 앞에서 볼 때만 그린다)
            let right = Vec3::Y.cross(s.facing);
            assert!((right.cross(Vec3::Y) - s.facing).length() < 1e-4);
            assert!(s.width > s.em * 2.0);
        }
    }
}
