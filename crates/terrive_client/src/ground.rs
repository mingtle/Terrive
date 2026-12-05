//! 바닥에 놓인 물건: 서버가 알려 준 목록을 그리고, 가까운 것을 F로 줍는다.
//!
//! 모양은 물건 종류마다 (가구는 나무 상자, 물고기는 물고기, 낚싯대는 막대, 나머지는 천 주머니).
//! 위에 작은 빛 알갱이가 떠 있어 멀리서도 주울 수 있는 물건인지 알아본다.

use terrive_math::{Mat4, Vec3};
use terrive_render::{Anchor, Draw, Material, Surface, Text};
use terrive_shared::items::{ItemId, TAKE_REACH};
use terrive_shared::map::{ZoneId, horizontal_distance};
use terrive_shared::protocol::GroundItem;

use crate::Meshes;
use crate::item_art::{self, Look};

/// 이름이 보이는 거리 (m)
const LABEL_DISTANCE: f32 = 9.0;

/// 서버가 알려 준 내 둘레의 바닥 물건
#[derive(Default)]
pub struct GroundView {
    pub items: Vec<GroundItem>,
    /// 받았을 때 내가 있던 구역 (구역을 옮기면 새 목록이 올 때까지 그리지 않는다)
    pub zone: Option<ZoneId>,
}

impl GroundView {
    pub fn receive(&mut self, items: Vec<GroundItem>, zone: ZoneId) {
        self.items = items;
        self.zone = Some(zone);
    }

    fn here(&self, zone: ZoneId) -> &[GroundItem] {
        if self.zone == Some(zone) {
            &self.items
        } else {
            &[]
        }
    }

    /// 주울 수 있는 가장 가까운 물건 (id, 물건, 개수)
    pub fn nearest(&self, zone: ZoneId, at: Vec3) -> Option<(u32, ItemId, u32)> {
        self.here(zone)
            .iter()
            .map(|g| (g, horizontal_distance(g.position, at)))
            .filter(|(g, d)| *d <= TAKE_REACH && (g.position.y - at.y).abs() < 1.5)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(g, _)| (g.id, g.item, g.count))
    }
}

fn draw(mesh: terrive_render::MeshId, transform: Mat4, color: [f32; 3], glow: f32) -> Draw {
    Draw {
        mesh,
        transform,
        color,
        outline: glow == 0.0,
        glow,
        surface: Surface::Solid,
        material: Material::Plain,
        skin: None,
    }
}

/// 바닥 물건 모델
pub fn draws(view: &GroundView, zone: ZoneId, time: f32, meshes: &Meshes, out: &mut Vec<Draw>) {
    for g in view.here(zone) {
        let base = Mat4::from_translation(g.position) * Mat4::from_rotation_y(g.yaw);
        let tint = item_art::color(g.item);
        let tint = [tint[0] * 0.8, tint[1] * 0.8, tint[2] * 0.8];
        let part = |m: terrive_render::MeshId, at: Vec3, scale: Vec3, color: [f32; 3]| {
            draw(
                m,
                base * Mat4::from_translation(at) * Mat4::from_scale(scale),
                color,
                0.0,
            )
        };
        let top = match item_art::look(g.item) {
            Look::Crate => {
                let wood = [0.42, 0.27, 0.15];
                out.push(part(
                    meshes.cube,
                    Vec3::new(0.0, 0.22, 0.0),
                    Vec3::new(0.5, 0.44, 0.5),
                    wood,
                ));
                // 뚜껑 띠 (물건 색)
                out.push(part(
                    meshes.cube,
                    Vec3::new(0.0, 0.45, 0.0),
                    Vec3::new(0.54, 0.05, 0.16),
                    tint,
                ));
                0.5
            }
            Look::Fish => {
                out.push(part(
                    meshes.sphere,
                    Vec3::new(0.0, 0.07, 0.0),
                    Vec3::new(0.42, 0.13, 0.17),
                    tint,
                ));
                out.push(draw(
                    meshes.cone,
                    base * Mat4::from_translation(Vec3::new(-0.24, 0.07, 0.0))
                        * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2)
                        * Mat4::from_scale(Vec3::new(0.16, 0.14, 0.05)),
                    tint,
                    0.0,
                ));
                0.2
            }
            Look::Rod => {
                out.push(draw(
                    meshes.cylinder,
                    base * Mat4::from_translation(Vec3::new(0.0, 0.03, 0.0))
                        * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2)
                        * Mat4::from_translation(Vec3::new(0.0, -0.7, 0.0))
                        * Mat4::from_scale(Vec3::new(0.04, 1.4, 0.04)),
                    [0.55, 0.4, 0.24],
                    0.0,
                ));
                out.push(part(
                    meshes.sphere,
                    Vec3::new(-0.45, 0.07, 0.0),
                    Vec3::new(0.12, 0.12, 0.12),
                    [0.2, 0.2, 0.22],
                ));
                0.15
            }
            Look::Pouch => {
                let cloth = [0.62, 0.52, 0.36];
                out.push(part(
                    meshes.sphere,
                    Vec3::new(0.0, 0.14, 0.0),
                    Vec3::new(0.34, 0.28, 0.34),
                    cloth,
                ));
                out.push(part(
                    meshes.sphere,
                    Vec3::new(0.0, 0.3, 0.0),
                    Vec3::new(0.13, 0.1, 0.13),
                    tint,
                ));
                0.36
            }
        };
        // 떠다니는 빛 알갱이
        let bob = (time * 2.2 + g.id as f32 * 1.7).sin() * 0.05;
        let pulse = 0.75 + 0.25 * (time * 3.1 + g.id as f32).sin();
        let c = item_art::color(g.item);
        out.push(draw(
            meshes.sphere,
            Mat4::from_translation(g.position + Vec3::Y * (top + 0.28 + bob))
                * Mat4::from_scale(Vec3::splat(0.07)),
            [
                (c[0] * 0.5 + 0.5) * pulse,
                (c[1] * 0.5 + 0.5) * pulse,
                (c[2] * 0.5 + 0.5) * pulse,
            ],
            1.0,
        ));
    }
}

/// 가까운 바닥 물건 위의 이름 (가까울수록 진하게)
pub fn labels(view: &GroundView, zone: ZoneId, me: Vec3, out: &mut Vec<Text>) {
    for g in view.here(zone) {
        let d = horizontal_distance(g.position, me);
        if d > LABEL_DISTANCE {
            continue;
        }
        let a = (1.0 - (d - LABEL_DISTANCE * 0.6) / (LABEL_DISTANCE * 0.4)).clamp(0.0, 1.0);
        let name = item_art::name(g.item);
        let text = if g.count > 1 {
            format!("{name} ×{}", g.count)
        } else {
            name.to_string()
        };
        let mut t = Text::new(
            text,
            Anchor::World {
                position: g.position + Vec3::Y * 0.75,
                lift: 0.0,
            },
            14.0,
            [1.0, 0.95, 0.82, a],
        );
        t.background = Some([0.008, 0.01, 0.016, 0.6 * a]);
        t.pivot = (0.5, 1.0);
        out.push(t);
    }
}
