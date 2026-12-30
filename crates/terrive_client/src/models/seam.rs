//! 어깨 이음매: 따로 만든 몸통과 소매를 한 벌처럼 잇는다.
//!
//! 1. 어깨와 위팔로 나뉜 소매를 한 덩어리로 모으고 잘게 나눠 둥글게 한다.
//! 2. 옷을 짓듯이 몸통에서 진동 둘레를 찾아, 거기서 팔까지 매끈하게 도는 소매 산을 새로 만든다.
//! 3. 어깨 둘레의 뼈 무게를 자리만 보고 정한다: 셔츠와 겉옷이 같은 자리에서는 똑같이 움직여서
//!    팔을 들거나 몸이 굵어져도 겨드랑이가 벌어지지 않는다.

use std::collections::HashMap;

use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, SkinWeights};

use super::tailor::Groups;
use super::{Feature, Look, Tint};
use crate::face::smooth;
use crate::skeleton::Bone;

/// 한 덩어리로 모으는 뼈 (아래팔은 반소매에서 감추므로 따로 둔다)
const SLEEVE: [[Bone; 2]; 2] = [[Bone::ArmL, Bone::ShoulderL], [Bone::ArmR, Bone::ShoulderR]];

fn is_skin(l: &Look) -> bool {
    l.feature == Feature::None && l.tint == Some(Tint::Skin)
}

/// 윗옷이나 겉옷
fn is_top(f: &Feature) -> bool {
    use terrive_shared::avatar::Field;
    matches!(f, Feature::Outfit(_) | Feature::Pick(Field::Outer, _))
}

/// `k`: 여자 모델에 견준 몸 크기
pub(super) fn sew(groups: &mut Groups, k: f32) {
    for (l, m) in groups.iter_mut() {
        if is_top(&l.feature) {
            if l.bone == Some(Bone::Chest) {
                *m = without_caps(m, k);
            }
            // 망토는 성긴 천이라 덜 내려야 셔츠가 비치지 않는다
            let ease = if l.feature == cape() { 0.4 } else { 1.0 };
            m.map_positions(|p| fitted(p * (1.0 / k), ease) * k);
        } else if matches!(l.bone, Some(Bone::Skirt | Bone::Hips)) {
            // 윗옷 속에 든 허리춤은 안으로 모아 모서리가 삐져나오지 않게 한다
            m.map_positions(|p| {
                let on = 1.0 - 0.10 * smooth(0.848, 0.880, p.y / k);
                Vec3::new(p.x * on, p.y, p.z * on)
            });
        } else if is_skin(l) && l.bone == Some(Bone::Chest) {
            m.map_positions(|p| into_jaw(p * (1.0 / k)) * k);
            nodding(m, k);
        }
    }
    for (l, m) in groups.iter_mut() {
        if matches!(l.bone, Some(Bone::ArmL | Bone::ArmR)) {
            m.map_positions(|p| elbowed(p * (1.0 / k)) * k);
        }
    }
    lay_necklaces(groups, k);
    gather(groups);
    bare_arms(groups, k);
    for (l, m) in groups.iter_mut() {
        if l.bone == Some(Bone::Chest) {
            if is_skin(l) {
                // 어깨 살은 어느 옷에서나 속에 묻힌다. 얇은 어깨 위로 비치지 않게 목 언저리만 남긴다
                let p = m.positions();
                *m = m.filter(|t| t.iter().any(|&i| p[i].x.abs() < 0.066 * k));
            }
            if l.feature == Feature::Outfit(0) {
                *m = plain_flanks(m, k);
            }
            trimmed(m, k);
            reweigh(m, k, false);
        }
    }
    let mut more: Groups = Vec::new();
    for i in 0..groups.len() {
        let side = match groups[i].0.bone {
            Some(Bone::ArmL) => 1.0,
            Some(Bone::ArmR) => -1.0,
            _ => continue,
        };
        if groups[i].0.tint == Some(Tint::Skin) {
            continue;
        }
        let feature = groups[i].0.feature;
        let torso = groups
            .iter()
            .filter(|(l, _)| l.bone == Some(Bone::Chest) && l.feature == feature)
            .max_by_key(|(_, m)| m.vertex_count());
        let whole = divided(&groups[i].1);
        let top = torso.and_then(|(_, t)| crown(&whole, &Wall::of(t, side, k), side, k));
        let mut m = match &top {
            Some(_) => below(&whole, (JOIN - 0.004) * k),
            None => whole,
        };
        if let Feature::Outfit(n) = feature {
            let look = Look {
                feature: Feature::ShortSleeve(n),
                ..groups[i].0
            };
            // 소매 산만 남긴다: 위팔 가운데에서 끝나고, 끝단은 팔에서 조금 뜬다
            let mut short = top.clone().unwrap_or_else(|| m.clone());
            let p = short.positions();
            short = short.filter(|t| t.iter().all(|&i| p[i].y > (JOIN - 0.003) * k));
            short.map_positions(|p| {
                let q = p * (1.0 / k);
                let x = q.x.signum() * arm_x(q.y);
                let out = 1.0 + 0.10 * smooth(1.050, JOIN, q.y);
                Vec3::new(x + (q.x - x) * out, q.y, q.z * out) * k
            });
            more.push((look, short));
        }
        reweigh(&mut m, k, true);
        // 소매 산은 몸통에서 받은 무게를 이미 지녔다
        if let Some(top) = top {
            m.append(&top, Mat4::IDENTITY);
        }
        groups[i].1 = m;
    }
    groups.append(&mut more);
    collars(groups, k);
    ties(groups, k);
    untuck(groups, k);
    details(groups, k);
    for (l, m) in groups.iter_mut() {
        // 망토는 어깨에서부터 늘어지므로 허리를 따라 휘지 않는다
        let spine = l.feature != cape()
            && matches!(
                l.feature,
                Feature::None
                    | Feature::Outfit(_)
                    | Feature::TuckedOutfit(_)
                    | Feature::TuckedOuter(_)
                    | Feature::Trim(_)
                    | Feature::Bottom(_)
                    | Feature::Bare
                    | Feature::Under
                    | Feature::Pick(terrive_shared::avatar::Field::Outer, _)
            );
        crate::bend::joints(m, k, spine);
    }
}

/// 팔꿈치가 위팔보다 굵어 불거져 보이지 않게, 팔꿈치는 조금 가늘게 하고 위팔 가운데는 옆으로 채운다
fn elbowed(p: Vec3) -> Vec3 {
    const THIN: f32 = 0.05;
    const FULL: f32 = 0.10;
    let at = crate::figure::standing(0);
    let (a, b, c) = (
        at[Bone::ArmL.index()],
        at[Bone::ForearmL.index()],
        at[Bone::HandL.index()],
    );
    let hill = |at: f32, wide: f32| (-((p.y - b.y - at) / wide).powi(2)).exp();
    let thin = -THIN * hill(0.0, 0.030);
    // 팔의 한가운데 (어깨 → 팔꿈치 → 손목)
    let (from, to) = if p.y > b.y { (a, b) } else { (b, c) };
    let x = from.x + (to.x - from.x) * (from.y - p.y) / (from.y - to.y);
    let off = p.x - p.x.signum() * x;
    Vec3::new(
        p.x + off * (thin + FULL * hill(0.050, 0.024)),
        p.y,
        p.z * (1.0 + thin),
    )
}

