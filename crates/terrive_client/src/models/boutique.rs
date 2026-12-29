//! 부티크: 겉옷·신발·머리 묶음·귀걸이·목걸이·안경·날개·꼬리·화장을 코드로 만든다.
//!
//! 모두 girl_a의 몸에 맞춰 만들고, boy_a에는 온몸 배율(1.07)만큼 늘려 옮긴다 (두 몸은 같은 꼴이다).
//! 옷은 스웨터 몸판을 바깥으로 부풀려 만들어, 몸이 움직일 때 뼈 무게를 그대로 따른다.

use std::f32::consts::{PI, TAU};

use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, Rgb, SkinWeights, Surface};
use terrive_shared::avatar::{Avatar, Field};

use super::tailor::{
    BAKED_HAIR, Groups, Skin, braid, coil, head_box, heart, oval, ring, ring_facing,
    smooth_normals, star, sweep, torus, tube,
};
use super::{Feature, Look, OUTFIT_STYLES, Tint};
use crate::components::NightLight;
use crate::expression::Expression;
use crate::face::{Extra, Marks, eye_weights, smooth};
use crate::skeleton::Bone;
use terrive_render::Material;

/// 모델에서 흰색의 밝기
const W: f32 = 0.5;

fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn at(p: Vec3) -> Mat4 {
    Mat4::from_translation(p)
}

fn size(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_scale(v3(x, y, z))
}

fn look(bone: Bone, feature: Feature, tint: Option<Tint>, color: Rgb) -> Look {
    Look {
        color,
        outline: true,
        night: NightLight::None,
        tint,
        surface: Surface::Fine,
        bone: Some(bone),
        bend: None,
        feature,
        material: Material::Plain,
    }
}

/// 고른 색으로 칠하는 조각 (percent: 그 색의 밝기)
fn dye(field: Field, percent: u8) -> Option<Tint> {
    Some(Tint::Dye(field, percent))
}

fn rigid(mesh: MeshData, joint: u8) -> MeshData {
    let n = mesh.vertex_count();
    mesh.with_skin(vec![SkinWeights::rigid(joint); n])
        .expect("정점 수")
}

fn skinned(mesh: MeshData, f: impl Fn(Vec3) -> SkinWeights) -> MeshData {
    let skin = mesh.positions().iter().map(|p| f(*p)).collect();
    mesh.with_skin(skin).expect("정점 수")
}

/// 정점마다 (자리, 법선)으로 새 자리를 정한다. 뼈 무게는 그대로, 색은 흰색
pub(super) fn reshaped(m: &MeshData, f: impl Fn(Vec3, Vec3) -> Vec3) -> MeshData {
    let p: Vec<Vec3> = m.positions_and_normals().map(|(p, n)| f(p, n)).collect();
    let idx = m.index_list().to_vec();
    let n = smooth_normals(&p, &idx);
    let skin = (0..m.vertex_count()).map(|i| m.skin_of(i)).collect();
    MeshData::from_triangles(p, Some(n), idx)
        .and_then(|m| m.with_skin(skin))
        .expect("정점 수")
}

/// 겉으로 부풀린 껍질
fn shell(m: &MeshData, d: f32) -> MeshData {
    reshaped(m, |p, n| p + n * d)
}

/// 앞을 연다: 가운데에서 `half(y)` 안쪽의 정점을 가장자리로 모으고, 양쪽에 걸친 면은 버린다
fn opened(m: &MeshData, half: impl Fn(f32) -> f32) -> MeshData {
    let p = m.positions();
    let front = |q: Vec3| q.z > 0.02;
    let cut = m.filter(|t| {
        let inside = t.iter().filter(|i| {
            let q = p[**i];
            front(q) && q.x.abs() < half(q.y)
        });
        let left = t.iter().any(|i| p[*i].x > 0.0);
        let right = t.iter().any(|i| p[*i].x <= 0.0);
        let across = left && right && t.iter().any(|i| front(p[*i]) && half(p[*i].y) > 0.0);
        inside.count() < 3 && !across
    });
    reshaped(&cut, |q, _| {
        let w = half(q.y);
        if front(q) && q.x.abs() < w {
            v3(w * q.x.signum(), q.y, q.z)
        } else {
            q
        }
    })
}

/// 높이마다 타원인 겉면을 앞(각도 0)에서 a0부터 a1까지 두른 천. 안팎 두 겹이다.
/// profile: (높이, 옆 반지름, 앞뒤 반지름, 앞뒤 가운데)
fn drape(
    profile: &[(f32, f32, f32, f32)],
    a0: f32,
    a1: f32,
    ripple: impl Fn(f32, f32) -> f32,
) -> MeshData {
    let (rows, cols) = (20usize, 40usize);
    let last = (profile.len() - 1) as f32;
    let sample = |t: f32| {
        let i = ((t * last).floor() as usize).min(profile.len() - 2);
        let u = smooth(0.0, 1.0, t * last - i as f32) * 0.35 + (t * last - i as f32) * 0.65;
        let (a, b) = (profile[i], profile[i + 1]);
        let mix = |x: f32, y: f32| x + (y - x) * u;
        (mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2), mix(a.3, b.3))
    };
    let mut out = MeshData::default();
    for (inner, flip) in [(0.0, false), (0.003, true)] {
        let (mut p, mut idx) = (Vec::new(), Vec::new());
        for r in 0..=rows {
            let t = r as f32 / rows as f32;
            let (y, rx, rz, zc) = sample(t);
            for c in 0..=cols {
                let a = a0 + (a1 - a0) * c as f32 / cols as f32;
                let k = ripple(t, a);
                p.push(v3(
                    a.sin() * (rx - inner) * k,
                    y,
                    zc + a.cos() * (rz - inner) * k,
                ));
            }
        }
        let w = cols + 1;
        for r in 0..rows {
            for c in 0..cols {
                let a = (r * w + c) as u32;
                let (b, d, e) = (a + 1, a + w as u32, a + w as u32 + 1);
                idx.extend_from_slice(&if flip {
                    [a, b, d, b, e, d]
                } else {
                    [a, d, b, b, d, e]
                });
            }
        }
        let n = smooth_normals(&p, &idx);
        let m = MeshData::from_triangles(p, Some(n), idx).expect("천");
        out.append(&m, Mat4::IDENTITY);
    }
    out
}

/// 가까운 치마 정점의 뼈 무게를 따른다 (걸을 때 함께 흔들린다)
fn like(m: MeshData, model: &MeshData) -> MeshData {
    let q: Vec<Vec3> = model.positions().iter().step_by(3).copied().collect();
    skinned(m, |p| {
        let mut best = (f32::MAX, 0);
        for (i, s) in q.iter().enumerate() {
            let d = *s - p;
            let d = d.dot(d);
            if d < best.0 {
                best = (d, i * 3);
            }
        }
        model.skin_of(best.1)
    })
}

/// x를 뒤집은 것 (오른쪽)
fn mirrored(m: &MeshData) -> MeshData {
    let p: Vec<Vec3> = m.positions().iter().map(|p| v3(-p.x, p.y, p.z)).collect();
    let idx: Vec<u32> = m
        .index_list()
        .chunks(3)
        .flat_map(|t| [t[0], t[2], t[1]])
        .collect();
    let n = m
        .positions_and_normals()
        .map(|(_, n)| v3(-n.x, n.y, n.z))
        .collect();
    MeshData::from_triangles(p, Some(n), idx).expect("뒤집기")
}

pub(super) fn ball(out: &mut MeshData, c: Vec3, r: Vec3) {
    out.append(&MeshData::sphere(16, 10), at(c) * Mat4::from_scale(r * 2.0));
}

