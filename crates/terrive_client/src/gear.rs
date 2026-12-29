//! 머리 장식: 모자·리본·동물 귀·헤드폰을 코드로 만든다.
//!
//! 머리통(머리카락까지)을 반지름 1인 공으로 보고 만든다. 그릴 때 그 사람의 머리 크기로 늘린다.
//! 장식마다 색을 바꿀 수 있는 조각과 정해진 색 조각, 둘까지 있다.

use std::f32::consts::{PI, TAU};

use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, MeshId, Renderer, Rgb};

use crate::models::{bow, tailor::torus};
use crate::street_furniture::cylinder;

/// 올려 둔 머리 장식 하나
#[derive(Debug, Clone, Copy)]
pub struct Gear {
    pub name: &'static str,
    /// 고른 색으로 칠하는 조각과 기본 색
    pub main: MeshId,
    pub color: Rgb,
    /// 정해진 색 조각
    pub detail: Option<MeshId>,
}

/// 여러 도형을 하나로 모은다
#[derive(Default)]
struct Kit {
    main: MeshData,
    detail: MeshData,
}

fn paint(mut m: MeshData, c: Rgb) -> MeshData {
    let n = m.vertex_count();
    m = m.with_colors(vec![c; n]).expect("정점 수");
    m
}

impl Kit {
    fn main(&mut self, m: &MeshData, at: Mat4) {
        self.main.append(m, at);
    }

    fn detail(&mut self, m: &MeshData, at: Mat4, c: Rgb) {
        self.detail.append(&paint(m.clone(), c), at);
    }
}

fn at(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, y, z))
}

fn size(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_scale(Vec3::new(x, y, z))
}

/// 부드러운 원뿔 (귀): 밑면 지름 1, 높이 1, 앞뒤로 납작하게 늘려 쓴다
fn ear() -> MeshData {
    let mut m = MeshData::sphere(18, 14);
    m.map_positions(|p| {
        let y = p.y + 0.5;
        let wide = (1.0 - y).powf(0.75);
        let len = (p.x * p.x + p.z * p.z).sqrt().max(1e-5);
        Vec3::new(p.x / len * 0.5 * wide, y, p.z / len * 0.5 * wide)
    });
    m
}

/// 모자의 머리 부분: 아래를 자른 공 (이마와 앞머리를 덮지 않는다)
fn dome() -> MeshData {
    let mut m = MeshData::sphere(32, 24);
    m.map_positions(|p| Vec3::new(p.x, p.y.max(-0.07), p.z));
    m
}