/// 맨팔의 굴곡 (높이, 옆 지름, 앞뒤 지름). 위팔은 조금 도톰하고, 팔꿈치 아래에서 한 번 부풀었다가
/// 손목으로 갈수록 가늘어진다
const BARE_ARM: [(f32, f32, f32); 9] = [
    (1.050, 0.0320, 0.0320),
    (1.022, 0.0385, 0.0395),
    (0.998, 0.0385, 0.0398),
    (0.975, 0.0358, 0.0362),
    (0.945, 0.0382, 0.0388),
    (0.915, 0.0375, 0.0385),
    (0.880, 0.0334, 0.0355),
    (0.850, 0.0292, 0.0322),
    (0.834, 0.0262, 0.0290),
];
/// 긴소매 속의 맨팔은 이 높이부터 (소매 속에 묻힌다)
const UNDER_SLEEVE: f32 = 0.905;

/// 그 높이의 굵기 (이웃한 넷을 지나는 매끈한 곡선)
fn arm_size(y: f32) -> (f32, f32) {
    let r = &BARE_ARM;
    let last = r.len() - 1;
    let i = r.iter().rposition(|a| a.0 >= y).unwrap_or(0).min(last - 1);
    let t = ((r[i].0 - y) / (r[i].0 - r[i + 1].0)).clamp(0.0, 1.0);
    let at = |f: fn(&(f32, f32, f32)) -> f32| {
        let [a, b, c, d] = [i.saturating_sub(1), i, i + 1, (i + 2).min(last)].map(|n| f(&r[n]));
        let (m0, m1) = ((c - a) * 0.5, (d - b) * 0.5);
        let (t2, t3) = (t * t, t * t * t);
        b * (2.0 * t3 - 3.0 * t2 + 1.0)
            + m0 * (t3 - 2.0 * t2 + t)
            + c * (3.0 * t2 - 2.0 * t3)
            + m1 * (t3 - t2)
    };
    (at(|a| a.1), at(|a| a.2))
}

/// 어깨 아래에서 손목까지 한 덩어리인 팔
fn arm_tube(top: f32, side: f32, k: f32, color: [f32; 3]) -> Option<MeshData> {
    const ROUND: usize = 28;
    const STEP: f32 = 0.005;
    let low = BARE_ARM[BARE_ARM.len() - 1].0;
    let rows = ((top - low) / STEP) as usize + 1;
    let mut p = Vec::with_capacity(rows * ROUND);
    for r in 0..rows {
        let y = top - (top - low) * r as f32 / (rows - 1) as f32;
        let (w, d) = arm_size(y);
        for i in 0..ROUND {
            let (s, c) = (i as f32 / ROUND as f32 * std::f32::consts::TAU).sin_cos();
            let x = arm_x(y) + c * w * 0.5;
            p.push(Vec3::new(x * side, y, s * d * 0.5) * k);
        }
    }
    let mut idx = Vec::new();
    for r in 0..rows - 1 {
        for i in 0..ROUND {
            let j = (i + 1) % ROUND;
            let [a, b, c, d] = [
                r * ROUND + i,
                r * ROUND + j,
                (r + 1) * ROUND + j,
                (r + 1) * ROUND + i,
            ]
            .map(|v| v as u32);
            if side > 0.0 {
                idx.extend([a, b, c, a, c, d]);
            } else {
                idx.extend([a, c, b, a, d, c]);
            }
        }
    }
    let n = super::tailor::smooth_normals(&p, &idx);
    let bone = if side > 0.0 { Bone::ArmL } else { Bone::ArmR };
    let count = p.len();
    MeshData::from_triangles(p, Some(n), idx)
        .and_then(|m| m.with_skin(vec![SkinWeights::rigid(bone.index() as u8); count]))
        .and_then(|m| m.with_colors(vec![color; count]))
        .ok()
}

/// 맨팔을 다시 빚는다: 모델의 팔은 어깨에서 손목까지 굵기가 같은 대롱 둘을 겹친 것이라 이음매가 보인다
fn bare_arms(groups: &mut Groups, k: f32) {
    for (side, arm) in [(1.0, Bone::ArmL), (-1.0, Bone::ArmR)] {
        let Some((look, old)) = groups
            .iter()
            .find(|(l, _)| is_skin(l) && l.bone == Some(arm))
        else {
            continue;
        };
        let (look, color) = (*look, old.mean_color());
        let made: Vec<_> = [
            (Feature::BareArm, BARE_ARM[0].0),
            (Feature::SleevedArm, UNDER_SLEEVE),
        ]
        .into_iter()
        .filter_map(|(feature, top)| {
            let mut m = arm_tube(top, side, k, color)?;
            reweigh(&mut m, k, true);
            Some((Look { feature, ..look }, m))
        })
        .collect();
        // 어깨 살까지 한 조각에 모여 있다: 언제나 옷 속이라 없앤다
        groups.retain(|(l, _)| !(is_skin(l) && l.bone == Some(arm)));
        groups.extend(made);
    }
    // 손은 손목에서 팔 속으로 살짝 들어가 이음매가 보이지 않는다. 모델에 든 손은 손목도 가늘게
    for (l, m) in groups.iter_mut() {
        let Feature::Hand(shape) = l.feature else {
            continue;
        };
        let sculpted = super::HandShape::SCULPTED.contains(&shape);
        m.map_positions(|p| {
            let q = p * (1.0 / k);
            let thin = smooth(0.806, 0.842, q.y);
            let (wide, deep) = if sculpted {
                (1.0, 1.0 - 0.05 * thin)
            } else {
                (1.0 - 0.20 * thin, 1.0 - 0.11 * thin)
            };
            let hide = 1.0 - 0.35 * smooth(0.846, 0.862, q.y);
            let x = p.x.signum() * arm_x(q.y);
            Vec3::new(x + (q.x - x) * wide * hide, q.y, q.z * deep * hide) * k
        });
    }
}

