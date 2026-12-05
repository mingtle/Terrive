//! 텃밭 화면: 집 화분에 자라는 작물을 단계별로 그린다.

use terrive_math::{Mat4, Vec3};
use terrive_render::{Draw, Rgb};
use terrive_shared::garden::{self, Stage};
use terrive_shared::items;
use terrive_shared::map::ZoneId;
use terrive_shared::protocol::PlotView;

use crate::Meshes;

const SOIL: Rgb = [0.45, 0.32, 0.22];
const SOIL_WET: Rgb = [0.30, 0.21, 0.15];
const LEAF: Rgb = [0.40, 0.72, 0.30];
const LEAF_LIGHT: Rgb = [0.62, 0.86, 0.40];
const STEM: Rgb = [0.35, 0.60, 0.25];
const TOMATO: Rgb = [0.92, 0.25, 0.20];
const STRAWBERRY: Rgb = [0.95, 0.30, 0.40];
const PETAL: Rgb = [1.00, 0.82, 0.20];
const SEED_CENTER: Rgb = [0.40, 0.26, 0.12];

/// 서버가 알려 준 지금 집의 화분들
#[derive(Default)]
pub struct GardenView {
    pub zone: Option<ZoneId>,
    pub plots: Vec<PlotView>,
}

fn draw(
    out: &mut Vec<Draw>,
    mesh: terrive_render::MeshId,
    at: Vec3,
    scale: Vec3,
    color: Rgb,
    outline: bool,
) {
    out.push(Draw {
        mesh,
        transform: Mat4::from_trs(at, 0.0, scale),
        color,
        outline,
        glow: 0.0,
        surface: terrive_render::Surface::Solid,
        material: terrive_render::Material::Plain,
        skin: None,
    });
}

/// 화분 흙과 작물 그리기 (화분 틀은 방 모양에 들어 있다)
pub fn draws(view: &GardenView, zone: ZoneId, time: f32, meshes: &Meshes, out: &mut Vec<Draw>) {
    if view.zone != Some(zone) {
        return;
    }
    for (slot, plot) in view.plots.iter().enumerate().take(garden::PLOTS) {
        let base = garden::planter(slot) + Vec3::Y * PLANTER_TOP;
        let soil = if plot.wet { SOIL_WET } else { SOIL };
        draw(
            out,
            meshes.cube,
            base - Vec3::Y * 0.02,
            Vec3::new(
                garden::PLANTER_WIDTH - 0.16,
                0.04,
                garden::PLANTER_DEPTH - 0.16,
            ),
            soil,
            false,
        );
        // 살랑살랑
        let sway = (time * 1.3 + slot as f32).sin() * 0.03;
        let at = |x: f32, y: f32, z: f32| base + Vec3::new(x + sway * y, y, z);
        match plot.stage {
            Stage::Empty => {}
            Stage::Seed => {
                for dz in [-0.2, 0.0, 0.2] {
                    draw(
                        out,
                        meshes.sphere,
                        at(0.0, 0.02, dz),
                        Vec3::new(0.12, 0.06, 0.12),
                        SOIL_WET,
                        false,
                    );
                }
            }
            Stage::Sprout => {
                for dz in [-0.2, 0.2] {
                    draw(
                        out,
                        meshes.cube,
                        at(0.0, 0.08, dz),
                        Vec3::new(0.03, 0.16, 0.03),
                        STEM,
                        false,
                    );
                    draw(
                        out,
                        meshes.sphere,
                        at(0.05, 0.17, dz),
                        Vec3::new(0.12, 0.05, 0.08),
                        LEAF_LIGHT,
                        true,
                    );
                    draw(
                        out,
                        meshes.sphere,
                        at(-0.05, 0.17, dz),
                        Vec3::new(0.12, 0.05, 0.08),
                        LEAF_LIGHT,
                        true,
                    );
                }
            }
            Stage::Growing => {
                let tall = if plot.seed == items::SUNFLOWER_SEED {
                    0.7
                } else {
                    0.3
                };
                draw(
                    out,
                    meshes.cube,
                    at(0.0, tall / 2.0, 0.0),
                    Vec3::new(0.05, tall, 0.05),
                    STEM,
                    false,
                );
                for (i, dz) in [-0.25f32, 0.0, 0.25].into_iter().enumerate() {
                    let y = 0.12 + i as f32 * tall * 0.25;
                    draw(
                        out,
                        meshes.sphere,
                        at(0.0, y, dz),
                        Vec3::new(0.3, 0.16, 0.24),
                        LEAF,
                        true,
                    );
                }
            }
            Stage::Ripe => ripe(plot.seed, &at, meshes, out),
        }
    }
}

/// 화분 틀의 윗면 높이
pub const PLANTER_TOP: f32 = 0.45;

fn ripe(seed: u16, at: &dyn Fn(f32, f32, f32) -> Vec3, meshes: &Meshes, out: &mut Vec<Draw>) {
    match seed {
        items::LETTUCE_SEED => {
            for dz in [-0.25f32, 0.0, 0.25] {
                draw(
                    out,
                    meshes.sphere,
                    at(0.0, 0.12, dz),
                    Vec3::new(0.34, 0.26, 0.3),
                    LEAF_LIGHT,
                    true,
                );
                draw(
                    out,
                    meshes.sphere,
                    at(0.0, 0.2, dz),
                    Vec3::new(0.2, 0.18, 0.2),
                    LEAF,
                    false,
                );
            }
        }
        items::TOMATO_SEED => {
            draw(
                out,
                meshes.cube,
                at(0.0, 0.3, 0.0),
                Vec3::new(0.05, 0.6, 0.05),
                STEM,
                false,
            );
            draw(
                out,
                meshes.sphere,
                at(0.0, 0.45, 0.0),
                Vec3::new(0.55, 0.4, 0.6),
                LEAF,
                true,
            );
            for (x, y, z) in [
                (0.18, 0.35, 0.15),
                (-0.16, 0.5, -0.12),
                (0.1, 0.62, -0.2),
                (-0.2, 0.3, 0.2),
            ] {
                draw(
                    out,
                    meshes.sphere,
                    at(x, y, z),
                    Vec3::splat(0.16),
                    TOMATO,
                    true,
                );
            }
        }
        items::STRAWBERRY_SEED => {
            for dz in [-0.25f32, 0.0, 0.25] {
                draw(
                    out,
                    meshes.sphere,
                    at(0.0, 0.08, dz),
                    Vec3::new(0.3, 0.14, 0.26),
                    LEAF,
                    true,
                );
                draw(
                    out,
                    meshes.cone,
                    at(0.12, 0.08, dz + 0.05),
                    Vec3::new(0.12, -0.15, 0.12),
                    STRAWBERRY,
                    true,
                );
            }
        }
        _ => {
            // 해바라기: 높은 줄기, 노란 꽃잎, 갈색 가운데
            draw(
                out,
                meshes.cube,
                at(0.0, 0.6, 0.0),
                Vec3::new(0.06, 1.2, 0.06),
                STEM,
                false,
            );
            draw(
                out,
                meshes.sphere,
                at(0.0, 0.5, 0.15),
                Vec3::new(0.3, 0.08, 0.2),
                LEAF,
                true,
            );
            draw(
                out,
                meshes.sphere,
                at(0.0, 1.25, 0.0),
                Vec3::new(0.15, 0.6, 0.6),
                PETAL,
                true,
            );
            draw(
                out,
                meshes.sphere,
                at(0.06, 1.25, 0.0),
                Vec3::new(0.12, 0.32, 0.32),
                SEED_CENTER,
                false,
            );
        }
    }
}