/// 장식 하나의 모양 (이름은 avatar의 부품 이름)
fn build(name: &str) -> Option<(Kit, Rgb)> {
    let ball = MeshData::sphere(28, 18);
    let bead = MeshData::sphere(12, 8);
    let dome = dome();
    let disc = cylinder(36);
    let mut k = Kit::default();
    let color = match name {
        "straw" => {
            let base = at(0.0, 0.38, -0.09) * Mat4::from_rotation_x(-0.12);
            k.main(&disc, base * size(3.7, 0.07, 3.7));
            k.main(&dome, base * size(2.24, 1.75, 2.3));
            k.detail(
                &disc,
                base * at(0.0, 0.14, 0.0) * size(2.27, 0.2, 2.33),
                [0.20, 0.02, 0.02],
            );
            [0.38, 0.26, 0.10]
        }
        "beret" => {
            let base =
                at(0.1, 0.72, -0.14) * Mat4::from_rotation_z(-0.13) * Mat4::from_rotation_x(-0.06);
            k.main(&ball, base * size(2.25, 0.86, 2.25));
            k.main(&disc, base * at(0.0, 0.48, 0.0) * size(0.09, 0.2, 0.09));
            [0.19, 0.016, 0.022]
        }
        "pin" => {
            let n = Vec3::new(0.70, 0.40, 0.59).normalize();
            flower(&mut k, n * 1.06 + Vec3::new(0.0, 0.0, -0.09), n, 0.17, true);
            [0.48, 0.16, 0.25]
        }
        "ribbon" => {
            let base = at(0.0, 0.98, -0.22) * Mat4::from_rotation_x(-0.25) * size(0.74, 0.74, 0.8);
            for s in [-1.0f32, 1.0] {
                let mut wing = MeshData::sphere(24, 14);
                // 매듭 쪽은 좁고 바깥은 넓은 고리
                wing.map_positions(|p| {
                    let t = p.x * s + 0.5;
                    Vec3::new(p.x, p.y * (0.35 + 0.75 * t), p.z * (0.6 + 0.4 * t))
                });
                k.main(
                    &wing,
                    base * Mat4::from_rotation_z(0.28 * s)
                        * at(0.42 * s, 0.1, 0.0)
                        * size(0.88, 0.72, 0.26),
                );
                k.main(
                    &wing,
                    base * Mat4::from_rotation_z(-0.95 * s)
                        * at(0.36 * s, 0.0, -0.08)
                        * size(0.7, 0.3, 0.1),
                );
            }
            k.main(&ball, base * at(0.0, 0.06, 0.06) * size(0.28, 0.32, 0.3));
            [0.46, 0.05, 0.08]
        }
        "band" => {
            let mut arc = torus(0.985, 0.04, 0.0, PI);
            // 귀 뒤로 갈수록 머리통에 붙는다
            arc.map_positions(|p| {
                let end = 1.0 - p.z.clamp(0.0, 1.0);
                Vec3::new(p.x * (1.0 - 0.10 * end * end), p.y, p.z)
            });
            let base = at(0.0, 0.0, 0.1) * Mat4::from_rotation_x(-PI * 0.5 - 0.1);
            k.main(&arc, base * size(1.0, 1.7, 1.0));
            [0.10, 0.16, 0.42]
        }
        "cat" | "rabbit" => {
            let e = ear();
            for s in [-1.0f32, 1.0] {
                let (m, inner) = if name == "cat" {
                    (
                        at(0.56 * s, 0.72, -0.05)
                            * Mat4::from_rotation_z(-0.42 * s)
                            * size(0.62, 0.68, 0.3),
                        at(0.0, 0.06, 0.2) * size(0.62, 0.72, 0.7),
                    )
                } else {
                    (
                        at(0.32 * s, 0.86, -0.12)
                            * Mat4::from_rotation_z(-0.16 * s)
                            * size(0.42, 1.25, 0.24),
                        at(0.0, 0.08, 0.2) * size(0.6, 0.8, 0.7),
                    )
                };
                k.main(&e, m);
                k.detail(&e, m * inner, [0.45, 0.2, 0.22]);
            }
            if name == "cat" {
                [0.035, 0.028, 0.03]
            } else {
                [0.47, 0.46, 0.45]
            }
        }
        "beanie" => {
            let base = at(0.0, 0.2, -0.08) * Mat4::from_rotation_x(-0.2);
            k.main(&dome, base * size(2.16, 1.96, 2.2));
            // 접은 단: 세로 골이 있는 고리
            let mut cuff = torus(1.02, 0.1, 0.0, TAU);
            cuff.map_positions(|p| {
                let a = p.z.atan2(p.x);
                let rib = 1.0 + 0.012 * (a * 28.0).sin();
                Vec3::new(p.x * rib, p.y * 1.7, p.z * rib)
            });
            k.main(&cuff, base * at(0.0, 0.1, 0.0) * size(1.0, 1.0, 1.03));
            k.detail(
                &ball,
                base * at(0.0, 1.08, 0.0) * size(0.46, 0.46, 0.46),
                [0.46, 0.45, 0.42],
            );
            [0.09, 0.15, 0.33]
        }
        "cap" => {
            let base = at(0.0, 0.3, -0.08) * Mat4::from_rotation_x(-0.1);
            k.main(&dome, base * size(2.16, 1.74, 2.22));
            // 챙: 앞쪽 반만 남긴 납작한 원판
            let mut brim = cylinder(48);
            brim.map_positions(|p| Vec3::new(p.x, p.y - p.x * p.x * 4.0, p.z.max(-0.05)));
            k.main(
                &brim,
                base * at(0.0, 0.0, 0.9) * Mat4::from_rotation_x(0.42) * size(1.7, 0.06, 1.35),
            );
            k.detail(
                &bead,
                base * at(0.0, 0.87, 0.0) * size(0.16, 0.09, 0.16),
                [0.46, 0.45, 0.42],
            );
            [0.34, 0.05, 0.05]
        }
        "phones" => {
            let arc = torus(1.14, 0.06, 0.0, PI);
            let up = Mat4::from_rotation_x(-PI * 0.5);
            k.detail(&arc, up * size(1.0, 1.6, 1.0), [0.03, 0.03, 0.036]);
            for s in [-1.0f32, 1.0] {
                let side = at(1.07 * s, -0.08, 0.0) * Mat4::from_rotation_z(PI * 0.5);
                k.main(&ball, side * size(0.72, 0.4, 0.72));
                let pad = side * at(0.0, 0.1 * s, 0.0);
                k.detail(&torus(0.3, 0.09, 0.0, TAU), pad, [0.03, 0.03, 0.036]);
            }
            [0.40, 0.40, 0.42]
        }
        "wreath" => {
            let tilt = at(0.0, 0.5, -0.05) * Mat4::from_rotation_x(-0.18);
            k.detail(&torus(0.97, 0.045, 0.0, TAU), tilt, [0.05, 0.14, 0.04]);
            for i in 0..16 {
                let a = TAU * i as f32 / 16.0;
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let c = tilt.transform_point(out * 1.02);
                let n = (out + Vec3::Y * 0.45).normalize();
                if i % 2 == 0 {
                    flower(&mut k, c, n, 0.1, true);
                } else {
                    let leaf = Mat4::from_translation(c)
                        * Mat4::from_rotation_y(-a)
                        * Mat4::from_rotation_z(0.7);
                    k.detail(&bead, leaf * size(0.1, 0.3, 0.16), [0.07, 0.2, 0.05]);
                }
            }
            [0.48, 0.44, 0.40]
        }
        "crown" => {
            let base = at(0.0, 0.9, -0.12) * Mat4::from_rotation_x(-0.14);
            let r = 0.52;
            k.main(&torus(r, 0.05, 0.0, TAU), base);
            // 벽과 뾰족한 끝: 위로 갈수록 살짝 벌어진 띠
            let mut wall = torus(r, 0.03, 0.0, TAU);
            wall.map_positions(|p| {
                let a = p.z.atan2(p.x);
                let peak = 0.2 + 0.2 * (a * 3.0).cos().abs().powf(1.6);
                let h = (p.y / 0.03 + 1.0) * 0.5;
                let wide = 1.0 + h * 0.14;
                Vec3::new(p.x * wide, h * peak, p.z * wide)
            });
            k.main(&wall, base);
            for i in 0..6 {
                let a = TAU * i as f32 / 6.0;
                let p = Vec3::new(a.cos() * r * 1.15, 0.42, a.sin() * r * 1.15);
                k.main(
                    &bead,
                    base * Mat4::from_translation(p) * size(0.1, 0.1, 0.1),
                );
                let g = Vec3::new(
                    (a + 0.26).cos() * r * 1.09,
                    0.1,
                    (a + 0.26).sin() * r * 1.09,
                );
                let c = if i % 2 == 0 {
                    [0.42, 0.03, 0.06]
                } else {
                    [0.03, 0.12, 0.42]
                };
                k.detail(
                    &bead,
                    base * Mat4::from_translation(g) * size(0.11, 0.13, 0.11),
                    c,
                );
            }
            [0.48, 0.31, 0.06]
        }
        "tiara" => {
            // 이마 위로 솟은 반달 모양 띠와 보석
            let base = at(0.0, 0.50, 0.02) * Mat4::from_rotation_x(-0.30);
            let r = 0.86;
            k.main(&torus(r, 0.028, PI * 0.12, PI * 0.88), base);
            for i in 0..=24 {
                let a = PI * (0.12 + 0.76 * i as f32 / 24.0);
                let rise = ((a - PI * 0.12) / 0.76).sin().max(0.0);
                let h = 0.08 + 0.30 * rise.powi(2) * if i % 4 == 0 { 1.0 } else { 0.55 };
                let foot = Vec3::new(a.cos() * r, h * 0.5, a.sin() * r);
                k.main(
                    &ball,
                    base * Mat4::from_translation(foot) * size(0.035, h, 0.035),
                );
                if i % 2 == 0 {
                    let g = 0.055 + 0.045 * rise;
                    let top = Vec3::new(a.cos() * r, h + g * 0.4, a.sin() * r);
                    let c = if i % 4 == 0 {
                        [0.30, 0.44, 0.52]
                    } else {
                        [0.50, 0.47, 0.44]
                    };
                    k.detail(
                        &ball,
                        base * Mat4::from_translation(top) * size(g, g * 1.3, g),
                        c,
                    );
                }
            }
            [0.46, 0.44, 0.40]
        }
        "horns" => {
            // 위로 휘어 오르는 작은 뿔
            for s in [-1.0f32, 1.0] {
                for i in 0..9 {
                    let t = i as f32 / 8.0;
                    let r = 0.17 * (1.0 - t * 0.82);
                    let p = Vec3::new(
                        (0.42 + 0.26 * t - 0.16 * t * t) * s,
                        0.82 + 0.5 * t,
                        0.18 - 0.2 * t,
                    );
                    k.main(
                        &ball,
                        Mat4::from_translation(p) * size(r * 1.7, r * 1.9, r * 1.7),
                    );
                }
            }
            [0.07, 0.03, 0.05]
        }
        "halo" => {
            let base = at(0.0, 1.42, -0.12) * Mat4::from_rotation_x(-0.2);
            k.main(&torus(0.5, 0.045, 0.0, TAU), base);
            [0.62, 0.50, 0.18]
        }
        "witch" => {
            let base = at(0.0, 0.42, -0.1) * Mat4::from_rotation_x(-0.14);
            let mut brim = cylinder(48);
            brim.map_positions(|p| {
                let d = p.x * p.x + p.z * p.z;
                Vec3::new(p.x, p.y + d * 2.6 * (p.x * 6.0).cos().abs(), p.z)
            });
            k.main(&brim, base * size(3.5, 0.07, 3.4));
            // 끝이 뒤로 꺾인 고깔
            let mut cone = MeshData::sphere(32, 28);
            cone.map_positions(|p| {
                let y = p.y + 0.5;
                let len = (p.x * p.x + p.z * p.z).sqrt().max(1e-5);
                let r = (1.0 - y).powf(0.8) * 0.5;
                let bend = y * y * y;
                Vec3::new(
                    p.x / len * r + 0.18 * bend,
                    y - 0.18 * bend * y,
                    p.z / len * r - 0.32 * bend,
                )
            });
            k.main(&cone, base * size(2.2, 1.75, 2.26));
            k.detail(
                &disc,
                base * at(0.0, 0.16, 0.0) * size(2.1, 0.22, 2.16),
                [0.26, 0.10, 0.36],
            );
            k.detail(
                &bead,
                base * at(0.0, 0.17, 1.07) * size(0.26, 0.24, 0.1),
                [0.48, 0.33, 0.07],
            );
            [0.03, 0.022, 0.045]
        }
        "goggles" => {
            // 이마 위로 올려 쓴 고글
            let base = at(0.0, 0.5, 0.0) * Mat4::from_rotation_x(-0.5);
            let mut strap = torus(1.03, 0.03, 0.0, TAU);
            strap.map_positions(|p| Vec3::new(p.x, p.y * 2.6, p.z));
            k.main(&strap, base * at(0.0, 0.0, -0.05));
            for s in [-1.0f32, 1.0] {
                let eye = base
                    * Mat4::from_rotation_y(0.36 * s)
                    * at(0.0, 0.0, 1.04)
                    * Mat4::from_rotation_x(PI * 0.5);
                k.detail(&torus(0.25, 0.06, 0.0, TAU), eye, [0.40, 0.27, 0.09]);
                k.detail(&disc, eye * size(0.5, 0.05, 0.5), [0.10, 0.30, 0.40]);
                k.detail(
                    &bead,
                    eye * at(0.07, 0.04, -0.08) * size(0.12, 0.02, 0.07),
                    [0.5, 0.5, 0.5],
                );
            }
            [0.10, 0.045, 0.02]
        }
        "sidebow" => {
            let base = at(0.66, 0.52, 0.66)
                * Mat4::from_rotation_y(0.7)
                * Mat4::from_rotation_z(-0.35)
                * size(0.30, 0.34, 0.34);
            k.main(&bow(), base);
            [0.46, 0.08, 0.14]
        }
        "foxears" => {
            let e = ear();
            for s in [-1.0f32, 1.0] {
                let m = at(0.54 * s, 0.70, -0.04)
                    * Mat4::from_rotation_z(-0.34 * s)
                    * size(0.66, 0.98, 0.34);
                k.main(&e, m);
                k.detail(
                    &e,
                    m * at(0.0, 0.05, 0.2) * size(0.62, 0.72, 0.7),
                    [0.47, 0.44, 0.40],
                );
            }
            [0.44, 0.17, 0.04]
        }
        "starpin" => {
            // 앞머리 옆에 별 셋
            for (x, y, z, r) in [
                (0.52, 0.52, 0.80, 0.15),
                (0.68, 0.30, 0.76, 0.11),
                (0.38, 0.72, 0.72, 0.09),
            ] {
                let n = Vec3::new(x, y, z).normalize();
                let turn = Mat4::from_translation(n * 1.07)
                    * Mat4::from_rotation_y(n.x.atan2(n.z))
                    * Mat4::from_rotation_x(-n.y.asin());
                let mut star = MeshData::sphere(40, 14);
                star.map_positions(|p| {
                    let a = p.x.atan2(p.y);
                    let t = ((a / (TAU / 5.0) + 0.5).rem_euclid(1.0) - 0.5).abs() * 2.0;
                    let k = 1.0 - 0.52 * t;
                    Vec3::new(p.x * k, p.y * k, p.z)
                });
                k.main(&star, turn * size(r * 2.6, r * 2.6, r * 0.7));
            }
            [0.50, 0.34, 0.06]
        }
        "fedora" => {
            let base = at(0.0, 0.42, -0.09) * Mat4::from_rotation_x(-0.12);
            let mut brim = cylinder(48);
            brim.map_positions(|p| Vec3::new(p.x, p.y + p.x * p.x * 3.4, p.z));
            k.main(&brim, base * size(2.9, 0.07, 3.0));
            // 가운데가 눌린 통
            let mut crown = MeshData::sphere(32, 24);
            crown.map_positions(|p| {
                let y = p.y.max(-0.07);
                let dent = 0.13 * (-(p.x * 5.0).powi(2)).exp() * (y * 2.0).max(0.0);
                let wall = (1.0 + (y * 2.0).max(0.0) * 0.28).min(1.25);
                Vec3::new(p.x * wall, y - dent, p.z * wall)
            });
            k.main(&crown, base * size(2.08, 2.1, 2.24));
            k.detail(
                &disc,
                base * at(0.0, 0.14, 0.0) * size(2.18, 0.2, 2.32),
                [0.025, 0.022, 0.028],
            );
            [0.17, 0.12, 0.085]
        }
        _ => return None,
    };
    Some((k, color))
}