/// 셔츠 깃: 목 앞에서 양옆으로 접혀 내려온 두 쪽
fn collars(groups: &mut Groups, k: f32) {
    let shirt = super::OUTFIT_STYLES.iter().position(|s| *s == "shirt");
    let feature = Feature::Outfit(shirt.unwrap_or(0) as u8);
    let Some((look, torso)) = groups
        .iter()
        .filter(|(l, _)| l.bone == Some(Bone::Chest) && l.feature == feature)
        .max_by_key(|(_, m)| m.vertex_count())
    else {
        return;
    };
    let p = torso.positions();
    let front = torso.filter(|t| {
        t.iter()
            .all(|&i| p[i].y > 1.04 * k && p[i].z > 0.0 && p[i].x.abs() < 0.09 * k)
    });
    let skin = super::tailor::Skin::of(&front);
    let corners = [
        (0.007, 1.143),
        (0.026, 1.156),
        (0.044, 1.150),
        (0.056, 1.128),
        (0.047, 1.084),
        (0.023, 1.112),
    ];
    let mid = (0.034, 1.128);
    let mut both = MeshData::default();
    for s in [1.0f32, -1.0] {
        let mut edge: Vec<(f32, f32)> = Vec::new();
        for (n, a) in corners.iter().enumerate() {
            let b = corners[(n + 1) % corners.len()];
            for t in [0.0, 0.25, 0.5, 0.75] {
                let at = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                edge.push(((at.0 - mid.0) * s * k, (at.1 - mid.1) * k));
            }
        }
        if s > 0.0 {
            edge.reverse();
        }
        // 깃 아래에 조금 큰 그늘을 깔아 같은 색 셔츠 위에서도 윤곽이 보인다
        let wide: Vec<_> = edge.iter().map(|(x, y)| (x * 1.13, y * 1.10)).collect();
        for (shape, lift, light) in [(&wide, 0.0035, 0.30), (&edge, 0.0065, 1.0)] {
            let one = skin.patch((mid.0 * s * k, mid.1 * k), shape, lift * k);
            let n = one.vertex_count();
            let color = torso.mean_color().map(|c| c * light);
            both.append(
                &one.with_colors(vec![color; n]).expect("정점 수"),
                Mat4::IDENTITY,
            );
        }
    }
    if both.vertex_count() == 0 {
        return;
    }
    let n = both.vertex_count();
    let both = both
        .with_skin(vec![SkinWeights::rigid(Bone::Chest.index() as u8); n])
        .expect("정점 수");
    let look = Look {
        feature: Feature::Collar,
        ..*look
    };
    groups.push((look, both));
}

/// 넥타이·스카프·리본을 옷 겉면에 맞춰 다시 만든다: 매듭이 있고, 끝으로 갈수록 넓어졌다 뾰족해진다
fn ties(groups: &mut Groups, k: f32) {
    use super::tailor::{smooth_normals, sweep};
    let made: Vec<(usize, MeshData)> = groups
        .iter()
        .enumerate()
        .filter_map(|(at, (l, old))| {
            let Feature::Trim(i) = l.feature else {
                return None;
            };
            let torso = groups
                .iter()
                .filter(|(l, _)| {
                    l.bone == Some(Bone::Chest)
                        && l.feature == Feature::Outfit(i)
                        && l.tint == Some(super::Tint::Outfit)
                })
                .max_by_key(|(_, m)| m.vertex_count())?;
            let p = torso.1.positions();
            let front = torso
                .1
                .filter(|t| t.iter().all(|&i| p[i].z > 0.0 && p[i].x.abs() < 0.10 * k));
            let cloth = super::tailor::Skin::of(&front);
            // (옆, 높이)를 지나 옷 위에 뜬 길
            let laid = |way: &[(f32, f32)], lift: f32| -> Option<Vec<Vec3>> {
                way.iter()
                    .map(|&(x, y)| cloth.at(x * k, y * k).map(|(p, n)| p + n * (lift * k)))
                    .collect()
            };
            let mut out = MeshData::default();
            // 길을 따라 너비가 `wide`로 바뀌는 납작한 띠
            let mut band = |way: &[(f32, f32)], lift: f32, thick: f32, wide: &[f32]| {
                let path = laid(way, lift)?;
                let last = (wide.len() - 1) as f32;
                let width = |t: f32| {
                    let at = t * last;
                    let i = (at as usize).min(wide.len() - 2);
                    wide[i] + (wide[i + 1] - wide[i]) * (at - i as f32)
                };
                sweep(&mut out, &path, 36, |t, _| {
                    (width(t) * k, thick * k * (width(t) / 0.008).min(1.0))
                });
                Some(())
            };
            match super::OUTFIT_STYLES[i as usize] {
                "shirt" => {
                    let blade: Vec<_> = (0..9).map(|i| (0.0, 1.112 - i as f32 * 0.0235)).collect();
                    let wide = [
                        0.0075, 0.009, 0.0105, 0.012, 0.0135, 0.015, 0.0165, 0.018, 0.0185, 0.0008,
                    ];
                    band(&blade, 0.003, 0.0035, &wide)?;
                    band(
                        &[(0.0, 1.134), (0.0, 1.119), (0.0, 1.104)],
                        0.004,
                        0.0075,
                        &[0.0125, 0.0150, 0.0135, 0.0095],
                    )?;
                }
                "sailor" => {
                    for s in [1.0f32, -1.0] {
                        let way = [
                            (0.004 * s, 1.022),
                            (0.017 * s, 0.990),
                            (0.027 * s, 0.950),
                            (0.032 * s, 0.905),
                        ];
                        let wide = [0.006, 0.0105, 0.0145, 0.0175, 0.0195, 0.0205, 0.001];
                        band(&way, 0.003, 0.0035, &wide)?;
                    }
                    band(
                        &[(0.0, 1.042), (0.0, 1.026), (0.0, 1.008)],
                        0.005,
                        0.008,
                        &[0.0090, 0.0125, 0.0125, 0.0085],
                    )?;
                }
                "sweater" => {
                    let (p, n) = cloth.at(0.0, 1.108 * k)?;
                    let tilt = Mat4::from_rotation_x(-n.y.asin());
                    let size = Mat4::from_scale(Vec3::new(0.031, 0.034, 0.030) * k);
                    let mut one = super::bow();
                    one.map_positions(|q| {
                        (Mat4::from_translation(p + n * (0.004 * k)) * tilt * size)
                            .transform_point(q)
                    });
                    let normals = smooth_normals(one.positions(), one.index_list());
                    let idx = one.index_list().to_vec();
                    out = MeshData::from_triangles(one.positions().to_vec(), Some(normals), idx)
                        .ok()?;
                }
                _ => return None,
            }
            let n = out.vertex_count();
            let out = out
                .with_colors(vec![old.mean_color(); n])
                .and_then(|m| m.with_skin(vec![SkinWeights::rigid(Bone::Chest.index() as u8); n]))
                .ok()?;
            Some((at, out))
        })
        .collect();
    for (at, m) in made {
        groups[at].1 = m;
    }
}