/// 테두리(가운데에서 본 점들)를 앞을 보는 납작한 판으로
fn plate(out: &mut MeshData, outline: &[(f32, f32)], thick: f32, m: Mat4) {
    let n = outline.len();
    let (mut p, mut idx) = (Vec::new(), Vec::new());
    for z in [thick * 0.5, -thick * 0.5] {
        p.push(v3(0.0, 0.0, z * 1.6));
        p.extend(outline.iter().map(|(x, y)| v3(*x, *y, z)));
    }
    // 테두리가 도는 쪽을 넓이의 부호로 알아낸다
    let area: f32 = (0..n)
        .map(|k| {
            let (a, b) = (outline[k], outline[(k + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    let back = (n + 1) as u32;
    for k in 0..n as u32 {
        let (mut a, mut b) = (k + 1, (k + 1) % n as u32 + 1);
        if area < 0.0 {
            std::mem::swap(&mut a, &mut b);
        }
        idx.extend_from_slice(&[0, a, b, back, back + b, back + a]);
        idx.extend_from_slice(&[a, back + a, b, b, back + a, back + b]);
    }
    let nor = smooth_normals(&p, &idx);
    let plate = MeshData::from_triangles(p, Some(nor), idx).expect("판");
    out.append(&plate, m);
}

/// 리본: 두 고리와 매듭 (너비 약 2)
pub fn bow() -> MeshData {
    let mut out = MeshData::default();
    for s in [-1.0f32, 1.0] {
        let mut wing = MeshData::sphere(20, 12);
        wing.map_positions(|p| {
            let t = p.x * s + 0.5;
            v3(p.x, p.y * (0.35 + 0.75 * t), p.z * (0.6 + 0.4 * t))
        });
        out.append(
            &wing,
            Mat4::from_rotation_z(0.18 * s) * at(v3(0.5 * s, 0.05, 0.0)) * size(1.0, 0.8, 0.4),
        );
        out.append(
            &wing,
            Mat4::from_rotation_z(-0.9 * s) * at(v3(0.45 * s, 0.0, -0.08)) * size(0.8, 0.3, 0.14),
        );
    }
    ball(&mut out, v3(0.0, 0.03, 0.05), v3(0.16, 0.18, 0.17));
    out
}

fn part_of(groups: &Groups, feature: Feature, bone: Bone) -> MeshData {
    let mut out = MeshData::default();
    for (l, m) in groups {
        if l.feature == feature && l.bone == Some(bone) {
            out.append(m, Mat4::IDENTITY);
        }
    }
    out
}

/// girl_a에 맞춰 새 부품을 모두 만든다
pub(super) fn stock(groups: &Groups, marks: &Marks) -> Groups {
    let mut out = Groups::new();
    outers(groups, &mut out);
    shoes(groups, &mut out);
    locks(groups, marks, &mut out);
    super::hair::grow(groups, marks, &mut out);
    makeup(groups, marks, &mut out);
    pupils(groups, marks, &mut out);
    glasses(groups, marks, &mut out);
    jewels(groups, marks, &mut out);
    wings(marks, &mut out);
    tails(marks, &mut out);
    out
}

// ───────── 겉옷 ─────────

fn outers(groups: &Groups, out: &mut Groups) {
    let sweater = OUTFIT_STYLES.iter().position(|s| *s == "sweater").unwrap() as u8;
    let piece = |bone| part_of(groups, Feature::Outfit(sweater), bone);
    let skirt = part_of(groups, Feature::Bottom("skirt0"), Bone::Skirt);
    let sleeves = [
        Bone::ShoulderL,
        Bone::ShoulderR,
        Bone::ArmL,
        Bone::ArmR,
        Bone::ForearmL,
        Bone::ForearmR,
    ]
    .map(|b| (b, shell(&piece(b), 0.010)));
    // 니트 단추 자리와 목둘레는 빼고, 색이 바뀌는 몸판만 부풀린다
    let mut torso = MeshData::default();
    for (l, m) in groups {
        if l.feature == Feature::Outfit(sweater)
            && l.bone == Some(Bone::Chest)
            && l.tint == Some(Tint::Outfit)
        {
            torso.append(m, Mat4::IDENTITY);
        }
    }
    let names = Avatar::DEFAULT.choices(Field::Outer);
    for (n, (_, name, _)) in names.iter().enumerate().skip(1) {
        let f = Feature::Pick(Field::Outer, n as u8);
        let main = dye(Field::OuterColor, 100);
        let base = match *name {
            "cardigan" => [0.42, 0.34, 0.24],
            "jacket" => [0.05, 0.07, 0.15],
            "coat" => [0.36, 0.24, 0.13],
            "gilet" => [0.20, 0.10, 0.05],
            "cape" => [0.10, 0.05, 0.16],
            _ => [0.47, 0.46, 0.44],
        };
        let mut trim = MeshData::default();
        let mut detail = MeshData::default();
        let mut hems = MeshData::default();
        match *name {
            "cardigan" | "jacket" | "coat" | "gilet" => {
                let puff = if *name == "gilet" { 0.009 } else { 0.013 };
                let deep = match *name {
                    "cardigan" => 0.012,
                    "gilet" => 0.020,
                    _ => 0.034,
                };
                // 위로 갈수록 벌어지는 앞섶
                let half = move |y: f32| deep + smooth(1.0, 1.15, y) * 0.038;
                let full = shell(&torso, puff);
                let front = opened(&full, half);
                let surface = Skin::of(&full);
                out.push((look(Bone::Chest, f, main, base), front));
                if *name != "gilet" {
                    for (b, m) in &sleeves {
                        out.push((look(*b, f, main, base), m.clone()));
                    }
                }
                for s in [-1.0f32, 1.0] {
                    // 앞섶 가장자리를 따라 도는 단
                    let path: Vec<Vec3> = (0..9)
                        .filter_map(|i| {
                            let y = 0.872 + i as f32 * 0.031;
                            let (p, n) = surface.at(half(y) * s, y)?;
                            Some(p + n * 0.001)
                        })
                        .collect();
                    if path.len() > 3 {
                        let r = if *name == "cardigan" { 0.0075 } else { 0.0045 };
                        sweep(&mut trim, &path, 40, |_, _| (r, r * 0.8));
                    }
                    if matches!(*name, "jacket" | "coat") {
                        // 젖힌 깃
                        let shape = [
                            (0.004, -0.062),
                            (0.034, 0.004),
                            (0.02, 0.016),
                            (0.036, 0.026),
                            (0.012, 0.05),
                            (-0.012, 0.044),
                        ];
                        let c = (s * 0.062, 1.075);
                        let l: Vec<_> = shape.iter().map(|(x, y)| (x * s, *y)).collect();
                        let l = if s > 0.0 {
                            l
                        } else {
                            l.into_iter().rev().collect()
                        };
                        trim.append(&surface.patch(c, &l, 0.006), Mat4::IDENTITY);
                    }
                    if *name != "gilet" {
                        let flap = [
                            (-0.024, -0.003),
                            (0.024, -0.003),
                            (0.024, 0.005),
                            (-0.024, 0.005),
                        ];
                        trim.append(
                            &surface.patch((s * 0.072, 0.93), &flap, 0.003),
                            Mat4::IDENTITY,
                        );
                    }
                }
                let buttons = if *name == "coat" { 3 } else { 4 };
                for i in 0..buttons {
                    let y = 0.89 + i as f32 * 0.04;
                    let sides: &[f32] = if *name == "coat" {
                        &[-1.0, 1.0]
                    } else {
                        &[1.0]
                    };
                    for s in sides {
                        if let Some((p, n)) = surface.at((half(y) + 0.011) * s, y) {
                            ball(&mut detail, p + n * 0.001, v3(0.0055, 0.0055, 0.003));
                        }
                    }
                }
                if *name == "coat" {
                    let tail = drape(
                        &[
                            (0.955, 0.128, 0.112, 0.008),
                            (0.86, 0.150, 0.130, 0.004),
                            (0.66, 0.186, 0.172, 0.0),
                            (0.45, 0.214, 0.200, -0.004),
                        ],
                        0.26,
                        TAU - 0.26,
                        |t, a| 1.0 + 0.022 * t * (a * 7.0).cos(),
                    );
                    hems = like(tail, &skirt);
                    let belt = drape(
                        &[(0.965, 0.131, 0.115, 0.008), (0.935, 0.135, 0.118, 0.007)],
                        0.26,
                        TAU - 0.26,
                        |_, _| 1.012,
                    );
                    trim.append(&belt, Mat4::IDENTITY);
                }
            }
            "cape" => {
                let fold = |t: f32, a: f32| 1.0 + 0.045 * t * t * (a * 8.0).cos();
                let cape = drape(
                    &[
                        (1.170, 0.058, 0.054, -0.008),
                        (1.166, 0.094, 0.072, -0.010),
                        (1.142, 0.140, 0.092, -0.012),
                        (1.06, 0.196, 0.118, -0.012),
                        (0.86, 0.222, 0.155, -0.012),
                        (0.60, 0.250, 0.205, -0.012),
                    ],
                    1.05,
                    TAU - 1.05,
                    fold,
                );
                hems = skinned(cape, |p| {
                    let t = smooth(1.0, 0.62, p.y) * 0.75;
                    SkinWeights::from_pairs(&[
                        (Bone::Chest.index() as u8, 1.0 - t),
                        (Bone::Skirt.index() as u8, t),
                    ])
                });
                let collar = drape(
                    &[(1.182, 0.066, 0.060, -0.008), (1.146, 0.064, 0.058, -0.008)],
                    0.7,
                    TAU - 0.7,
                    |_, _| 1.0,
                );
                trim.append(&collar, Mat4::IDENTITY);
                // 앞에서 여미는 줄과 단추
                let path = [
                    v3(-0.085, 1.118, 0.058),
                    v3(-0.03, 1.092, 0.098),
                    v3(0.03, 1.092, 0.098),
                    v3(0.085, 1.118, 0.058),
                ];
                tube(&mut detail, &path, &[0.004; 4], 1.0);
                for s in [-1.0, 1.0] {
                    ball(
                        &mut detail,
                        v3(0.085 * s, 1.118, 0.06),
                        v3(0.012, 0.012, 0.007),
                    );
                }
            }
            _ => {
                // 앞치마: 허리 아래 폭과 가슴 판
                let low = drape(
                    &[
                        (0.945, 0.129, 0.114, 0.008),
                        (0.86, 0.146, 0.132, 0.006),
                        (0.70, 0.176, 0.172, 0.0),
                        (0.55, 0.192, 0.190, 0.0),
                    ],
                    -1.05,
                    1.05,
                    |t, a| 1.02 + 0.03 * t * (a * 14.0).cos(),
                );
                hems = like(low, &skirt);
                let full = shell(&torso, 0.012);
                let surface = Skin::of(&full);
                let bib = [
                    (-0.062, -0.058),
                    (0.062, -0.058),
                    (0.058, 0.03),
                    (0.044, 0.052),
                    (-0.044, 0.052),
                    (-0.058, 0.03),
                ];
                let bib = surface.patch((0.0, 1.0), &bib, 0.002);
                out.push((
                    look(Bone::Chest, f, main, base),
                    rigid(bib, Bone::Chest.index() as u8),
                ));
                let belt = drape(
                    &[(0.958, 0.131, 0.116, 0.008), (0.932, 0.133, 0.118, 0.008)],
                    0.0,
                    TAU,
                    |_, _| 1.015,
                );
                trim.append(&belt, Mat4::IDENTITY);
                trim.append(
                    &bow(),
                    at(v3(0.0, 0.94, -0.118))
                        * Mat4::from_rotation_y(PI)
                        * size(0.062, 0.062, 0.05),
                );
                for s in [-1.0f32, 1.0] {
                    let path: Vec<Vec3> = (0..8)
                        .filter_map(|i| {
                            let y = 1.045 + i as f32 * 0.0175;
                            surface
                                .at((0.05 + i as f32 * 0.001) * s, y)
                                .map(|(p, n)| p + n * 0.002)
                        })
                        .collect();
                    if path.len() > 3 {
                        sweep(&mut trim, &path, 20, |_, _| (0.009, 0.003));
                    }
                }
            }
        }
        let chest = Bone::Chest.index() as u8;
        if hems.vertex_count() > 0 {
            out.push((look(Bone::Skirt, f, main, base), hems));
        }
        if trim.vertex_count() > 0 {
            let shade = base.map(|c| c * 0.72);
            let mut l = look(Bone::Chest, f, dye(Field::OuterColor, 72), shade);
            l.outline = false;
            out.push((l, rigid(trim, chest)));
        }
        if detail.vertex_count() > 0 {
            let l = look(Bone::Chest, f, None, [0.40, 0.29, 0.10]);
            out.push((l, rigid(detail, chest)));
        }
    }
}

// ───────── 신발 ─────────

fn shoes(groups: &Groups, out: &mut Groups) {
    for bone in [Bone::ShinL, Bone::ShinR] {
        // 양말 전체 (발목 + 정강이)가 발의 본
        let mut foot = part_of(groups, Feature::Sock(0), bone);
        foot.append(&part_of(groups, Feature::Sock(1), bone), Mat4::IDENTITY);
        // 위를 `top`에서 자른 껍질. 바닥은 땅에 붙인다
        let upto = |top: f32, d: f32| {
            let p = foot.positions();
            let low = foot.filter(|t| t.iter().any(|i| p[*i].y < top));
            reshaped(&low, |p, n| {
                let q = p + n * d;
                v3(q.x, q.y.clamp(0.003, top), q.z)
            })
        };
        let slice = |y: f32| {
            let near = foot.positions().iter().filter(|p| (p.y - y).abs() < 0.02);
            near.fold(None, |b: Option<(Vec3, Vec3)>, p| {
                Some(b.map_or((*p, *p), |(lo, hi)| {
                    (
                        v3(lo.x.min(p.x), y, lo.z.min(p.z)),
                        v3(hi.x.max(p.x), y, hi.z.max(p.z)),
                    )
                }))
            })
        };
        // 목 둘레 단
        let cuff = |top: f32, d: f32| {
            let mut m = MeshData::default();
            if let Some((lo, hi)) = slice(top) {
                let r = (hi - lo) * 0.5;
                m.append(
                    &torus(1.0, 0.16, 0.0, TAU),
                    at((lo + hi) * 0.5) * size(r.x + d, 0.045, r.z + d),
                );
            }
            skinned(m, |p| nearest(&foot, p))
        };
        let shoe = |n, tint, color| look(bone, Feature::Pick(Field::Shoes, n), tint, color);
        let main = |k| dye(Field::ShoeColor, k);
        let dark: Rgb = [0.10, 0.045, 0.02];
        // 운동화: 두꺼운 흰 밑창과 앞코, 발목까지 오는 몸통
        let p = foot.positions();
        out.push((shoe(1, main(80), [0.07, 0.13, 0.32]), upto(0.082, 0.0065)));
        out.push((shoe(1, None, [0.46, 0.46, 0.46]), upto(0.021, 0.0105)));
        let toe = foot.filter(|t| t.iter().all(|i| p[*i].z > 0.062 && p[*i].y < 0.07));
        let toe = reshaped(&toe, |p, n| {
            let q = p + n * 0.0085;
            v3(q.x, q.y.max(0.003), q.z)
        });
        out.push((shoe(1, None, [0.46, 0.46, 0.46]), toe));
        // 부츠 둘
        for (n, top, d) in [(2, 0.135, 0.008), (3, 0.262, 0.009)] {
            // 발목 위로 갈수록 넉넉하게: 바짓단이 목 밖으로 뚫고 나오지 않는다
            let roomy = upto(top, d);
            let roomy = reshaped(&roomy, |p, n| {
                let out = v3(n.x, 0.0, n.z) * (0.011 * smooth(0.060, 0.110, p.y));
                p + out
            });
            out.push((shoe(n, main(80), dark), roomy));
            out.push((
                shoe(n, main(62), dark.map(|c| c * 0.7)),
                cuff(top, d + 0.010),
            ));
            out.push((shoe(n, None, [0.03, 0.022, 0.018]), upto(0.018, d + 0.003)));
        }
        // 끈 구두: 발등이 트인 낮은 구두에 발목 끈과 앞코 장식
        let wine: Rgb = [0.20, 0.02, 0.035];
        out.push((shoe(4, main(90), wine), upto(0.034, 0.006)));
        let toe = foot.filter(|t| t.iter().all(|i| p[*i].z > 0.07 && p[*i].y < 0.07));
        let toe = reshaped(&toe, |p, n| {
            let q = p + n * 0.0062;
            v3(q.x, q.y.max(0.003), q.z)
        });
        out.push((shoe(4, main(90), wine), toe));
        out.push((shoe(4, None, [0.03, 0.022, 0.018]), upto(0.012, 0.0085)));
        out.push((shoe(4, main(90), wine), {
            let mut m = MeshData::default();
            if let Some((lo, hi)) = slice(0.100) {
                let r = (hi - lo) * 0.5;
                m.append(
                    &torus(1.0, 0.16, 0.0, TAU),
                    at((lo + hi) * 0.5) * size(r.x + 0.002, 0.04, r.z + 0.002),
                );
                ball(
                    &mut m,
                    v3((lo.x + hi.x) * 0.5, 0.1, hi.z + 0.004),
                    v3(0.007, 0.007, 0.004),
                );
            }
            skinned(m, |p| nearest(&foot, p))
        }));
    }
}

fn nearest(m: &MeshData, p: Vec3) -> SkinWeights {
    let mut best = (f32::MAX, 0);
    for (i, q) in m.positions().iter().enumerate() {
        let d = *q - p;
        if d.dot(d) < best.0 {
            best = (d.dot(d), i);
        }
    }
    m.skin_of(best.1)
}

// ───────── 머리 묶음 ─────────

/// 묶음 하나의 (머리카락, 끈)
fn lock(name: &str, top: f32, neck: f32) -> (MeshData, MeshData) {
    let mut lock = MeshData::default();
    let mut band = MeshData::default();
    let sides = [-1.0f32, 1.0];
    match name {
        "bun" => {
            let c = v3(0.0, top + 0.03, -0.075);
            coil(&mut lock, c, 0.062);
            ring(&mut band, c - v3(0.0, 0.035, -0.012), 0.046, 0.009);
        }
        "odango" => {
            for s in sides {
                let c = v3(0.092 * s, top + 0.003, -0.035);
                coil(&mut lock, c, 0.049);
                ring(&mut band, c - v3(0.018 * s, 0.03, 0.0), 0.036, 0.008);
            }
        }
        "twin" => {
            for s in sides {
                let path = [
                    v3(0.128 * s, top - 0.09, -0.04),
                    v3(0.182 * s, top - 0.085, -0.05),
                    v3(0.212 * s, top - 0.16, -0.055),
                    v3(0.208 * s, top - 0.27, -0.05),
                    v3(0.196 * s, top - 0.37, -0.035),
                    v3(0.18 * s, top - 0.44, -0.015),
                ];
                tube(
                    &mut lock,
                    &path,
                    &[0.02, 0.036, 0.043, 0.038, 0.025, 0.003],
                    0.85,
                );
                ring_facing(
                    &mut band,
                    v3(0.146 * s, top - 0.083, -0.043),
                    Vec3::X,
                    0.022,
                    0.009,
                );
            }
        }
        "lowtwin" => {
            for s in sides {
                let path = [
                    v3(0.108 * s, neck + 0.07, -0.05),
                    v3(0.14 * s, neck + 0.045, -0.03),
                    v3(0.142 * s, neck - 0.03, 0.035),
                    v3(0.13 * s, neck - 0.12, 0.085),
                    v3(0.115 * s, neck - 0.21, 0.105),
                    v3(0.105 * s, neck - 0.28, 0.108),
                ];
                tube(
                    &mut lock,
                    &path,
                    &[0.018, 0.03, 0.036, 0.032, 0.022, 0.003],
                    0.8,
                );
                ring_facing(
                    &mut band,
                    v3(0.124 * s, neck + 0.058, -0.04),
                    Vec3::X,
                    0.021,
                    0.008,
                );
            }
        }
        "drill" => {
            // 아래로 갈수록 가늘어지는 나선
            for s in sides {
                let path = [
                    v3(0.13 * s, top - 0.10, -0.035),
                    v3(0.172 * s, top - 0.12, -0.035),
                    v3(0.182 * s, top - 0.20, -0.03),
                    v3(0.18 * s, top - 0.30, -0.02),
                    v3(0.172 * s, top - 0.42, -0.005),
                ];
                sweep(&mut lock, &path, 110, |t, a| {
                    let grow = smooth(0.0, 0.16, t);
                    let r = (0.012 + 0.036 * grow) * (1.0 - 0.72 * t * t);
                    let turn = (a + t * 40.0).sin();
                    let k = r * (1.0 + 0.2 * turn);
                    (k, k)
                });
                ring_facing(
                    &mut band,
                    v3(0.146 * s, top - 0.104, -0.035),
                    Vec3::X,
                    0.021,
                    0.009,
                );
            }
        }
        "side" => {
            let path = [
                v3(0.118, top - 0.13, -0.05),
                v3(0.165, top - 0.14, -0.045),
                v3(0.185, top - 0.21, -0.01),
                v3(0.172, top - 0.31, 0.045),
                v3(0.148, top - 0.41, 0.085),
                v3(0.13, top - 0.50, 0.10),
            ];
            tube(
                &mut lock,
                &path,
                &[0.022, 0.042, 0.052, 0.046, 0.03, 0.003],
                0.82,
            );
            ring_facing(
                &mut band,
                v3(0.136, top - 0.133, -0.047),
                Vec3::X,
                0.027,
                0.01,
            );
        }
        "high" => {
            let path = [
                v3(0.0, top - 0.02, -0.09),
                v3(0.0, top + 0.035, -0.15),
                v3(0.0, top - 0.02, -0.225),
                v3(0.0, top - 0.16, -0.25),
                v3(0.0, top - 0.32, -0.235),
                v3(0.0, top - 0.48, -0.205),
            ];
            tube(
                &mut lock,
                &path,
                &[0.026, 0.05, 0.066, 0.062, 0.042, 0.004],
                0.7,
            );
            let c = v3(0.0, top + 0.01, -0.115);
            band.append(
                &torus(0.034, 0.011, 0.0, TAU),
                at(c) * Mat4::from_rotation_x(-0.8),
            );
        }
        "ahoge" => {
            // 정수리에서 휘어 오르는 한 가닥
            for (x, lean, r) in [(0.004, 0.055, 0.009), (-0.004, 0.022, 0.006)] {
                let path = [
                    v3(x, top - 0.014, -0.02),
                    v3(x + lean * 0.1, top + 0.035, -0.022),
                    v3(x + lean * 0.7, top + 0.062, -0.012),
                    v3(x + lean * 1.4, top + 0.045, 0.004),
                ];
                tube(&mut lock, &path, &[r, r * 1.15, r * 0.8, 0.0008], 0.55);
            }
        }
        "crownbraid" => {
            let r = 0.139;
            let path: Vec<Vec3> = (0..=12)
                .map(|i| {
                    let a = PI * (0.04 + 0.92 * i as f32 / 12.0);
                    v3(
                        a.cos() * r,
                        top - 0.112 + a.sin() * 0.127,
                        0.012 + a.sin() * 0.012,
                    )
                })
                .collect();
            sweep(&mut lock, &path, 160, |t, a| {
                let side = if a.cos() > 0.0 { 0.0 } else { 0.5 };
                let bump = (PI * (t * 17.0 + side)).sin().abs().powf(0.6);
                let k = 0.0135
                    * (0.72 + 0.28 * bump)
                    * (t * 14.0).min((1.0 - t) * 14.0).clamp(0.3, 1.0);
                (k * 1.15, k)
            });
            for s in sides {
                ball(
                    &mut band,
                    v3(0.137 * s, top - 0.1, 0.012),
                    v3(0.009, 0.012, 0.012),
                );
            }
        }
        "onebraid" => {
            let path = [
                v3(0.06, neck + 0.04, -0.09),
                v3(0.115, neck - 0.005, -0.045),
                v3(0.125, neck - 0.06, 0.05),
                v3(0.092, neck - 0.14, 0.112),
                v3(0.082, neck - 0.25, 0.122),
                v3(0.08, neck - 0.32, 0.12),
            ];
            braid(&mut lock, &path, 0.043);
            ring(&mut band, v3(0.08, neck - 0.322, 0.12), 0.02, 0.009);
        }
        _ => {
            for s in sides {
                // 어깨 앞으로 내려오는 땋은 머리: 마디마다 볼록하다
                let path = [
                    v3(0.112 * s, neck + 0.075, -0.015),
                    v3(0.124 * s, neck + 0.01, 0.03),
                    v3(0.112 * s, neck - 0.06, 0.085),
                    v3(0.1 * s, neck - 0.13, 0.115),
                    v3(0.096 * s, neck - 0.2, 0.122),
                ];
                braid(&mut lock, &path, 0.03);
                ring(&mut band, v3(0.096 * s, neck - 0.203, 0.122), 0.014, 0.008);
            }
        }
    }
    (lock, band)
}

/// 어떤 머리에나 덧붙이는 묶음들
fn locks(groups: &Groups, marks: &Marks, out: &mut Groups) {
    let Some((head_lo, head_hi)) = head_box(groups) else {
        return;
    };
    let (top, neck) = (head_hi.y, head_lo.y);
    for (n, (_, name, _)) in Avatar::DEFAULT
        .choices(Field::HairAdd)
        .iter()
        .enumerate()
        .skip(1)
    {
        let feature = Feature::Pick(Field::HairAdd, n as u8);
        let hair = super::hair::hair_look(feature);
        let tie = Look {
            color: [0.227, 0.036, 0.024],
            tint: None,
            material: Material::Plain,
            ..hair
        };
        let (strand, band) = lock(name, top, neck);
        let n = strand.vertex_count();
        let strand = strand.with_colors(vec![BAKED_HAIR; n]).expect("정점 수");
        let strand = tipped(strand, None);
        out.push((hair, lengthened(swinging(strand, neck, top), marks)));
        if band.vertex_count() > 0 {
            out.push((tie, lengthened(swinging(band, neck, top), marks)));
        }
    }
}

/// 머리뼈를 따르되 아래로 갈수록 머리카락 용수철 뼈를 따라 흔들린다
fn swinging(mesh: MeshData, neck: f32, top: f32) -> MeshData {
    skinned(mesh, |p| {
        let t = ((top - 0.08 - p.y) / (top - neck + 0.1)).clamp(0.0, 1.0) * 0.8;
        SkinWeights::from_pairs(&[
            (Bone::Head.index() as u8, 1.0 - t),
            (Bone::Hair.index() as u8, t),
        ])
    })
}

/// 귀밑 아래 정점은 길이를 조절하는 뼈로 옮겨 단다 (경계 높이에서는 두 뼈가 같은 자리라 끊기지 않는다)
pub(super) fn lengthened(mesh: MeshData, marks: &Marks) -> MeshData {
    let skin = (0..mesh.vertex_count())
        .map(|i| {
            let mut s = mesh.skin_of(i);
            if mesh.positions()[i].y < marks.hair_y {
                for j in &mut s.joints {
                    if *j == Bone::Head.index() as u8 {
                        *j = Extra::HeadLong.joint();
                    } else if *j == Bone::Hair.index() as u8 {
                        *j = Extra::HairLong.joint();
                    }
                }
            }
            s
        })
        .collect();
    mesh.with_skin(skin).expect("정점 수")
}

/// 머리카락 정점에 끝 자리(0 뿌리 ~ 1 끝)를 적는다 (끝 물들임 셰이더가 읽는다)
pub(super) fn tipped(mesh: MeshData, span: Option<(f32, f32)>) -> MeshData {
    let Some((lo, hi)) = mesh.bounds() else {
        return mesh;
    };
    let (low, high) = span.unwrap_or((lo.y, hi.y));
    let long = (high - low).max(0.05);
    let uv = mesh
        .positions()
        .iter()
        .enumerate()
        .map(|(i, p)| {
            // 빚은 머리는 결(uv.y)을 남긴다
            let [u, v] = mesh.uv(i);
            let flow = if u == super::hair::FLOW { v } else { 0.0 };
            [((high - p.y) / long).clamp(0.0, 1.0), flow]
        })
        .collect();
    mesh.with_uvs(uv).expect("정점 수")
}

// ───────── 얼굴 ─────────

/// 머리통 앞쪽 살갗
fn face_skin(groups: &Groups) -> MeshData {
    let mut head = MeshData::default();
    for (l, m) in groups {
        if l.bone == Some(Bone::Head) && l.tint == Some(Tint::Skin) && l.feature == Feature::None {
            head.append(m, Mat4::IDENTITY);
        }
    }
    let p = head.positions();
    head.filter(|t| t.iter().all(|i| p[*i].z > 0.01 && p[*i].y < 1.42))
}

fn makeup(groups: &Groups, m: &Marks, out: &mut Groups) {
    let face = face_skin(groups);
    let skin = Skin::of(&face);
    let paint = |field, percent| {
        let mut l = look(
            Bone::Head,
            Feature::Paint(field),
            Some(Tint::Makeup(field, percent)),
            [W; 3],
        );
        l.outline = false;
        l.material = Material::Skin;
        l
    };
    // 눈 화장: 눈두덩에 겹친 타원 셋
    for (layer, (k, amount)) in [(1.0, 24), (0.84, 40), (0.68, 55)].into_iter().enumerate() {
        for s in [1.0f32, -1.0] {
            let shape = oval(0.036 * k, 0.0235 * k);
            let c = ((m.eye.x + 0.003) * s, m.eye.y + 0.0095);
            let p = skin.patch(c, &shape, 0.0008 + layer as f32 * 0.00025);
            out.push((
                paint(Field::EyeShadow, amount),
                skinned(p, |v| eye_weights(v, m)),
            ));
        }
    }
    // 입술: 위아래 두 덩이가 겹친 모양
    for (layer, (k, amount)) in [(1.0, 45), (0.72, 70)].into_iter().enumerate() {
        let lips: Vec<(f32, f32)> = (0..24)
            .map(|i| {
                let a = TAU * i as f32 / 24.0;
                let dip = if a.sin() > 0.0 {
                    1.0 - 0.35 * (-(a.cos() * 4.0).powi(2)).exp()
                } else {
                    1.15
                };
                (a.cos() * 0.0125 * k, a.sin() * 0.0048 * k * dip)
            })
            .collect();
        let p = skin.patch(
            (0.0, m.mouth.y - 0.0006),
            &lips,
            0.0006 + layer as f32 * 0.0002,
        );
        out.push((paint(Field::Lip, amount), rigid(p, Extra::Mouth.joint())));
    }
}

/// 눈동자 속 그림: 뜬 눈이 있는 표정마다 하나씩
fn pupils(groups: &Groups, marks: &Marks, out: &mut Groups) {
    for expr in Expression::ALL {
        let feature = Feature::Face { expr, blink: true };
        for left in [true, false] {
            let mut iris = MeshData::default();
            for (l, m) in groups {
                if l.feature == feature && l.tint == Some(Tint::Eye { left }) {
                    iris.append(m, Mat4::IDENTITY);
                }
            }
            let Some((lo, hi)) = iris.bounds() else {
                continue;
            };
            let c = ((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5);
            let r = (hi.x - lo.x).min(hi.y - lo.y) * 0.5;
            let skin = Skin::of(&iris);
            let mut add = |kind: u8, color: Rgb, dx: f32, dy: f32, shape: Vec<(f32, f32)>| {
                let shape: Vec<_> = shape.iter().map(|(x, y)| (x * r, y * r)).collect();
                let m = skin.patch((c.0 + dx * r, c.1 + dy * r), &shape, 0.0011);
                if m.vertex_count() > 0 {
                    let f = Feature::Pupil { expr, kind };
                    let mut l = look(Bone::Head, f, None, color);
                    l.outline = false;
                    l.material = Material::Skin;
                    out.push((l, skinned(m, |v| eye_weights(v, marks))));
                }
            };
            let light = [0.62, 0.58, 0.50];
            let dark = [0.012, 0.008, 0.014];
            add(1, light, 0.0, 0.0, star(0.52));
            add(2, [0.62, 0.20, 0.30], 0.0, 0.0, heart(0.46));
            add(3, dark, 0.0, 0.0, oval(0.16, 0.74));
            for i in 0..5 {
                let a = TAU * i as f32 / 5.0;
                add(4, light, a.sin() * 0.27, a.cos() * 0.27, oval(0.2, 0.2));
            }
            add(4, [0.55, 0.38, 0.06], 0.0, 0.0, oval(0.14, 0.14));
            for i in 0..14 {
                let a = TAU * i as f32 / 14.0;
                add(5, light, a.sin() * 0.5, a.cos() * 0.5, oval(0.13, 0.13));
            }
            add(6, light, 0.0, 0.0, oval(0.1, 0.6));
            add(6, light, 0.0, 0.0, oval(0.6, 0.1));
            for (x, y, k) in [
                (-0.3, 0.1, 0.2),
                (0.26, -0.22, 0.24),
                (0.1, 0.36, 0.14),
                (-0.12, -0.42, 0.13),
                (0.42, 0.18, 0.1),
            ] {
                add(7, light, x, y, star(k));
            }
        }
    }
}

// ───────── 안경 ─────────

fn glasses(groups: &Groups, m: &Marks, out: &mut Groups) {
    let names = Avatar::DEFAULT.choices(Field::Glasses);
    let head = Bone::Head.index() as u8;
    let front = m.eye.z + 0.026;
    for (n, (_, name, _)) in names.iter().enumerate().skip(2) {
        let f = Feature::Pick(Field::Glasses, n as u8);
        let mut frame = MeshData::default();
        let mut lens = MeshData::default();
        let r = 0.034;
        let c = v3(m.eye.x + 0.001, m.eye.y - 0.002, front);
        let turn = |s: f32| at(v3(c.x * s, c.y, c.z)) * Mat4::from_rotation_y(0.2 * s);
        // 테두리 모양을 따라 도는 대롱
        let rim = |out: &mut MeshData, shape: &[(f32, f32)], thick: f32, m: Mat4| {
            let mut path: Vec<Vec3> = shape.iter().map(|(x, y)| v3(*x, *y, 0.0)).collect();
            path.push(path[0]);
            path.push(path[1]);
            let mut t = MeshData::default();
            hoop(&mut t, &path, thick);
            out.append(&t, m);
        };
        if *name == "patch" {
            let face = face_skin(groups);
            let skin = Skin::of(&face);
            let cover = skin.patch((m.eye.x, m.eye.y), &oval(0.040, 0.034), 0.0125);
            let edge = skin.patch((m.eye.x, m.eye.y), &oval(0.043, 0.037), 0.0085);
            frame.append(&cover, Mat4::IDENTITY);
            frame.append(&edge, Mat4::IDENTITY);
            let strap: Vec<Vec3> = (0..14)
                .filter_map(|i| {
                    let x = 0.115 - i as f32 * 0.0165;
                    let y = m.eye.y - 0.012 + (0.115 - x) * 0.42;
                    skin.at(x, y.min(1.415)).map(|(p, n)| p + n * 0.0075)
                })
                .collect();
            if strap.len() > 3 {
                sweep(&mut frame, &strap, 40, |_, _| (0.0032, 0.0018));
            }
            let l = look(
                Bone::Head,
                f,
                dye(Field::GlassesColor, 90),
                [0.02, 0.018, 0.024],
            );
            out.push((l, rigid(frame, head)));
            continue;
        }
        let square: Vec<(f32, f32)> = (0..28)
            .map(|i| {
                let a = TAU * i as f32 / 28.0;
                let sq = |v: f32| v.signum() * v.abs().powf(0.45);
                (sq(a.cos()) * r * 1.02, sq(a.sin()) * r * 0.74)
            })
            .collect();
        let shape = match *name {
            "round" => oval(r, r),
            "hearts" => heart(r * 1.12),
            _ => square,
        };
        for s in [-1.0, 1.0] {
            rim(&mut frame, &shape, 0.0019, turn(s));
            if matches!(*name, "shades" | "hearts") {
                plate(&mut lens, &shape, 0.002, turn(s));
            }
            // 다리: 귀 위로
            let arm = [
                v3((c.x + r * 0.98) * s, c.y + 0.006, front - 0.010),
                v3(0.098 * s, c.y + 0.006, front - 0.035),
                v3(0.112 * s, c.y + 0.004, 0.03),
                v3(0.122 * s, c.y - 0.002, -0.02),
            ];
            tube(&mut frame, &arm, &[0.0019; 4], 1.0);
        }
        let inner = c.x - r;
        let bridge = [
            v3(-inner - 0.004, c.y + 0.006, front + 0.004),
            v3(-inner * 0.4, c.y + 0.012, front + 0.009),
            v3(inner * 0.4, c.y + 0.012, front + 0.009),
            v3(inner + 0.004, c.y + 0.006, front + 0.004),
        ];
        tube(&mut frame, &bridge, &[0.0023; 4], 1.0);
        let base = match *name {
            "round" => [0.40, 0.28, 0.08],
            "hearts" => [0.46, 0.08, 0.16],
            _ => [0.02, 0.02, 0.024],
        };
        let mut l = look(Bone::Head, f, dye(Field::GlassesColor, 90), base);
        l.outline = false;
        out.push((l, rigid(frame, head)));
        if lens.vertex_count() > 0 {
            let (tint, color) = if *name == "hearts" {
                (dye(Field::GlassesColor, 120), [0.52, 0.16, 0.26])
            } else {
                (None, [0.03, 0.032, 0.045])
            };
            let mut l = look(Bone::Head, f, tint, color);
            l.outline = false;
            out.push((l, rigid(lens, head)));
        }
    }
}

/// 닫힌 길을 따라 도는 가는 테 (앞을 보는 평면 위)
fn hoop(out: &mut MeshData, path: &[Vec3], r: f32) {
    let (n, sides) = (path.len() - 2, 8usize);
    let (mut p, mut idx) = (Vec::new(), Vec::new());
    for i in 0..=n {
        let k = i % n;
        let dir = (path[k + 1] - path[(k + n - 1) % n]).normalize();
        let u = dir.cross(Vec3::Z);
        for j in 0..=sides {
            let a = TAU * j as f32 / sides as f32;
            p.push(path[k] + u * (a.cos() * r) + Vec3::Z * (a.sin() * r));
        }
    }
    let row = sides + 1;
    for i in 0..n {
        for j in 0..sides {
            let a = (i * row + j) as u32;
            let (b, c, d) = (a + 1, a + row as u32, a + row as u32 + 1);
            idx.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    let nor = smooth_normals(&p, &idx);
    // 면이 안쪽을 보면 뒤집는다
    let out_ward = (nor[0]).dot(p[0] - path[0]) > 0.0;
    if !out_ward {
        for t in idx.chunks_mut(3) {
            t.swap(1, 2);
        }
    }
    let nor = smooth_normals(&p, &idx);
    let m = MeshData::from_triangles(p, Some(nor), idx).expect("테");
    out.append(&m, Mat4::IDENTITY);
}

// ───────── 장신구 ─────────

fn jewels(groups: &Groups, m: &Marks, out: &mut Groups) {
    let head = Bone::Head.index() as u8;
    let chest = Bone::Chest.index() as u8;
    let gold: Rgb = [0.46, 0.31, 0.07];
    let silver: Rgb = [0.42, 0.42, 0.45];
    let push =
        |out: &mut Groups, field, n: usize, bone: Bone, tint, color, mesh: MeshData, joint| {
            if mesh.vertex_count() > 0 {
                let mut l = look(bone, Feature::Pick(field, n as u8), tint, color);
                l.outline = false;
                out.push((l, rigid(mesh, joint)));
            }
        };
    let jewel = dye(Field::JewelColor, 105);
    // 귀걸이: 귓불은 머리카락 앞쪽, 볼 옆
    for (n, (_, name, _)) in Avatar::DEFAULT
        .choices(Field::Ears)
        .iter()
        .enumerate()
        .skip(1)
    {
        let (mut main, mut hook) = (MeshData::default(), MeshData::default());
        for s in [-1.0f32, 1.0] {
            let lobe = v3(0.121 * s, m.eye.y - 0.058, 0.012);
            let side = |y: f32| at(lobe + v3(0.004 * s, y, 0.0)) * Mat4::from_rotation_y(0.9 * s);
            if *name != "stud" {
                ball(&mut hook, lobe, v3(0.0035, 0.0035, 0.0035));
            }
            match *name {
                "stud" => ball(&mut main, lobe, v3(0.0075, 0.0075, 0.0075)),
                "hoop" => main.append(
                    &torus(0.017, 0.0024, 0.0, TAU),
                    side(-0.018) * Mat4::from_rotation_x(PI * 0.5),
                ),
                "star" => plate(&mut main, &star(0.014), 0.004, side(-0.018)),
                "heart" => plate(&mut main, &heart(0.012), 0.005, side(-0.017)),
                "drop" => {
                    let mut drop = MeshData::sphere(16, 12);
                    drop.map_positions(|p| {
                        let k = 1.0 - smooth(-0.1, 0.5, p.y) * 0.9;
                        v3(p.x * k, p.y, p.z * k)
                    });
                    main.append(
                        &drop,
                        at(lobe - v3(0.0, 0.022, 0.0)) * size(0.016, 0.034, 0.016),
                    );
                }
                // 줄 끝에 길게 늘어진 보석
                "long" => {
                    let down = |y: f32| lobe - v3(0.0, y, 0.0);
                    sweep(&mut hook, &[lobe, down(0.02), down(0.04)], 6, |_, _| {
                        (0.0012, 0.0012)
                    });
                    ball(&mut main, down(0.022), v3(0.004, 0.004, 0.004));
                    ball(&mut main, down(0.05), v3(0.0062, 0.0135, 0.0062));
                }
                // 부채꼴로 늘어진 보석들
                "chandelier" => {
                    ball(&mut main, lobe, v3(0.006, 0.006, 0.005));
                    hook.append(&torus(0.013, 0.0016, PI, TAU), {
                        side(-0.012) * Mat4::from_rotation_x(-PI * 0.5)
                    });
                    for i in -2i32..=2 {
                        let x = i as f32 * 0.0058;
                        let y = -0.026 - 0.0055 * (2 - i.abs()) as f32;
                        let p = side(0.0).transform_point(v3(x, y, 0.0));
                        ball(&mut main, p, v3(0.0028, 0.0058, 0.0028));
                    }
                }
                _ => plate(&mut main, &moon(0.0145), 0.004, side(-0.018)),
            }
        }
        let base = match *name {
            "drop" => [0.10, 0.28, 0.46],
            "heart" => [0.46, 0.09, 0.16],
            "stud" => [0.48, 0.45, 0.42],
            "long" | "chandelier" => [0.30, 0.42, 0.50],
            _ => gold,
        };
        push(out, Field::Ears, n, Bone::Head, jewel, base, main, head);
        push(out, Field::Ears, n, Bone::Head, None, gold, hook, head);
    }
    // 목걸이: 목 살갗의 굵기를 재어 두른다
    let mut neck = MeshData::default();
    for (l, m) in groups {
        if l.bone == Some(Bone::Chest) && l.tint == Some(Tint::Skin) {
            neck.append(m, Mat4::IDENTITY);
        }
    }
    let round = |y: f32| {
        let near = neck.positions().iter().filter(|p| (p.y - y).abs() < 0.012);
        let (lo, hi) = near.fold((v3(9.0, y, 9.0), v3(-9.0, y, -9.0)), |(lo, hi), p| {
            (
                v3(lo.x.min(p.x), y, lo.z.min(p.z)),
                v3(hi.x.max(p.x), y, hi.z.max(p.z)),
            )
        });
        if hi.x < lo.x {
            (v3(0.0, y, 0.0), v3(0.036, 1.0, 0.036))
        } else {
            (
                (lo + hi) * 0.5,
                v3((hi.x - lo.x) * 0.5, 1.0, (hi.z - lo.z) * 0.5),
            )
        }
    };
    let (c, r) = round(1.176);
    let front = c + v3(0.0, 0.0, r.z + 0.004);
    // 몸판 위에 늘어뜨리는 줄: 앞으로 갈수록 내려간다
    let drop_ring = |deep: f32, y: f32| {
        move |a: f32| {
            let f = (a.cos() * 0.5 + 0.5).powf(1.5);
            v3(
                a.sin() * (0.050 + 0.008 * f),
                y - deep * f,
                0.004 + a.cos() * (0.046 + (0.036 + (deep - 0.03) * 0.9) * f),
            )
        }
    };
    for (n, (_, name, _)) in Avatar::DEFAULT
        .choices(Field::Necklace)
        .iter()
        .enumerate()
        .skip(1)
    {
        let (mut main, mut chain) = (MeshData::default(), MeshData::default());
        let belt = |out: &mut MeshData, h: f32| {
            let mut t = torus(1.0, 0.05, 0.0, TAU);
            t.map_positions(|p| v3(p.x, p.y * h / 0.05, p.z));
            out.append(&t, at(c) * size(r.x + 0.002, 1.0, r.z + 0.002));
        };
        let string = |out: &mut MeshData, path: &dyn Fn(f32) -> Vec3, thick: f32| {
            let path: Vec<Vec3> = (0..=24).map(|i| path(TAU * i as f32 / 24.0)).collect();
            sweep(out, &path, 72, |_, _| (thick, thick));
        };
        let mut base = gold;
        match *name {
            "choker" => {
                belt(&mut main, 0.0065);
                ball(
                    &mut chain,
                    front - v3(0.0, 0.004, 0.0),
                    v3(0.005, 0.006, 0.004),
                );
                base = [0.03, 0.025, 0.03];
            }
            "bell" => {
                belt(&mut main, 0.0075);
                ball(
                    &mut chain,
                    front - v3(0.0, 0.012, -0.006),
                    v3(0.012, 0.012, 0.012),
                );
                base = [0.42, 0.05, 0.07];
            }
            "pendant" | "starlace" => {
                let f = drop_ring(0.075, 1.165);
                string(&mut chain, &f, 0.0014);
                let p = f(0.0) + v3(0.0, -0.012, 0.004);
                if *name == "pendant" {
                    ball(&mut main, p, v3(0.009, 0.012, 0.006));
                    base = [0.06, 0.26, 0.40];
                } else {
                    plate(&mut main, &star(0.0145), 0.005, at(p));
                }
            }
            "pearl" => {
                let f = drop_ring(0.03, 1.163);
                for i in 0..34 {
                    ball(
                        &mut main,
                        f(TAU * i as f32 / 34.0),
                        v3(0.0056, 0.0056, 0.0056),
                    );
                }
                base = [0.49, 0.46, 0.43];
            }
            // 길이가 다른 세 줄: 진주, 가는 사슬, 구슬이 달린 긴 사슬
            "layers" => {
                let f = drop_ring(0.026, 1.163);
                for i in 0..40 {
                    let p = f(TAU * i as f32 / 40.0);
                    ball(&mut main, p, v3(0.0042, 0.0042, 0.0042));
                }
                for (deep, n) in [(0.052, 3), (0.084, 1)] {
                    let f = drop_ring(deep, 1.165);
                    string(&mut chain, &f, 0.0014);
                    for i in 0..n {
                        let a = (i as f32 - (n - 1) as f32 * 0.5) * 0.42;
                        let r = if n == 1 { 0.0085 } else { 0.0055 };
                        let p = f(a) - v3(0.0, r, -0.003);
                        ball(&mut main, p, v3(r, r * 1.25, r * 0.8));
                    }
                }
                base = [0.49, 0.46, 0.43];
            }
            // 목선을 따라 늘어선 보석: 가운데로 갈수록 크다
            "gems" => {
                let f = drop_ring(0.042, 1.164);
                string(&mut chain, &f, 0.0018);
                for i in -8i32..=8 {
                    let a = i as f32 * 0.20;
                    let big = 1.0 - i.abs() as f32 / 11.0;
                    let r = 0.0072 * big;
                    let p = f(a) - v3(0.0, r * 1.1, -0.003);
                    ball(&mut main, p, v3(r * 0.82, r * 1.4, r * 0.7));
                    ball(&mut chain, f(a), v3(0.0026, 0.0026, 0.0026));
                }
                base = [0.30, 0.42, 0.50];
            }
            _ => {
                main.append(
                    &bow(),
                    at(front + v3(0.0, -0.016, 0.012)) * size(0.034, 0.036, 0.034),
                );
                base = [0.30, 0.03, 0.05];
            }
        }
        push(
            out,
            Field::Necklace,
            n,
            Bone::Chest,
            jewel,
            base,
            main,
            chest,
        );
        push(
            out,
            Field::Necklace,
            n,
            Bone::Chest,
            None,
            gold,
            chain,
            chest,
        );
    }
    // 손목
    let wrist = v3(0.1655, 0.846, 0.003);
    let tilt = at(wrist) * Mat4::from_rotation_z(0.18);
    for (n, (_, name, _)) in Avatar::DEFAULT
        .choices(Field::Wrist)
        .iter()
        .enumerate()
        .skip(1)
    {
        let (mut main, mut detail) = (MeshData::default(), MeshData::default());
        let r = 0.0295;
        let mut base = gold;
        match *name {
            "watch" => {
                let mut t = torus(r, 0.004, 0.0, TAU);
                t.map_positions(|p| v3(p.x, p.y * 2.2, p.z));
                main.append(&t, tilt);
                let face = tilt * at(v3(r + 0.003, 0.0, 0.0)) * Mat4::from_rotation_y(PI * 0.5);
                plate(&mut detail, &oval(0.0145, 0.0145), 0.007, face);
                base = [0.06, 0.035, 0.022];
            }
            "beads" => {
                for i in 0..16 {
                    let a = TAU * i as f32 / 16.0;
                    let p = tilt.transform_point(v3(a.cos() * r, 0.0, a.sin() * r));
                    ball(&mut main, p, v3(0.0066, 0.0066, 0.0066));
                }
                base = [0.40, 0.14, 0.22];
            }
            "gembangle" => {
                for y in [-0.006, 0.006] {
                    detail.append(&torus(r, 0.0018, 0.0, TAU), tilt * at(v3(0.0, y, 0.0)));
                }
                for i in 0..14 {
                    let a = TAU * i as f32 / 14.0;
                    let p = tilt.transform_point(v3(a.cos() * r, 0.0, a.sin() * r));
                    ball(&mut main, p, v3(0.0045, 0.0052, 0.0045));
                }
                base = [0.30, 0.42, 0.50];
            }
            _ => {
                for y in [-0.008, 0.0, 0.008] {
                    main.append(&torus(r, 0.0024, 0.0, TAU), tilt * at(v3(0.0, y, 0.0)));
                }
            }
        }
        let j = Bone::ForearmL.index() as u8;
        push(out, Field::Wrist, n, Bone::ForearmL, jewel, base, main, j);
        push(
            out,
            Field::Wrist,
            n,
            Bone::ForearmL,
            None,
            silver,
            detail,
            j,
        );
    }
}

fn moon(r: f32) -> Vec<(f32, f32)> {
    let outer = (0..=14).map(|i| {
        let a = PI * 0.3 + PI * 1.4 * i as f32 / 14.0;
        (a.cos() * r, a.sin() * r)
    });
    let inner = (1..14).rev().map(|i| {
        let a = PI * 0.3 + PI * 1.4 * i as f32 / 14.0;
        (a.cos() * r * 0.62 + r * 0.24, a.sin() * r * 0.74)
    });
    // 판의 가운데가 초승달 안에 오도록 옮긴다
    outer.chain(inner).map(|(x, y)| (x + r * 0.62, y)).collect()
}

// ───────── 날개와 꼬리 ─────────

fn wings(m: &Marks, out: &mut Groups) {
    for (n, (_, name, _)) in Avatar::DEFAULT
        .choices(Field::Wings)
        .iter()
        .enumerate()
        .skip(1)
    {
        let f = Feature::Pick(Field::Wings, n as u8);
        let (mut main, mut detail) = (MeshData::default(), MeshData::default());
        // 왼쪽 날개를 등에서 옆으로 뻗은 평면 위에 만들고, 뒤로 살짝 젖힌다
        let root = at(m.wing) * Mat4::from_rotation_y(0.55);
        let lobe = |out: &mut MeshData, turn: f32, long: f32, wide: f32, z: f32| {
            let mut leaf = MeshData::sphere(28, 16);
            leaf.map_positions(|p| {
                // 뿌리는 뾰족하고 끝은 둥글다
                let t = p.x + 0.5;
                v3(t, p.y * (0.25 + 0.9 * t), p.z)
            });
            out.append(
                &leaf,
                root * Mat4::from_rotation_z(turn) * size(long, wide, z),
            );
        };
        let mut base = [0.48, 0.48, 0.49];
        let mut spot = [0.03, 0.025, 0.04];
        match *name {
            "angel" => {
                // 깃털 세 겹: 바깥으로 갈수록 길고 아래로 처진다
                for (row, (count, long, drop)) in
                    [(9, 0.34, 0.0), (7, 0.22, 0.018), (5, 0.13, 0.03)]
                        .into_iter()
                        .enumerate()
                {
                    for i in 0..count {
                        let t = i as f32 / (count - 1) as f32;
                        let turn = 0.75 - t * 1.75;
                        let start = v3(0.02 + (1.0 - t) * 0.10, drop + (1.0 - t) * 0.075, 0.0);
                        let len = long * (0.62 + 0.38 * (1.0 - t));
                        let mut feather = MeshData::sphere(14, 10);
                        feather.map_positions(|p| {
                            let u = p.x + 0.5;
                            v3(u, p.y * (0.6 + 0.6 * u) - u * u * 0.12, p.z)
                        });
                        main.append(
                            &feather,
                            root * at(start + v3(0.0, 0.0, row as f32 * -0.009))
                                * Mat4::from_rotation_z(turn)
                                * size(len, 0.062, 0.012),
                        );
                    }
                }
                let arm = [
                    v3(0.0, 0.0, -0.008),
                    v3(0.05, 0.07, -0.02),
                    v3(0.12, 0.10, -0.02),
                    v3(0.17, 0.08, -0.012),
                ]
                .map(|p| root.transform_point(p));
                tube(&mut main, &arm, &[0.012, 0.018, 0.015, 0.006], 0.9);
            }
            "butterfly" | "fairy" => {
                let slim = if *name == "fairy" { 0.62 } else { 1.0 };
                lobe(&mut main, 0.72, 0.36, 0.27 * slim, 0.02);
                lobe(&mut main, -0.42, 0.25, 0.20 * slim, 0.018);
                if *name == "butterfly" {
                    lobe(&mut detail, 0.72, 0.40, 0.31, 0.007);
                    lobe(&mut detail, -0.42, 0.285, 0.238, 0.006);
                    base = [0.10, 0.30, 0.50];
                    let mut add = |turn: f32, r: f32, k: f32| {
                        let c = Mat4::from_rotation_z(turn).transform_point(v3(r, 0.0, 0.0));
                        ball(&mut detail, root.transform_point(c), v3(k, k, 0.013));
                    };
                    add(0.95, 0.29, 0.014);
                    add(0.72, 0.31, 0.017);
                    add(0.48, 0.29, 0.013);
                    add(-0.42, 0.19, 0.015);
                } else {
                    base = [0.34, 0.46, 0.44];
                    spot = [0.50, 0.50, 0.46];
                    for (turn, long) in [(0.72, 0.32), (0.92, 0.27), (0.5, 0.27), (-0.42, 0.21)] {
                        let end = Mat4::from_rotation_z(turn).transform_point(v3(long, 0.0, 0.0));
                        let path =
                            [v3(0.0, 0.0, 0.0), end * 0.5, end].map(|p| root.transform_point(p));
                        tube(&mut detail, &path, &[0.012, 0.0115, 0.003], 1.0);
                    }
                }
            }
            _ => {
                // 박쥐: 손가락뼈 넷 사이에 막
                let tips = [(0.20, 0.20), (0.33, 0.10), (0.30, -0.03), (0.19, -0.11)];
                let hand = (0.14, 0.13);
                let mut shape = vec![(0.0, 0.03), (0.06, 0.10), hand];
                for (i, (x, y)) in tips.iter().enumerate() {
                    if i > 0 {
                        let p = tips[i - 1];
                        // 끝과 끝 사이는 안으로 움푹
                        for t in [0.3f32, 0.5, 0.7] {
                            let sag = 0.76 + (t - 0.5f32).abs() * 0.55;
                            let q = (p.0 + (x - p.0) * t, p.1 + (y - p.1) * t);
                            shape.push((
                                hand.0 + (q.0 - hand.0) * sag,
                                hand.1 + (q.1 - hand.1) * sag,
                            ));
                        }
                    }
                    shape.push((*x, *y));
                }
                shape.push((0.09, -0.04));
                shape.push((0.0, -0.05));
                let c = (0.12, 0.04);
                let shape: Vec<_> = shape.iter().map(|(x, y)| (x - c.0, y - c.1)).collect();
                plate(&mut main, &shape, 0.005, root * at(v3(c.0, c.1, 0.0)));
                let bone = |to: (f32, f32)| {
                    [
                        v3(hand.0, hand.1, -0.004),
                        v3((hand.0 + to.0) * 0.5, (hand.1 + to.1) * 0.5 + 0.008, -0.006),
                        v3(to.0, to.1, -0.002),
                    ]
                    .map(|p| root.transform_point(p))
                };
                for t in tips {
                    tube(&mut detail, &bone(t), &[0.006, 0.0045, 0.0012], 1.0);
                }
                let arm = [
                    v3(0.0, 0.0, -0.003),
                    v3(0.05, 0.09, -0.005),
                    v3(0.14, 0.13, -0.004),
                ]
                .map(|p| root.transform_point(p));
                tube(&mut detail, &arm, &[0.010, 0.009, 0.006], 1.0);
                base = [0.10, 0.03, 0.12];
                spot = [0.04, 0.012, 0.05];
            }
        }
        for (mesh, tint, color) in [
            (main, dye(Field::WingColor, 100), base),
            (detail, dye(Field::WingColor, 42), spot),
        ] {
            if mesh.vertex_count() == 0 {
                continue;
            }
            let l = look(Bone::Chest, f, tint, color);
            out.push((l, rigid(mesh.clone(), Extra::WingL.joint())));
            out.push((l, rigid(mirrored(&mesh), Extra::WingR.joint())));
        }
    }
}

fn tails(m: &Marks, out: &mut Groups) {
    let root = m.tail;
    let hips = Bone::Hips.index() as u8;
    for (n, (_, name, _)) in Avatar::DEFAULT
        .choices(Field::Tail)
        .iter()
        .enumerate()
        .skip(1)
    {
        let f = Feature::Pick(Field::Tail, n as u8);
        let (mut main, mut detail) = (MeshData::default(), MeshData::default());
        let go = |list: &[(f32, f32, f32)]| -> Vec<Vec3> {
            list.iter().map(|(x, y, z)| root + v3(*x, *y, *z)).collect()
        };
        let mut base = [0.05, 0.04, 0.042];
        let mut spot = [0.47, 0.45, 0.42];
        match *name {
            "cat" => {
                let path = go(&[
                    (0.0, 0.0, 0.03),
                    (0.01, -0.09, -0.12),
                    (0.05, -0.12, -0.24),
                    (0.10, -0.02, -0.30),
                    (0.11, 0.10, -0.28),
                    (0.07, 0.19, -0.26),
                ]);
                tube(
                    &mut main,
                    &path,
                    &[0.016, 0.016, 0.016, 0.016, 0.016, 0.008],
                    1.0,
                );
            }
            "fox" => {
                let path = go(&[
                    (0.0, 0.0, 0.03),
                    (0.0, -0.08, -0.12),
                    (0.03, -0.07, -0.24),
                    (0.07, 0.03, -0.32),
                    (0.09, 0.15, -0.33),
                    (0.07, 0.26, -0.29),
                ]);
                let fat = [0.016, 0.034, 0.062, 0.072, 0.05, 0.002];
                tube(&mut main, &path, &fat, 0.9);
                // 끝은 흰 털
                let p = main.positions().to_vec();
                let line = root.y + 0.135;
                detail =
                    main.filter(|t| t.iter().all(|i| p[*i].y > line && p[*i].z < root.z - 0.2));
                detail = reshaped(&detail, |p, n| p + n * 0.0025);
                base = [0.44, 0.17, 0.04];
            }
            "bunny" => {
                let mut puff = MeshData::sphere(24, 16);
                puff.map_positions(|p| {
                    let d = p.normalize();
                    let k =
                        1.0 + 0.06 * ((d.x * 9.0).sin() * (d.y * 9.0).sin() + (d.z * 11.0).sin());
                    p * k
                });
                main.append(
                    &puff,
                    at(root + v3(0.0, -0.05, -0.045)) * size(0.115, 0.115, 0.105),
                );
                base = [0.48, 0.47, 0.46];
            }
            _ => {
                let path = go(&[
                    (0.0, 0.0, 0.03),
                    (0.0, -0.14, -0.12),
                    (-0.02, -0.26, -0.24),
                    (-0.08, -0.28, -0.37),
                    (-0.15, -0.20, -0.45),
                ]);
                tube(&mut main, &path, &[0.044, 0.04, 0.03, 0.019, 0.003], 1.0);
                for i in 0..8 {
                    let t = 0.5 + i as f32 * 0.42;
                    let p = super::tailor::along(&path, t);
                    let k = 1.0 - i as f32 * 0.085;
                    let mut spike = MeshData::cone(10);
                    spike.map_positions(|p| v3(p.x * 0.45, p.y, p.z));
                    let high = 0.038 * (1.0 - t / 5.2);
                    detail.append(
                        &spike,
                        at(p + v3(0.0, high, -high * 0.5))
                            * Mat4::from_rotation_x(-0.7)
                            * size(0.03 * k, 0.036 * k, 0.03 * k),
                    );
                }
                base = [0.05, 0.20, 0.16];
                spot = [0.44, 0.32, 0.12];
            }
        }
        // 뿌리는 엉덩이, 가운데와 끝은 흔들리는 뼈
        let weigh = |p: Vec3| {
            let back = root.z - p.z;
            let a = smooth(-0.01, 0.08, back);
            let b = smooth(0.12, 0.32, back + (p.y - root.y).max(0.0) * 0.8);
            SkinWeights::from_pairs(&[
                (hips, 1.0 - a),
                (Extra::Tail.joint(), a * (1.0 - b)),
                (Extra::TailTip.joint(), a * b),
            ])
        };
        let l = look(Bone::Hips, f, dye(Field::TailColor, 100), base);
        out.push((l, skinned(main, weigh)));
        if detail.vertex_count() > 0 {
            let l = look(Bone::Hips, f, None, spot);
            out.push((l, skinned(detail, weigh)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_add_on_has_hair() {
        for (_, name, _) in Avatar::DEFAULT.choices(Field::HairAdd).iter().skip(1) {
            let (hair, _) = lock(name, 1.48, 1.2);
            assert!(hair.vertex_count() > 100, "{name}");
        }
    }
}