/// 다섯 꽃잎 (꽃잎은 고르는 색, 가운데는 노랑)
fn flower(k: &mut Kit, c: Vec3, n: Vec3, p: f32, tinted: bool) {
    let bead = MeshData::sphere(14, 10);
    let u = Vec3::Y.cross(n).normalize();
    let v = n.cross(u);
    for i in 0..5 {
        let a = i as f32 * TAU / 5.0;
        let at = c + u * (a.sin() * p) + v * (a.cos() * p);
        let m = Mat4::from_translation(at) * Mat4::from_scale(Vec3::splat(p * 1.35));
        if tinted {
            k.main(&bead, m);
        }
    }
    let m = Mat4::from_translation(c + n * (p * 0.5)) * Mat4::from_scale(Vec3::splat(p * 0.95));
    k.detail(&bead, m, [0.5, 0.32, 0.05]);
}

/// 모든 머리 장식을 올린다
pub fn upload(renderer: &mut Renderer) -> Vec<Gear> {
    names()
        .filter_map(|name| {
            let (kit, color) = build(name)?;
            Some(Gear {
                name,
                main: renderer.upload_mesh(&kit.main),
                color,
                detail: (kit.detail.vertex_count() > 0).then(|| renderer.upload_mesh(&kit.detail)),
            })
        })
        .collect()
}

fn names() -> impl Iterator<Item = &'static str> {
    use terrive_shared::avatar::{Avatar, Field};
    Avatar::DEFAULT
        .choices(Field::Head)
        .iter()
        .skip(1)
        .map(|c| c.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_head_choice_has_a_shape_above_the_face() {
        for name in names() {
            let (kit, _) = build(name).unwrap_or_else(|| panic!("{name}"));
            let (lo, hi) = kit.main.bounds().unwrap();
            assert!(
                hi.y < 2.6 && hi.x < 2.0 && lo.y > -1.0,
                "{name} {lo:?} {hi:?}"
            );
        }
    }
}