/// 셔츠의 여밈단과 단추, 니트와 티셔츠의 목단을 몸판에 더한다
fn details(groups: &mut Groups, k: f32) {
    use super::tailor::sweep;
    for (l, m) in groups.iter_mut() {
        let (style, hem) = match l.feature {
            Feature::Outfit(i) => (i, 0.779),
            Feature::TuckedOutfit(i) => (i, 0.870),
            _ => continue,
        };
        if l.bone != Some(Bone::Chest) || l.tint != Some(super::Tint::Outfit) {
            continue;
        }
        let tone = m.mean_color();
        let mut add = MeshData::default();
        let mut paint = |mesh: MeshData, light: f32| {
            let n = mesh.vertex_count();
            let mesh = mesh.with_colors(vec![tone.map(|c| c * light); n]);
            add.append(&mesh.expect("정점 수"), Mat4::IDENTITY);
        };
        match super::OUTFIT_STYLES[style as usize] {
            "shirt" => {
                let p = m.positions();
                let front =
                    m.filter(|t| t.iter().all(|&i| p[i].z > 0.0 && p[i].x.abs() < 0.05 * k));
                let cloth = super::tailor::Skin::of(&front);
                let at = |x: f32, y: f32| cloth.at(x * k, y * k);
                let line: Vec<Vec3> = (0..=16)
                    .filter_map(|i| at(0.0125, hem + (1.108 - hem) * i as f32 / 16.0))
                    .map(|(p, _)| p)
                    .collect();
                if line.len() > 3 {
                    let mut seam = MeshData::default();
                    sweep(&mut seam, &line, 48, |_, _| (0.0011 * k, 0.0013 * k));
                    paint(seam, 0.42);
                }
                let mut y = 1.088;
                while y > hem + 0.012 {
                    if let Some((p, n)) = at(0.0, y) {
                        for (r, thick, light) in [(0.0056, 0.0016, 0.40), (0.0044, 0.0030, 0.95)] {
                            let mut one = MeshData::default();
                            super::boutique::ball(
                                &mut one,
                                p + n * (0.0004 * k),
                                Vec3::new(r, r, thick) * k,
                            );
                            paint(one, light);
                        }
                    }
                    y -= 0.043;
                }
            }
            "sweater" => {
                // 목을 두르는 골지 단: 앞이 조금 낮다
                let ring: Vec<Vec3> = (0..=40)
                    .map(|i| {
                        // 이은 자리가 뒤로 가게
                        let a = (i as f32 / 40.0 + 0.5) * std::f32::consts::TAU;
                        let low = 0.5 + 0.5 * a.cos();
                        Vec3::new(
                            a.sin() * 0.0515,
                            1.162 - 0.013 * low,
                            NECK_Z + 0.002 + a.cos() * (0.045 + 0.007 * low),
                        ) * k
                    })
                    .collect();
                let mut band = MeshData::default();
                super::tailor::sweep_on(
                    &mut band,
                    &ring,
                    (80, 12),
                    Some(Vec3::new(0.0, 1.158, NECK_Z) * k),
                    |t, _| {
                        let rib = 1.0 + 0.10 * (t * std::f32::consts::TAU * 40.0).sin();
                        (0.0085 * k, 0.0042 * rib * k)
                    },
                );
                paint(band, 0.80);
            }
            _ => continue,
        }
        if add.vertex_count() == 0 || !m.has_skin() {
            continue;
        }
        // 가까운 몸판 정점의 뼈를 따른다
        let near: Vec<usize> = (0..m.vertex_count())
            .filter(|&i| {
                let p = m.positions()[i] * (1.0 / k);
                (p.z > 0.0 && p.x.abs() < 0.03) || p.y > 1.12
            })
            .collect();
        let skin = add
            .positions()
            .iter()
            .map(|q| {
                near.iter()
                    .min_by(|&&a, &&b| {
                        let d = |i: usize| (m.positions()[i] - *q).length();
                        d(a).total_cmp(&d(b))
                    })
                    .map_or(SkinWeights::rigid(Bone::Chest.index() as u8), |&i| {
                        m.skin_of(i)
                    })
            })
            .collect();
        let add = add.with_skin(skin).expect("정점 수");
        m.append(&add, Mat4::IDENTITY);
    }
}

/// 윗옷마다 치마 속에 넣은 것과 바지 위로 내려온 것을 하나씩 둔다
fn untuck(groups: &mut Groups, k: f32) {
    use terrive_shared::avatar::{Avatar, Field};
    let outers = Avatar::DEFAULT.choices(Field::Outer);
    let mut tucked = Groups::new();
    for (l, m) in groups.iter_mut() {
        if l.bone != Some(Bone::Chest) {
            continue;
        }
        let feature = match l.feature {
            Feature::Outfit(i) => Feature::TuckedOutfit(i),
            Feature::Pick(Field::Outer, n)
                if super::LONG_OUTERS.contains(&outers[n as usize].1) =>
            {
                Feature::TuckedOuter(n)
            }
            _ => continue,
        };
        tucked.push((Look { feature, ..*l }, m.clone()));
        lengthen(m, k);
    }
    groups.extend(tucked);
}

/// 목에서 가슴으로 늘어진 목걸이를 천 위에 얹는다. 몸마다 옷마다 두께가 달라서, 가장 도톰한 옷의
/// 앞면을 재어 그보다 앞으로 민다 (끝이 천 속에 잠기지 않게)
fn lay_necklaces(groups: &mut Groups, k: f32) {
    use terrive_shared::avatar::Field;
    /// 재는 칸의 크기 (m)와 수
    const CELL: f32 = 0.006;
    const WIDE: i32 = 18;
    const TALL: i32 = 34;
    /// 재기 시작하는 높이 (여자 모델 기준)
    const LOW: f32 = 1.00;
    let mut front = vec![f32::MIN; ((2 * WIDE + 1) * TALL) as usize];
    let at = |c: i32, r: i32| ((c + WIDE) + r * (2 * WIDE + 1)) as usize;
    for (l, m) in groups.iter() {
        if !matches!(l.feature, Feature::Outfit(_)) || l.bone != Some(Bone::Chest) {
            continue;
        }
        let p = m.positions();
        for t in m.index_list().chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| p[t[i] as usize] * (1.0 / k));
            // 삼각형을 고르게 찍어 칸마다 가장 앞을 적는다
            for i in 0..=6 {
                for j in 0..=6 - i {
                    let (u, v) = (i as f32 / 6.0, j as f32 / 6.0);
                    let q = a * (1.0 - u - v) + b * u + c * v;
                    let cell = (q.x / CELL).round() as i32;
                    let row = ((q.y - LOW) / CELL).round() as i32;
                    if q.z > 0.0 && cell.abs() <= WIDE && (0..TALL).contains(&row) {
                        let z = &mut front[at(cell, row)];
                        *z = z.max(q.z);
                    }
                }
            }
        }
    }
    let ahead = |x: f32, y: f32| {
        let (c, r) = ((x / CELL).round() as i32, ((y - LOW) / CELL).round() as i32);
        let mut z = f32::MIN;
        for i in -1..=1 {
            for j in -1..=1 {
                if (c + i).abs() <= WIDE && (0..TALL).contains(&(r + j)) {
                    z = z.max(front[at(c + i, r + j)]);
                }
            }
        }
        z
    };
    for (l, m) in groups.iter_mut() {
        if !matches!(l.feature, Feature::Pick(Field::Necklace, _)) {
            continue;
        }
        m.map_positions(|p| {
            let q = p * (1.0 / k);
            // 목둘레는 그대로 두고 가슴 쪽만
            let on = smooth(1.158, 1.140, q.y) * smooth(0.0, 0.03, q.z);
            let push = (ahead(q.x, q.y) - q.z + 0.006).clamp(0.0, 0.05) * on;
            Vec3::new(p.x, p.y, p.z + push * k)
        });
    }
}

/// 망토
fn cape() -> Feature {
    use terrive_shared::avatar::{Avatar, Field};
    let at = Avatar::DEFAULT
        .choices(Field::Outer)
        .iter()
        .position(|(_, name, _)| *name == "cape");
    Feature::Pick(Field::Outer, at.unwrap_or(usize::MAX) as u8)
}

/// 목둘레와 어깨 윗면을 몸에 맞게 앉힌다. 본디 옷은 목에서 1~2cm 뜨고 어깨 위가 살보다 3cm쯤
/// 높고 평평해서 갑옷 어깨판처럼 보인다: 깃은 목으로 모으고, 어깨는 목에서 팔로 비스듬히 내린다
fn fitted(p: Vec3, ease: f32) -> Vec3 {
    let high = smooth(1.10, 1.16, p.y);
    let x = p.x * (1.0 - 0.22 * high * (1.0 - smooth(0.06, 0.11, p.x.abs())));
    let near = (1.0 - smooth(0.045, 0.085, p.z.abs())) * (1.0 - smooth(0.05, 0.09, p.x.abs()));
    let z = p.z - (p.z - NECK_Z) * 0.16 * high * near;
    let drop = 0.017 * ease * smooth(0.036, 0.092, x.abs()) * smooth(1.08, 1.16, p.y);
    Vec3::new(x, p.y - drop, z)
}

/// 명치에서 끝나던 윗옷을 골반까지 내린다. 짧은 채로는 바지 허리가 갈비뼈까지 올라와 다리만 길어 보인다.
/// 내려온 만큼은 골반을 따라 움직이고, 치마를 입으면 치마 속으로 들어간다
fn lengthen(m: &mut MeshData, k: f32) {
    /// 늘이기 시작하는 높이, 본디 밑단, 새 밑단 (여자 모델 기준)
    const FROM: f32 = 0.985;
    const HEM: f32 = 0.864;
    const TO: f32 = 0.772;
    let down = |p: Vec3| {
        let q = p * (1.0 / k);
        // 밑단의 고무단은 제 너비대로 내려간다
        let t = ((FROM - q.y) / (FROM - HEM - 0.036)).clamp(0.0, 1.0);
        let y = q.y - (HEM - TO) * t * (0.45 + 0.55 * t);
        // 등과 엉덩이를 덮도록 뒤로 조금 나온다
        let low = smooth(0.90, 0.80, y);
        let z = if q.z < 0.0 {
            q.z * (1.0 + 0.22 * low)
        } else {
            q.z * (1.0 - 0.06 * low)
        };
        // 밑단은 골반으로 모은다 (상자처럼 벌어지지 않게)
        let x = q.x * (1.0 - 0.075 * smooth(0.90, 0.785, y));
        Vec3::new(x, y, z) * k
    };
    m.map_positions(down);
    let (hips, chest) = (Bone::Hips.index() as u8, Bone::Chest.index() as u8);
    let skin = (0..m.vertex_count())
        .map(|i| {
            let y = m.positions()[i].y / k;
            let low = smooth(0.92, 0.82, y);
            if low <= 0.0 {
                m.skin_of(i)
            } else {
                SkinWeights::from_pairs(&[(chest, 1.0 - low), (hips, low)])
            }
        })
        .collect();
    let whole = std::mem::take(m);
    *m = whole.with_skin(skin).expect("정점 수");
}

/// 목기둥의 앞뒤 가운데
const NECK_Z: f32 = -0.008;

/// 턱 아래에서 둥근 뚜껑으로 끝나던 목을 머리 속까지 곧게 잇는다
fn into_jaw(p: Vec3) -> Vec3 {
    const FROM: f32 = 1.165;
    if p.y <= FROM {
        return p;
    }
    // 뚜껑이 오므라든 만큼 되펴서 굵기를 지킨다
    let t = ((p.y - 1.184) / 0.0225).max(0.0);
    let wide = 1.0 / (1.0 - t * t).max(0.12).sqrt();
    Vec3::new(
        p.x * wide,
        FROM + (p.y - FROM) * 2.3,
        NECK_Z + (p.z - NECK_Z) * wide,
    )
}

/// 목 위쪽은 머리를 따라 움직인다 (고개를 돌리거나 목이 길어져도 이어진다)
fn nodding(m: &mut MeshData, k: f32) {
    if !m.has_skin() {
        return;
    }
    let skin = (0..m.vertex_count())
        .map(|i| {
            let on = smooth(1.17, 1.25, m.positions()[i].y / k);
            let own = m.skin_of(i);
            let own: Pairs = own.joints.into_iter().zip(own.weights).collect();
            let head = vec![(Bone::Head.index() as u8, 1.0)];
            let mix = blend([(own, 1.0 - on), (head, on)].into_iter());
            SkinWeights::from_pairs(&mix)
        })
        .collect();
    let whole = std::mem::take(m);
    *m = whole.with_skin(skin).expect("정점 수");
}

/// 옛 소매의 자투리를 떼어 낸다. 몸통과 이어지지 않은 채 어깨 끝에 1cm쯤 떠 있어서,
/// 그대로 두면 어깨선이 한 번 꺼졌다가 솟아 보인다
fn without_caps(m: &MeshData, k: f32) -> MeshData {
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    // 같은 자리의 점은 하나로 보고 이어진 조각을 찾는다
    let p = m.positions();
    let mut spot: HashMap<[i32; 3], usize> = HashMap::new();
    let at: Vec<usize> = p
        .iter()
        .map(|v| {
            let next = spot.len();
            let cell = [v.x, v.y, v.z].map(|c| (c * 2e4).round() as i32);
            *spot.entry(cell).or_insert(next)
        })
        .collect();
    let mut up: Vec<usize> = (0..spot.len()).collect();
    for t in m.index_list().chunks(3) {
        let a = root(&mut up, at[t[0] as usize]);
        for i in &t[1..] {
            let b = root(&mut up, at[*i as usize]);
            up[b] = a;
        }
    }
    let part: Vec<usize> = at.iter().map(|i| root(&mut up, *i)).collect();
    // 조각마다 모든 점이 어깨 끝 언저리에 있고 어깨 위까지 닿는지
    let mut cap: HashMap<usize, (bool, bool)> = HashMap::new();
    for (v, part) in p.iter().zip(&part) {
        let (x, y, z) = (v.x.abs() / k, v.y / k, v.z.abs() / k);
        let e = cap.entry(*part).or_insert((true, false));
        e.0 &= x > 0.055 && x < 0.13 && y > 1.03 && z < 0.06;
        e.1 |= y > 1.15;
    }
    m.filter(|t| cap[&part[t[0]]] != (true, true))
}

/// 소매 조각들을 위팔에 모은다
fn gather(groups: &mut Groups) {
    let mut out: Groups = Vec::with_capacity(groups.len());
    for (mut l, m) in std::mem::take(groups) {
        let side = SLEEVE
            .iter()
            .find(|s| l.bone.is_some_and(|b| s.contains(&b)));
        let cloth = is_top(&l.feature);
        let Some(side) = side.filter(|_| cloth || is_skin(&l)) else {
            out.push((l, m));
            continue;
        };
        l.bone = Some(side[0]);
        match out.iter_mut().find(|(o, _)| *o == l) {
            Some((_, whole)) => whole.append(&m, Mat4::IDENTITY),
            None => out.push((l, m)),
        }
    }
    *groups = out;
}

/// 삼각형마다 넷으로 나누고, 새 점은 이웃 법선이 말하는 둥근 면 위에 놓는다
fn divided(m: &MeshData) -> MeshData {
    let (mut p, mut n): (Vec<Vec3>, Vec<Vec3>) = m.positions_and_normals().unzip();
    let mut skin: Vec<SkinWeights> = (0..p.len()).map(|i| m.skin_of(i)).collect();
    let mut color: Vec<[f32; 3]> = (0..p.len()).map(|i| m.color(i)).collect();
    let mut made: HashMap<(u32, u32), u32> = HashMap::new();
    let mut idx = Vec::with_capacity(m.index_list().len() * 4);
    let mut half = |a: u32, b: u32| {
        *made.entry((a.min(b), a.max(b))).or_insert_with(|| {
            let (i, j) = (a as usize, b as usize);
            let mid = (p[i] + p[j]) * 0.5;
            // 두 끝의 접평면에 내린 점의 가운데 쪽으로 (퐁 테셀레이션)
            let on = |i: usize| mid - n[i] * (mid - p[i]).dot(n[i]);
            let at = mid + ((on(i) + on(j)) * 0.5 - mid) * 0.7;
            let normal = n[i] + n[j];
            let pairs: Vec<(u8, f32)> = [skin[i], skin[j]]
                .iter()
                .flat_map(|s| s.joints.into_iter().zip(s.weights))
                .fold(Vec::new(), |mut all: Vec<(u8, f32)>, (j, w)| {
                    match all.iter_mut().find(|(o, _)| *o == j) {
                        Some((_, sum)) => *sum += w,
                        None => all.push((j, w)),
                    }
                    all
                });
            p.push(at);
            n.push(if normal.length() > 1e-6 {
                normal.normalize()
            } else {
                n[i]
            });
            skin.push(SkinWeights::from_pairs(&pairs));
            color.push(std::array::from_fn(|c| (color[i][c] + color[j][c]) * 0.5));
            p.len() as u32 - 1
        })
    };
    for t in m.index_list().chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]];
        let (ab, bc, ca) = (half(a, b), half(b, c), half(c, a));
        idx.extend([a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
    }
    MeshData::from_triangles(p, Some(n), idx)
        .and_then(|m| m.with_skin(skin))
        .and_then(|m| m.with_colors(color))
        .expect("정점 수")
}

/// 팔 가운데의 옆 자리 (여자 모델 좌표)
fn arm_x(y: f32) -> f32 {
    0.131 + (1.035 - y) * 0.17
}

/// 몸통을 겨드랑이 아래에서 조금 좁힌다: 네모난 몸통에 팔이 파묻히지 않는다
fn trimmed(m: &mut MeshData, k: f32) {
    m.map_positions(|p| {
        let y = p.y / k;
        let near = smooth(0.03, 0.09, p.x.abs() / k);
        let slim = 0.10 * smooth(1.09, 1.045, y) * smooth(0.875, 0.96, y) * near;
        Vec3::new(p.x * (1.0 - slim), p.y, p.z)
    });
}

/// 세일러 깃의 뒷자락은 옆구리까지 감겨 있어 팔을 들면 겨드랑이에 검은 줄로 비친다: 옷 색으로 바꾼다
fn plain_flanks(m: &mut MeshData, k: f32) -> MeshData {
    let light = |c: [f32; 3]| c[0] + c[1] + c[2];
    let mut colors: Vec<[f32; 3]> = (0..m.vertex_count()).map(|i| m.color(i)).collect();
    let cloth = colors
        .iter()
        .copied()
        .max_by(|a, b| light(*a).total_cmp(&light(*b)))
        .unwrap_or([1.0; 3]);
    for (c, p) in colors.iter_mut().zip(m.positions()) {
        if p.x.abs() > 0.093 * k && p.y < 1.075 * k && light(*c) < light(cloth) * 0.7 {
            *c = cloth;
        }
    }
    std::mem::take(m).with_colors(colors).expect("정점 수")
}

/// (뼈, 무게)
type Pairs = Vec<(u8, f32)>;

fn pairs_of(s: &SkinWeights) -> Pairs {
    s.joints.into_iter().zip(s.weights).collect()
}

/// 무게들을 정한 몫으로 섞는다
fn blend(parts: impl Iterator<Item = (Pairs, f32)>) -> Pairs {
    let mut out = Pairs::new();
    for (pairs, share) in parts {
        for (j, w) in pairs {
            match out.iter_mut().find(|(o, _)| *o == j) {
                Some((_, sum)) => *sum += w * share,
                None => out.push((j, w * share)),
            }
        }
    }
    out.retain(|(_, w)| *w > 1e-5);
    out
}

/// 진동 둘레를 찾을 몸통 겉면
struct Wall {
    faces: Vec<[(Vec3, Vec3); 3]>,
    /// 면마다 세 꼭짓점의 뼈 무게
    skins: Vec<[SkinWeights; 3]>,
}

impl Wall {
    fn of(m: &MeshData, side: f32, k: f32) -> Self {
        let v: Vec<(Vec3, Vec3)> = m.positions_and_normals().collect();
        let near = |i: &u32| {
            let p = v[*i as usize].0;
            p.x * side > 0.05 * k && p.y > 0.96 * k
        };
        let (faces, skins) = m
            .index_list()
            .chunks(3)
            .filter(|t| t.iter().any(near))
            .map(|t| {
                let at = [0, 1, 2].map(|i| t[i] as usize);
                (at.map(|i| v[i]), at.map(|i| m.skin_of(i)))
            })
            .unzip();
        Self { faces, skins }
    }

    /// 안에서 밖으로 쏜 선이 마지막으로 지나는 자리와 그 법선, 거기의 뼈 무게.
    /// 넓은 깃이 덮은 자리에서는 깃 바로 밑의 옷감을 고른다 (소매는 깃 아래에서 시작한다)
    fn hit(&self, from: Vec3, dir: Vec3) -> Option<(Vec3, Vec3, Pairs)> {
        let mut all: Vec<(f32, Vec3, Pairs)> = Vec::new();
        for ([(a, na), (b, nb), (c, nc)], skin) in self.faces.iter().zip(&self.skins) {
            let (e1, e2) = (*b - *a, *c - *a);
            let h = dir.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-12 {
                continue;
            }
            let s = from - *a;
            let u = s.dot(h) / det;
            let q = s.cross(e1);
            let v = dir.dot(q) / det;
            let t = e2.dot(q) / det;
            if u < -1e-4 || v < -1e-4 || u + v > 1.0002 || t < 0.0 {
                continue;
            }
            let w = [1.0 - u - v, u, v];
            let pairs = blend(skin.iter().zip(w).map(|(s, w)| (pairs_of(s), w)));
            all.push((t, *na * w[0] + *nb * w[1] + *nc * w[2], pairs));
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let last = all.pop()?;
        let under = all
            .into_iter()
            .rfind(|(t, n, _)| n.dot(dir) > 0.2 && (0.003..0.016).contains(&(last.0 - t)));
        Some(under.unwrap_or(last)).map(|(t, n, w)| (from + dir * t, n.normalize(), w))
    }
}

const AROUND: usize = 36;
const ALONG: usize = 12;
/// 소매 산이 끝나고 원래 소매가 이어지는 높이
const JOIN: f32 = 1.005;
/// 소매 산에서 몸통의 무게가 다 빠지는 곳 (0 진동 둘레, 1 소매가 이어지는 곳)
const FREE: f32 = 0.75;

/// 소매 산: 몸통의 진동 둘레에서 몸통과 같은 기울기로 나와 팔로 둥글게 이어진다
fn crown(sleeve: &MeshData, wall: &Wall, side: f32, k: f32) -> Option<MeshData> {
    // 이어질 소매의 굵기 (옆, 앞뒤)와 가운데
    let band: Vec<Vec3> = sleeve
        .positions()
        .iter()
        .copied()
        .filter(|p| (p.y / k - JOIN).abs() < 0.012)
        .collect();
    if band.len() < 8 {
        return None;
    }
    let span = |f: &dyn Fn(&Vec3) -> f32| {
        let v = band.iter().map(f);
        (
            v.clone().fold(f32::MAX, f32::min),
            v.fold(f32::MIN, f32::max),
        )
    };
    // 팔이 기운 만큼은 빼고 잰다
    let (x0, x1) = span(&|p| p.x * side / k - arm_x(p.y / k));
    let (z0, z1) = span(&|p| p.z / k);
    let (mx, rx) = ((x0 + x1) * 0.5, (x1 - x0) * 0.5);
    let (mz, rz) = ((z0 + z1) * 0.5, (z1 - z0) * 0.5);
    let tube = |a: f32, y: f32, fat: f32| {
        Vec3::new(
            (arm_x(y) + mx + (rx + fat) * a.cos()) * side,
            y,
            mz + (rz + fat) * a.sin(),
        ) * k
    };
    let from = Vec3::new(0.05 * side, 1.09, 0.002) * k;
    let rows = ALONG + 3;
    let angle = |i: usize| i as f32 / AROUND as f32 * std::f32::consts::TAU;
    // 진동 둘레: 위는 어깨 끝, 아래는 겨드랑이
    let mut hole = Vec::with_capacity(AROUND);
    for i in 0..AROUND {
        let (up, out) = (angle(i).cos(), angle(i).sin());
        let rise = 0.95 + 0.6 * up.max(0.0);
        let dir = Vec3::new(side, up * rise, out * 0.95).normalize();
        hole.push(wall.hit(from, dir)?);
    }
    // 이웃과 고르게 해서 깃이나 단에 걸린 자리를 편다
    for _ in 0..3 {
        let old = hole.clone();
        for (i, h) in hole.iter_mut().enumerate() {
            let (a, b) = (&old[(i + AROUND - 1) % AROUND], &old[(i + 1) % AROUND]);
            h.0 = old[i].0 * 0.5 + (a.0 + b.0) * 0.25;
            h.1 = (old[i].1 * 0.5 + (a.1 + b.1) * 0.25).normalize();
        }
    }
    // 고르게 하면서 겉면에서 조금 뜬 자리는 다시 붙인다
    for h in hole.iter_mut() {
        if let Some(on) = wall.hit(from, (h.0 - from).normalize())
            && (on.0 - h.0).length() < 0.005 * k
        {
            h.0 = on.0;
        }
    }
    let (shoulder, arm) = if side > 0.0 {
        (Bone::ShoulderL, Bone::ArmL)
    } else {
        (Bone::ShoulderR, Bone::ArmR)
    };
    let (mut p, mut start) = (Vec::new(), Vec::new());
    let mut skin = Vec::new();
    for (i, &(at, n, ref body)) in hole.iter().enumerate() {
        let a = angle(i);
        let up = a.cos();
        // 몸통 겉면을 따라 밖으로, 그리고 진동 가운데 쪽으로 나온다
        let want = Vec3::new(side, -0.6 * up.min(0.0) - 0.3 * up.max(0.0), -0.6 * a.sin());
        let slide = (want - n * want.dot(n)).normalize();
        let end = tube(a, JOIN, 0.0004);
        let down = (tube(a, JOIN - 0.02, 0.0) - tube(a, JOIN, 0.0)).normalize();
        let far = (end - at).length();
        // 바깥(위)은 넉넉하게 돌고, 겨드랑이는 작게 접힌다
        let bow = far * (0.75 + 0.35 * up.max(0.0));
        for r in 0..ALONG {
            let t = r as f32 / (ALONG - 1) as f32;
            let (t2, t3) = (t * t, t * t * t);
            p.push(
                at * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + slide * (bow * (t3 - 2.0 * t2 + t))
                    + end * (3.0 * t2 - 2.0 * t3)
                    + down * (bow * (t3 - t2))
                    // 첫 줄이 몸통 겉면에 살짝 얹혀야 색이 다른 소매의 솔기가 매끈하다
                    + n * (0.0011 * k * (1.0 - t))
                    // 어깨 근육만큼 바깥 위로 살짝 부푼다
                    + Vec3::new(side, 0.55, 0.0)
                        * (0.0065 * k * up.max(0.0) * (std::f32::consts::PI * t).sin()),
            );
        }
        for (y, fat) in [(0.012, 0.0004), (0.024, 0.0002), (0.034, -0.0008)] {
            p.push(tube(a, JOIN - y, fat));
        }
        start.push(n);
        // 몸통에 붙은 줄은 몸통과 똑같이 움직이고, 내려갈수록 팔을 따른다
        for (r, q) in p[i * rows..].iter().enumerate() {
            let on = arm_share(q.x.abs() / k, q.y / k);
            let own = vec![(arm.index() as u8, on), (shoulder.index() as u8, 1.0 - on)];
            let t = smooth(0.0, FREE, r as f32 / (ALONG - 1) as f32);
            let mix = blend([(body.clone(), 1.0 - t), (own, t)].into_iter());
            skin.push(SkinWeights::from_pairs(&mix));
        }
    }
    let mut idx = Vec::new();
    for i in 0..AROUND {
        let j = (i + 1) % AROUND;
        for r in 0..rows - 1 {
            let [a, b, c, d] = [
                i * rows + r,
                j * rows + r,
                j * rows + r + 1,
                i * rows + r + 1,
            ]
            .map(|v| v as u32);
            if side < 0.0 {
                idx.extend([a, c, b, a, d, c]);
            } else {
                idx.extend([a, b, c, a, c, d]);
            }
        }
    }
    let mut n = super::tailor::smooth_normals(&p, &idx);
    // 첫 줄은 몸통의 법선을 그대로 써서 명암이 이어진다
    for (i, s) in start.into_iter().enumerate() {
        n[i * rows] = s;
        let next = n[i * rows + 1];
        n[i * rows + 1] = (next + s * 0.5).normalize();
        // 겨드랑이 쪽: 접혀 있던 안쪽 면이 팔을 들면 드러난다. 팔 둘레를 보게 해서 아랫면답게 그늘진다
        let (up, out) = (angle(i).cos(), angle(i).sin());
        let under = smooth(-0.2, 0.5, -up);
        for (r, n) in n[i * rows + 1..(i + 1) * rows].iter_mut().enumerate() {
            let t = smooth(0.0, 6.0, r as f32 + 1.0);
            let round = Vec3::new(up * side, 0.0, out);
            let want = (s * (1.0 - t) + round * t - Vec3::Y * (2.4 * t * (1.0 - t))).normalize();
            *n = (*n * (1.0 - under) + want * under).normalize();
        }
    }
    let count = p.len();
    let color = sleeve.mean_color();
    MeshData::from_triangles(p, Some(n), idx)
        .and_then(|m| m.with_skin(skin))
        .and_then(|m| m.with_colors(vec![color; count]))
        .ok()
}

/// 높이 `top` 아래의 삼각형만 남긴다
fn below(m: &MeshData, top: f32) -> MeshData {
    let p = m.positions();
    m.filter(|t| t.iter().any(|i| p[*i].y < top))
}

/// 어깨 둘레에서 팔을 따르는 정도 (자리만 보고 정한다)
fn arm_share(x: f32, y: f32) -> f32 {
    // 어깨 관절 바로 아래에서 다 넘겨준다: 위팔 가운데까지 몸통에 걸치면 든 팔이 처지고 활처럼 휜다
    smooth(0.0, 1.0, (x - 0.108) / 0.05 + (1.095 - y) / 0.05)
}

fn reweigh(m: &mut MeshData, k: f32, sleeve: bool) {
    if !m.has_skin() {
        return;
    }
    let skin = m
        .positions()
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let s = m.skin_of(i);
            let (x, y) = (p.x.abs() / k, p.y / k);
            let left = p.x > 0.0;
            let (shoulder, arm) = if left {
                (Bone::ShoulderL, Bone::ArmL)
            } else {
                (Bone::ShoulderR, Bone::ArmR)
            };
            let share = if sleeve {
                if y < 0.985 {
                    return s;
                }
                arm_share(x, y)
            } else {
                // 겨드랑이와 옆구리는 몸통에 남는다 (팔을 들 때 물갈퀴처럼 끌려가지 않게)
                arm_share(x, y) * smooth(1.07, 1.14, y) * smooth(0.09, 0.118, x)
            };
            if !sleeve && share <= 0.0 {
                return s;
            }
            let on_arm = |j: u8| {
                [
                    Bone::ArmL,
                    Bone::ArmR,
                    Bone::ForearmL,
                    Bone::ForearmR,
                    Bone::HandL,
                    Bone::HandR,
                ]
                .iter()
                .any(|b| b.index() as u8 == j)
            };
            let old: Vec<(u8, f32)> = s
                .joints
                .into_iter()
                .zip(s.weights)
                .filter(|(_, w)| *w > 0.0)
                .collect();
            let total = |arm: bool| -> f32 {
                old.iter()
                    .filter(|(j, _)| on_arm(*j) == arm)
                    .map(|(_, w)| w)
                    .sum()
            };
            let (own, rest) = (total(true), total(false));
            let mut pairs = Vec::new();
            for (j, w) in &old {
                if on_arm(*j) {
                    pairs.push((*j, w / own * share));
                } else if !sleeve {
                    pairs.push((*j, w / rest * (1.0 - share)));
                }
            }
            if own <= 0.0 {
                pairs.push((arm.index() as u8, share));
            }
            if sleeve || rest <= 0.0 {
                pairs.push((shoulder.index() as u8, 1.0 - share));
            }
            SkinWeights::from_pairs(&pairs)
        })
        .collect();
    let whole = std::mem::take(m);
    *m = whole.with_skin(skin).expect("정점 수");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 어깨 끝에 떠 있는 옛 소매 자투리만 떼고, 몸통과 단추는 남긴다
    #[test]
    fn only_loose_shoulder_scraps_are_cut() {
        let piece = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
            let p = [a, b, c].map(|v| Vec3::new(v[0], v[1], v[2])).to_vec();
            MeshData::from_triangles(p, Some(vec![Vec3::Y; 3]), vec![0, 1, 2]).unwrap()
        };
        let mut all = piece([0.0, 0.9, 0.08], [0.1, 1.0, 0.0], [0.08, 1.16, 0.0]);
        let button = piece([0.08, 1.11, 0.05], [0.09, 1.12, 0.05], [0.08, 1.13, 0.05]);
        let scrap = piece([0.08, 1.07, 0.0], [0.11, 1.153, 0.0], [0.09, 1.157, 0.0]);
        all.append(&button, Mat4::IDENTITY);
        all.append(&scrap, Mat4::IDENTITY);
        assert_eq!(without_caps(&all, 1.0).index_list().len(), 6);
    }

    /// 몸통과 소매가 만나는 자리에서는 두 쪽의 무게가 이어진다
    #[test]
    fn sleeve_and_body_agree_at_the_seam() {
        let whole = |bone: Bone, x: f32, y: f32| {
            MeshData::from_triangles(
                vec![Vec3::new(x, y, 0.0); 3],
                Some(vec![Vec3::Y; 3]),
                vec![0, 1, 2],
            )
            .and_then(|m| m.with_skin(vec![SkinWeights::rigid(bone.index() as u8); 3]))
            .unwrap()
        };
        let arm = |m: &MeshData| -> f32 {
            let s = m.skin_of(0);
            s.joints
                .iter()
                .zip(s.weights)
                .filter(|(j, _)| **j == Bone::ArmL.index() as u8)
                .map(|(_, w)| w)
                .sum()
        };
        for y in [1.14, 1.15, 1.16] {
            let (mut a, mut b) = (
                whole(Bone::ArmL, 0.119, y),
                whole(Bone::ShoulderL, 0.119, y),
            );
            reweigh(&mut a, 1.0, true);
            reweigh(&mut b, 1.0, false);
            assert!((arm(&a) - arm(&b)).abs() < 1e-3, "{y}");
        }
        // 옆구리는 팔을 따라가지 않는다
        for y in [0.95, 1.02, 1.06] {
            let mut flank = whole(Bone::Chest, 0.125, y);
            reweigh(&mut flank, 1.0, false);
            assert_eq!(arm(&flank), 0.0, "{y}");
        }
    }
}
