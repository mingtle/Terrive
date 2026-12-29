//! 재단사: 두 사람 모델의 조각을 나누고 섞고 새로 만들어 꾸미기에서 고를 부품을 늘린다.
//!
//! 몸은 건드리지 않는다. 우리 모델(girl_a, boy_a)의 조각과 코드로 만든 모양만 쓴다.
//! - 눈동자를 좌우로 나눠 따로 칠한다
//! - 머리 가닥을 따로 떼어 브리지 색을 칠한다
//! - 두 몸은 같은 머리통이라 머리 모양을 서로 나눠 쓴다
//! - 옷과 아래옷도 서로 나눠 입는다 (남자 몸은 여자 몸의 1.07배, 같은 꼴이다)
//! - 치마 길이, 바지 모양, 양말 길이, 볼 화장과 얼굴 장식
//! - 얼굴 막대(face.rs)가 움직일 뼈 무게를 정한다
//!
//! 겉옷·신발·장신구처럼 새로 만드는 것은 boutique.rs에 있다.

use std::f32::consts::{PI, TAU};

use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, Rgb, SkinWeights, Surface};
use terrive_shared::avatar::Field;

use super::{Feature, HAIR_STYLES, Look, Tint, boutique};
use crate::components::NightLight;
use crate::expression::Expression;
use crate::face::{Extra, Marks, eye_weights, skin_weights, smooth};
use crate::skeleton::Bone;
use terrive_render::Material;

pub(super) type Groups = Vec<(Look, MeshData)>;

/// 치마 이름 (avatar의 아래옷)과 길이 배율
pub const SKIRTS: [(&str, f32); 4] = [
    ("skirt0", 1.0),
    ("skirt1", 1.35),
    ("skirt2", 1.7),
    ("skirt3", 2.18),
];
/// 이 높이(m) 아래만 남기면 발목 양말
const ANKLE: f32 = 0.115;
/// 살갗에서 띄우는 거리 (겹쳐 깜빡이지 않게)
const LIFT: f32 = 0.0016;
/// 두 모델의 머리 정점 색 평균 (모델 재질 배율은 빼고, 선형)
pub const BAKED_HAIR: Rgb = [0.0672, 0.0452, 0.0420];

/// 두 모델의 조각을 늘리고, 얼굴 뼈를 둘 자리를 돌려준다 (여자, 남자)
pub(super) fn fit(girl: &mut Groups, boy: &mut Groups) -> [Marks; 2] {
    let none = [Marks::default(); 2];
    let (Some(a), Some(b)) = (head_box(girl), head_box(boy)) else {
        return none;
    };
    let k = (b.1.y - b.0.y) / (a.1.y - a.0.y);
    for g in [&mut *girl, &mut *boy] {
        // 단발만 모델의 것을 쓰고, 나머지 머리 모양은 두피에서부터 새로 빚는다 (hair.rs)
        let bob = style("bob");
        g.retain(|(l, _)| l.feature == bob || !matches!(l.feature, Feature::HairStyle(_)));
        split_eyes(g);
        split_streaks(g);
        split_legs(g);
        mark_trims(g);
        faces(g);
    }
    let Some(marks) = marks_of(girl) else {
        return none;
    };
    let marks = [marks, marks.scaled(k)];
    let skirt = girl
        .iter()
        .find(|(l, _)| l.bone == Some(Bone::Skirt) && l.tint == Some(Tint::Pants))
        .map_or([0.05; 3], |(l, m)| {
            let c = m.mean_color();
            std::array::from_fn(|i| l.color[i] * c[i])
        });
    skirts(girl);
    trousers(boy, skirt);
    // 옷과 아래옷을 나눠 입는다
    let share = |groups: &Groups, k: f32, own: &[u8]| -> Groups {
        let mine = |l: &Look| match l.feature {
            Feature::Outfit(i) | Feature::Trim(i) => own.contains(&i),
            Feature::Bottom(_) | Feature::Bare | Feature::Under => true,
            _ => false,
        };
        let list: Groups = groups.iter().filter(|(l, _)| mine(l)).cloned().collect();
        resized(&list, k)
    };
    let from_girl = share(girl, k, &[0, 1]);
    let from_boy = share(boy, 1.0 / k, &[2, 3]);
    // 양말도 같은 다리에 맞는 것으로 (색은 남자 모델의 것)
    let sock = |l: &Look| matches!(l.feature, Feature::Sock(_));
    if let Some(color) = boy.iter().find(|(l, _)| sock(l)).map(|(l, _)| l.color) {
        boy.retain(|(l, _)| !sock(l));
        let own: Groups = girl.iter().filter(|(l, _)| sock(l)).cloned().collect();
        let own = resized(&own, k);
        boy.extend(own.into_iter().map(|(l, m)| (Look { color, ..l }, m)));
    }
    boy.extend(from_girl);
    girl.extend(from_boy);
    // 새로 만든 부품
    let stock = boutique::stock(girl, &marks[0]);
    let (styles, rest): (Groups, Groups) = stock
        .into_iter()
        .partition(|(l, _)| matches!(l.feature, Feature::HairStyle(_)));
    boy.extend(resized(&rest, k));
    girl.extend(rest);
    girl.extend(styles);
    for (g, m) in [(&mut *girl, &marks[0]), (&mut *boy, &marks[1])] {
        finish_hair(g, m);
    }
    let (from_girl, from_boy) = (hair_of(girl), hair_of(boy));
    boy.extend(moved(&from_girl, a, b));
    girl.extend(moved(&from_boy, b, a));
    for (g, m) in [(&mut *girl, &marks[0]), (&mut *boy, &marks[1])] {
        bone_faces(g, m);
        hang_cloth(g, m);
    }
    let k = [marks[0], marks[1]].map(|m| m.eye.y / 1.30);
    super::hands::add(girl, k[0]);
    super::hands::add(boy, k[1]);
    std::thread::scope(|s| {
        s.spawn(|| super::seam::sew(girl, k[0]));
        super::seam::sew(boy, k[1]);
    });
    marks
}

/// 치마·코트 자락·망토를 흔들리는 줄에 매단다
fn hang_cloth(groups: &mut Groups, m: &Marks) {
    let k = m.eye.y / 1.30;
    let capes = terrive_shared::avatar::Avatar::DEFAULT
        .choices(Field::Outer)
        .iter()
        .position(|(_, name, _)| *name == "cape");
    for (look, mesh) in groups.iter_mut() {
        if look.bone == Some(Bone::Skirt) {
            let cape =
                matches!(look.feature, Feature::Pick(Field::Outer, n) if Some(n as usize) == capes);
            *mesh = crate::cloth::hang(std::mem::take(mesh), k, cape);
        }
    }
}

/// 온몸을 고르게 늘려 다른 몸에 맞춘다
fn resized(groups: &Groups, k: f32) -> Groups {
    groups
        .iter()
        .map(|(l, m)| {
            let mut out = MeshData::default();
            out.append(m, Mat4::from_scale(Vec3::splat(k)));
            (*l, out)
        })
        .collect()
}

/// 얼굴에서 눈·입·코·볼의 자리를 잰다
fn marks_of(groups: &Groups) -> Option<Marks> {
    let open = Feature::Face {
        expr: Expression::Neutral,
        blink: true,
    };
    let union = |keep: &dyn Fn(&Look) -> bool| {
        groups
            .iter()
            .filter(|(l, _)| keep(l))
            .filter_map(|(_, m)| m.bounds())
            .reduce(|(a, b), (lo, hi)| {
                (
                    Vec3::new(a.x.min(lo.x), a.y.min(lo.y), a.z.min(lo.z)),
                    Vec3::new(b.x.max(hi.x), b.y.max(hi.y), b.z.max(hi.z)),
                )
            })
    };
    let iris = Some(Tint::Eye { left: true });
    let (lo, hi) = union(&|l| l.feature == open && l.tint == iris)?;
    let eye = (lo + hi) * 0.5;
    let mut head = MeshData::default();
    for (l, m) in groups {
        if l.bone == Some(Bone::Head) && l.tint == Some(Tint::Skin) && l.feature == Feature::None {
            head.append(m, Mat4::IDENTITY);
        }
    }
    let p = head.positions();
    let face = head.filter(|t| t.iter().all(|i| p[*i].z > 0.02 && p[*i].y < eye.y + 0.08));
    let skin = Skin::of(&face);
    let on = |x: f32, y: f32| skin.at(x, y);
    let (_, normal) = on(eye.x, eye.y)?;
    Some(Marks {
        eye,
        eye_normal: Vec3::new(normal.x, 0.0, normal.z).normalize(),
        brow: on(eye.x, eye.y + 0.045)?.0,
        mouth: on(0.0, eye.y - 0.078)?.0,
        nose: on(0.0, eye.y - 0.03)?.0,
        cheek: on(0.062, eye.y - 0.046)?.0,
        hair_y: eye.y - 0.02,
        wing: Vec3::new(0.022, 1.075, -0.088),
        tail: Vec3::new(0.0, 0.862, -0.112),
        tail_tip: Vec3::new(0.05, 0.80, -0.36),
    })
}

/// 귀밑에서 각지게 끊긴 머리통 옆을 턱으로 비스듬히 잇는다 (짧은 머리에서만 보이는 곳)
fn jowls(mut mesh: MeshData, m: &Marks) -> MeshData {
    let k = m.eye.y / 1.30;
    let slim = |p: Vec3| {
        let t = smooth(-0.036, 0.012, (p.y - m.eye.y) / k);
        let widest = (0.086 + 0.046 * t) * k;
        // 얼굴 앞쪽은 건드리지 않는다
        let part = smooth(0.045, 0.015, p.z / k);
        let over = (p.x.abs() - widest).max(0.0) * part;
        Vec3::new(p.x - over * p.x.signum(), p.y, p.z)
    };
    let old: Vec<(Vec3, Vec3)> = mesh.positions_and_normals().collect();
    let p: Vec<Vec3> = old.iter().map(|(p, _)| slim(*p)).collect();
    let fresh = smooth_normals(&p, mesh.index_list());
    let n = old.iter().zip(&p).zip(fresh);
    let n = n
        .map(|(((a, n), b), new)| if (*a - *b).length() > 1e-6 { new } else { *n })
        .collect();
    mesh.set_shape(p, n);
    mesh
}

/// 얼굴 그림과 살갗이 얼굴 뼈를 따르게 한다
fn bone_faces(groups: &mut Groups, m: &Marks) {
    let old = std::mem::take(groups);
    let k = m.eye.y / 1.30;
    for (look, mesh) in old {
        let soft = |mesh: &MeshData| {
            let skin = mesh.positions().iter().map(|p| skin_weights(*p, m));
            mesh.clone().with_skin(skin.collect()).expect("정점 수")
        };
        let skin = look.bone == Some(Bone::Head)
            && look.tint == Some(Tint::Skin)
            && look.feature == Feature::None;
        if skin || matches!(look.feature, Feature::Blush(_) | Feature::Mark(_)) {
            let mesh = if skin { jowls(mesh, m) } else { mesh };
            groups.push((look, soft(&mesh)));
            continue;
        }
        let Feature::Face { blink, .. } = look.feature else {
            groups.push((look, mesh));
            continue;
        };
        let (mut rest, mut brows) = (MeshData::default(), MeshData::default());
        for piece in mesh.pieces() {
            let Some((lo, hi)) = piece.bounds() else {
                continue;
            };
            let c = (lo + hi) * 0.5;
            let left = c.x > 0.0;
            let brow = !blink && c.y > m.eye.y + 0.028 * k;
            // 볼에 그은 선은 눈이 아니라 볼살을 따른다
            let cheek = c.y < m.eye.y - 0.030 * k;
            let bone = if c.y < m.eye.y - 0.058 * k {
                Some(Extra::Mouth)
            } else if c.x.abs() < 0.008 * k && c.y < m.eye.y - 0.012 * k {
                Some(Extra::Nose)
            } else {
                match (brow, left) {
                    (true, true) => Some(Extra::BrowL),
                    (true, false) => Some(Extra::BrowR),
                    _ => None,
                }
            };
            let skin = piece.positions().iter().map(|p| match bone {
                Some(b) => SkinWeights::rigid(b.joint()),
                None if cheek => skin_weights(*p, m),
                None => eye_weights(*p, m),
            });
            let skin = skin.collect();
            let piece = piece.with_skin(skin).expect("정점 수");
            let to = if brow { &mut brows } else { &mut rest };
            to.append(&piece, Mat4::IDENTITY);
        }
        if rest.vertex_count() > 0 {
            groups.push((look, rest));
        }
        if brows.vertex_count() > 0 {
            let tint = Some(Tint::Brow);
            groups.push((Look { tint, ..look }, brows));
        }
    }
}

/// 머리카락마다 끝 자리(끝 물들임)와 길이 조절 뼈를 정한다
fn finish_hair(groups: &mut Groups, m: &Marks) {
    let mut low = std::collections::HashMap::new();
    for (l, mesh) in groups.iter() {
        if let (Feature::HairStyle(i), Some((lo, _))) = (l.feature, mesh.bounds()) {
            let y = low.entry(i).or_insert(f32::MAX);
            *y = f32::min(*y, lo.y);
        }
    }
    for (l, mesh) in groups.iter_mut() {
        if l.tint == Some(Tint::Skin) {
            continue; // 짧은 머리에 딸린 귀
        }
        if let Feature::HairStyle(i) = l.feature {
            let span = Some((low[&i], m.eye.y + 0.06));
            let m2 = boutique::tipped(std::mem::take(mesh), span);
            *mesh = boutique::lengthened(m2, m);
        }
    }
}

fn centroid(m: &MeshData, t: [usize; 3]) -> Vec3 {
    let p = m.positions();
    (p[t[0]] + p[t[1]] + p[t[2]]) * (1.0 / 3.0)
}

/// 조각 하나를 여럿으로 나눠 갈아 끼운다
fn replace(groups: &mut Groups, f: impl Fn(&Look, &MeshData) -> Option<Groups>) {
    let old = std::mem::take(groups);
    for (look, mesh) in old {
        match f(&look, &mesh) {
            Some(new) => groups.extend(new.into_iter().filter(|(_, m)| m.vertex_count() > 0)),
            None => groups.push((look, mesh)),
        }
    }
}

/// 실제로 보이는 색 (재질 색 × 정점 색 평균)
fn shown(look: &Look, mesh: &MeshData) -> Rgb {
    let m = mesh.mean_color();
    [0, 1, 2].map(|i| look.color[i] * m[i])
}

/// 눈동자: 갈색인 깜빡이는 조각. +x가 캐릭터의 왼쪽
fn split_eyes(groups: &mut Groups) {
    replace(groups, |look, mesh| {
        if !matches!(look.feature, Feature::Face { blink: true, .. }) {
            return None;
        }
        let c = shown(look, mesh);
        if !(c[0] > 0.05 && c[0] > c[2] * 2.5) {
            return None;
        }
        Some(
            [true, false]
                .map(|left| {
                    let half = mesh.filter(|t| (centroid(mesh, t).x > 0.0) == left);
                    let tint = Some(Tint::Eye { left });
                    (Look { tint, ..*look }, half)
                })
                .into(),
        )
    });
}

/// 브리지: 머리 가닥(겹쳐 놓인 얇은 조각들) 가운데 앞머리 양옆과 옆머리 몇 가닥
fn split_streaks(groups: &mut Groups) {
    replace(groups, |look, mesh| {
        if !matches!(look.feature, Feature::HairStyle(_)) || look.outline {
            return None;
        }
        let mut rest = MeshData::default();
        let mut streak = MeshData::default();
        for piece in mesh.pieces() {
            let Some((lo, hi)) = piece.bounds() else {
                continue;
            };
            let mid = (lo + hi) * 0.5;
            let front = mid.z > 0.02 && mid.x.abs() > 0.03;
            let to = if front { &mut streak } else { &mut rest };
            to.append(&piece, Mat4::IDENTITY);
        }
        let tint = Some(Tint::Streak);
        Some(vec![(*look, rest), (Look { tint, ..*look }, streak)])
    });
}

/// 다리: 양말을 길이별로 나누고, 신발·다리 살을 따로 칠할 수 있게
fn split_legs(groups: &mut Groups) {
    use Bone::{Hips, ShinL, ShinR, ThighL, ThighR};
    replace(groups, |look, mesh| {
        let shin = matches!(look.bone, Some(ShinL | ShinR));
        let thigh = matches!(look.bone, Some(ThighL | ThighR));
        if look.tint == Some(Tint::Skin) && (shin || thigh || look.bone == Some(Hips)) {
            let tint = Some(Tint::Leg);
            let feature = Feature::Bare;
            return Some(vec![(
                Look {
                    tint,
                    feature,
                    ..*look
                },
                mesh.clone(),
            )]);
        }
        if !(shin || thigh) || look.tint.is_some() || look.feature != Feature::None {
            return None;
        }
        let top = mesh.bounds().map_or(0.0, |(_, hi)| hi.y);
        if shin && top < 0.1 {
            let tint = Some(Tint::Shoe);
            // 단화 (다른 신발을 신으면 벗는다)
            let feature = Feature::Pick(Field::Shoes, 0);
            return Some(vec![(
                Look {
                    tint,
                    feature,
                    ..*look
                },
                mesh.clone(),
            )]);
        }
        let sock = |part| Look {
            tint: Some(Tint::Sock),
            feature: Feature::Sock(part),
            ..*look
        };
        if thigh {
            // 윗단은 살갗에서 조금 띄운다 (살이 비쳐 끝이 들쭉날쭉해 보이지 않게)
            let edge = boutique::reshaped(mesh, |p, n| {
                p + n * (0.0038 + 0.0012 * smooth(top - 0.07, top - 0.02, p.y))
            });
            let n = edge.vertex_count();
            let edge = edge
                .with_colors(vec![mesh.mean_color(); n])
                .expect("정점 수");
            return Some(vec![(sock(2), edge)]);
        }
        // 종아리 뒤로 살이 비치지 않게 발목 위부터 조금 띄운다
        let mesh = &boutique::reshaped(mesh, |p, n| p + n * (0.0038 * smooth(0.09, 0.15, p.y)));
        let low = |t| centroid(mesh, t).y < ANKLE;
        Some(vec![
            (sock(0), mesh.filter(low)),
            (sock(1), mesh.filter(|t| !low(t))),
        ])
    });
}

/// 옷에 달린 것(리본·넥타이·끈): 흰 목둘레는 옷의 일부로 둔다
fn mark_trims(groups: &mut Groups) {
    for (look, mesh) in groups.iter_mut() {
        if let Feature::Outfit(i) = look.feature
            && look.bone == Some(Bone::Chest)
            && look.tint.is_none()
        {
            let c = shown(look, mesh);
            if c[0].min(c[1]).min(c[2]) < 0.45 {
                look.feature = Feature::Trim(i);
                look.tint = Some(Tint::Dye(Field::TrimColor, 100));
            }
        }
    }
}

/// 긴 치마: 허리는 그대로 두고 아래로 늘인다 (퍼지는 기울기를 이어서 조금 넓어진다)
fn skirts(groups: &mut Groups) {
    replace(groups, |look, mesh| {
        if look.bone != Some(Bone::Skirt) {
            return None;
        }
        let (lo, hi) = mesh.bounds()?;
        let long = SKIRTS.into_iter().map(|(name, k)| {
            let mut m = mesh.clone();
            m.map_positions(|p| {
                let t = (hi.y - p.y) / (hi.y - lo.y);
                // 드레스 자락은 아래로 갈수록 더 풍성하게
                let full = if name == "skirt3" { 0.16 * t * t } else { 0.0 };
                let wide = 1.0 + (k - 1.0) * 0.3 * t + full;
                Vec3::new(p.x * wide, hi.y - (hi.y - p.y) * k, p.z * wide)
            });
            let feature = Feature::Bottom(name);
            (Look { feature, ..*look }, m)
        });
        Some(long.collect())
    });
}

/// 바지 셋: 긴 바지, 아래로 넓어지는 바지, 무릎 위 반바지. `skirt`: 속바지를 물들일 치마 색
fn trousers(groups: &mut Groups, skirt: Rgb) {
    /// 반바지 밑단 높이 (무릎 위)
    const HEM: f32 = 0.505;
    /// 속바지 밑단 (기본 치마의 단보다 위라 서 있으면 보이지 않는다)
    const UNDER_HEM: f32 = 0.555;
    replace(groups, |look, mesh| {
        if look.tint != Some(Tint::Pants) || look.bone == Some(Bone::Skirt) {
            return None;
        }
        let named = |name| Look {
            feature: Feature::Bottom(name),
            ..*look
        };
        let leg = look.bone != Some(Bone::Hips);
        let mut wide = mesh.clone();
        if leg {
            wide.map_positions(|p| {
                let t = smooth(0.62, 0.12, p.y);
                let (side, c) = (p.x.signum(), 0.066 * p.x.signum());
                let x = c + (p.x - c) * (1.0 + 0.5 * t);
                let y = p.y - 0.062 * smooth(0.3, 0.12, p.y);
                Vec3::new((x * side).max(0.003) * side, y, p.z * (1.0 + 0.5 * t))
            });
        }
        // 긴 바지: 허벅지에서 무릎, 발목으로 갈수록 좁아지고 밑단은 신발 위에 닿는다
        let mut slim = mesh.clone();
        if leg {
            slim.map_positions(|p| {
                let k = 1.0 - 0.08 * smooth(0.54, 0.34, p.y) - 0.13 * smooth(0.25, 0.12, p.y);
                let c = (0.052 + (p.y - 0.073) * 0.034) * p.x.signum();
                let y = p.y - 0.026 * smooth(0.20, 0.11, p.y);
                Vec3::new(c + (p.x - c) * k, y, p.z * (0.35 + 0.65 * k))
            });
        }
        let mut out = vec![(named("pants"), slim), (named("wide"), wide)];
        let shin = matches!(look.bone, Some(Bone::ShinL | Bone::ShinR));
        if !shin {
            let mut short = mesh.clone();
            short.map_positions(|p| {
                let flare = 1.0 + 0.1 * smooth(0.62, HEM, p.y);
                let c = 0.07 * p.x.signum();
                let x = if leg { c + (p.x - c) * flare } else { p.x };
                // 가랑이 쪽은 그대로 둔다 (두 다리 사이가 벌어지지 않게)
                let x = if p.x.abs() < 0.07 { p.x } else { x };
                Vec3::new(x, p.y.max(HEM), p.z * flare)
            });
            if leg {
                // 밑단으로 모인 정점은 허벅지만 따른다 (무릎을 굽혀도 딸려 가지 않게)
                let thigh = look.bone.map_or(0, |b| b.index() as u8);
                let skin = (0..short.vertex_count())
                    .map(|i| {
                        if mesh.positions()[i].y < HEM + 0.01 {
                            SkinWeights::rigid(thigh)
                        } else {
                            mesh.skin_of(i)
                        }
                    })
                    .collect();
                short = short.with_skin(skin).expect("정점 수");
            }
            out.push((named("shorts"), short));
            // 속바지: 달리거나 웅크리거나 기어도 치마 안의 맨살이 보이지 않는다
            let mut under = mesh.clone();
            under.map_positions(|p| {
                let c = 0.07 * p.x.signum();
                let x = if leg && p.x.abs() > 0.02 {
                    c + (p.x - c) * 0.97
                } else {
                    p.x
                };
                // 천 밖으로 비치지 않게 몸에 붙인다. 허리로 갈수록 더
                let up = smooth(0.74, 0.84, p.y);
                let (x, z) = (x * (1.0 - 0.07 * up), p.z * (0.93 - 0.05 * up));
                Vec3::new(x, p.y.max(UNDER_HEM), z)
            });
            if leg {
                let thigh = look.bone.map_or(0, |b| b.index() as u8);
                let skin = (0..under.vertex_count())
                    .map(|i| {
                        if mesh.positions()[i].y < UNDER_HEM + 0.01 {
                            SkinWeights::rigid(thigh)
                        } else {
                            mesh.skin_of(i)
                        }
                    })
                    .collect();
                under = under.with_skin(skin).expect("정점 수");
            }
            let n = under.vertex_count();
            let under = under.with_colors(vec![[1.0; 3]; n]).expect("정점 수");
            let plain = Look {
                feature: Feature::Under,
                // 치마와 같은 색: 자락이 몸에 붙는 순간에도 다른 색 얼룩이 비치지 않는다
                tint: Some(Tint::Pants),
                color: skirt.map(|c| c * 0.8),
                ..*look
            };
            out.push((plain, under));
        }
        Some(out)
    });
}

// ───────── 머리 ─────────

/// 머리 피부의 크기 (최소, 최대): 두 몸의 머리를 맞춰 보는 기준
pub(super) fn head_box(groups: &Groups) -> Option<(Vec3, Vec3)> {
    groups
        .iter()
        .filter(|(l, _)| {
            l.bone == Some(Bone::Head) && l.tint == Some(Tint::Skin) && l.feature == Feature::None
        })
        .find_map(|(_, m)| m.bounds())
}

fn hair_of(groups: &Groups) -> Groups {
    groups
        .iter()
        .filter(|(l, _)| matches!(l.feature, Feature::HairStyle(_)))
        .cloned()
        .collect()
}

/// 한 머리통의 것을 다른 머리통으로 옮긴다 (고르게 늘리고 자리를 맞춘다)
fn moved(groups: &Groups, from: (Vec3, Vec3), to: (Vec3, Vec3)) -> Groups {
    let k = (to.1.y - to.0.y) / (from.1.y - from.0.y);
    let base = |(lo, hi): (Vec3, Vec3)| Vec3::new(0.0, lo.y, (lo.z + hi.z) * 0.5);
    let m = Mat4::from_translation(base(to))
        * Mat4::from_scale(Vec3::splat(k))
        * Mat4::from_translation(-base(from));
    groups
        .iter()
        .map(|(l, mesh)| {
            let mut out = MeshData::default();
            out.append(mesh, m);
            (*l, out)
        })
        .collect()
}

pub(super) fn style(name: &str) -> Feature {
    let i = HAIR_STYLES.iter().position(|s| *s == name).unwrap_or(0);
    Feature::HairStyle(i as u8)
}

/// 돌돌 만 머리: 둥근 덩어리에 나선 홈
pub(super) fn coil(out: &mut MeshData, center: Vec3, r: f32) {
    let mut ball = MeshData::sphere(28, 18);
    ball.map_positions(|p| {
        let d = p.normalize();
        let a = d.z.atan2(d.x);
        let groove = ((a + d.y * 5.0) * 2.0).sin().abs().powf(0.45);
        d * (r * (0.86 + 0.14 * groove))
    });
    out.append(
        &ball,
        Mat4::from_translation(center) * Mat4::from_scale(Vec3::new(1.0, 0.86, 1.0)),
    );
}

/// 누운 고리 (머리끈)
pub(super) fn ring(out: &mut MeshData, center: Vec3, r: f32, thick: f32) {
    out.append(&torus(r, thick, 0.0, TAU), Mat4::from_translation(center));
}

/// 축 방향이 `axis`인 고리 (x축만 쓴다)
pub(super) fn ring_facing(out: &mut MeshData, center: Vec3, axis: Vec3, r: f32, thick: f32) {
    let turn = Mat4::from_rotation_z(PI * 0.5 * axis.x);
    let m = Mat4::from_translation(center) * turn;
    out.append(&torus(r, thick, 0.0, TAU), m);
}

/// 고리: y축 둘레, 각도 a0부터 a1까지
pub fn torus(r: f32, thick: f32, a0: f32, a1: f32) -> MeshData {
    let (n, m) = (28usize, 8usize);
    let (mut p, mut nor, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..=n {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        for k in 0..=m {
            let b = TAU * k as f32 / m as f32;
            let d = out * b.cos() + Vec3::Y * b.sin();
            p.push(out * r + d * thick);
            nor.push(d);
        }
    }
    grid(&mut idx, n, m);
    MeshData::from_triangles(p, Some(nor), idx).expect("고리")
}

/// (n+1)×(m+1) 정점 격자의 삼각형
fn grid(idx: &mut Vec<u32>, n: usize, m: usize) {
    let row = m + 1;
    for i in 0..n {
        for k in 0..m {
            let a = (i * row + k) as u32;
            let (b, c, d) = (a + 1, a + row as u32, a + row as u32 + 1);
            idx.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
}

/// 꺾은 점들을 부드럽게 잇는 자리 (t: 0..점 수-1)
pub(super) fn along(path: &[Vec3], t: f32) -> Vec3 {
    let last = path.len() - 1;
    let i = (t.floor() as usize).min(last - 1);
    let u = t - i as f32;
    let p = |k: isize| path[(i as isize + k).clamp(0, last as isize) as usize];
    let (a, b, c, d) = (p(-1), p(0), p(1), p(2));
    (b * 2.0
        + (c - a) * u
        + (a * 2.0 - b * 5.0 + c * 4.0 - d) * (u * u)
        + (b * 3.0 - a - c * 3.0 + d) * (u * u * u))
        * 0.5
}

/// 길을 따라가는 대롱 (납작한 정도 flat, 결을 따라 얕은 골)
pub(super) fn tube(out: &mut MeshData, path: &[Vec3], radii: &[f32], flat: f32) {
    let last = (path.len() - 1) as f32;
    let radius = |t: f32| {
        let i = (t.floor() as usize).min(radii.len() - 2);
        let u = t - i as f32;
        let u = u * u * (3.0 - 2.0 * u);
        radii[i] + (radii[i + 1] - radii[i]) * u
    };
    sweep(out, path, 36, |t, a| {
        let r = radius(t * last);
        let lock = 1.0 - 0.1 * (a * 4.0).cos().abs().powf(6.0);
        (r * lock, r * lock * flat)
    });
}

/// 땋은 머리: 두 갈래가 번갈아 볼록한 마디
pub(super) fn braid(out: &mut MeshData, path: &[Vec3], r: f32) {
    sweep(out, path, 72, |t, a| {
        let knots = 7.0;
        let side = if a.cos() > 0.0 { 0.0 } else { 0.5 };
        let bump = (PI * (t * knots + side)).sin().abs().powf(0.6);
        let taper = (1.0 - t * 0.35) * (0.3 + 0.7 * (t * 9.0).min(1.0));
        let k = r * taper * (0.72 + 0.28 * bump);
        (k, k * 0.8)
    });
}

/// 길을 따라 단면을 밀어 만든다. `shape(t, 각도)`는 옆·앞 방향 반지름
pub(super) fn sweep(
    out: &mut MeshData,
    path: &[Vec3],
    steps: usize,
    shape: impl Fn(f32, f32) -> (f32, f32),
) {
    sweep_on(out, path, (steps, 16), None, shape);
}

/// `sweep`과 같되 단면의 앞쪽이 늘 `center`에서 바깥을 본다 (머리통에 누운 가닥). size: (마디, 둘레)
pub(super) fn sweep_on(
    out: &mut MeshData,
    path: &[Vec3],
    (steps, sides): (usize, usize),
    center: Option<Vec3>,
    shape: impl Fn(f32, f32) -> (f32, f32),
) {
    let last = (path.len() - 1) as f32;
    let (mut p, mut idx) = (Vec::new(), Vec::new());
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let here = along(path, t * last);
        let ahead = along(path, (t * last + 0.02).min(last));
        let behind = along(path, (t * last - 0.02).max(0.0));
        let dir = (ahead - behind).normalize();
        let face = center.map_or(Vec3::Z, |c| here - c);
        let u = face.cross(dir).normalize();
        let v = dir.cross(u);
        for k in 0..=sides {
            let a = TAU * (k % sides) as f32 / sides as f32;
            let (rx, ry) = shape(t, a);
            p.push(here + u * (a.cos() * rx) + v * (a.sin() * ry));
        }
    }
    grid(&mut idx, steps, sides);
    // 끝을 막는다
    for (row, flip) in [(0, true), (steps, false)] {
        let start = (row * (sides + 1)) as u32;
        let mid = p[start as usize..start as usize + sides]
            .iter()
            .fold(Vec3::ZERO, |a, b| a + *b)
            * (1.0 / sides as f32);
        let c = p.len() as u32;
        p.push(mid);
        for k in 0..sides as u32 {
            let (a, b) = (start + k, start + k + 1);
            idx.extend_from_slice(&if flip { [c, b, a] } else { [c, a, b] });
        }
    }
    let normals = smooth_normals(&p, &idx);
    let m = MeshData::from_triangles(p, Some(normals), idx).expect("대롱");
    out.append(&m, Mat4::IDENTITY);
}

/// 같은 자리의 면 법선을 평균낸다
pub(super) fn smooth_normals(p: &[Vec3], idx: &[u32]) -> Vec<Vec3> {
    let key = |v: Vec3| [v.x, v.y, v.z].map(|c| (c * 1e5).round() as i32);
    let mut sum: std::collections::HashMap<[i32; 3], Vec3> = Default::default();
    for t in idx.chunks(3) {
        let [a, b, c] = [0, 1, 2].map(|i| p[t[i] as usize]);
        let n = (b - a).cross(c - a);
        for v in [a, b, c] {
            *sum.entry(key(v)).or_default() += n;
        }
    }
    p.iter()
        .map(|v| match sum.get(&key(*v)) {
            Some(n) if n.length() > 1e-12 => n.normalize(),
            _ => Vec3::Y,
        })
        .collect()
}

// ───────── 얼굴 ─────────

/// 얼굴 살갗: 앞에서 본 (x, y)의 겉면 자리와 법선
pub(super) struct Skin<'a> {
    mesh: &'a MeshData,
    normals: Vec<Vec3>,
}

impl<'a> Skin<'a> {
    pub(super) fn of(mesh: &'a MeshData) -> Self {
        Self {
            normals: mesh.positions_and_normals().map(|(_, n)| n).collect(),
            mesh,
        }
    }

    pub(super) fn at(&self, x: f32, y: f32) -> Option<(Vec3, Vec3)> {
        let p = self.mesh.positions();
        let mut best: Option<(Vec3, Vec3)> = None;
        for t in self.mesh.index_list().chunks(3) {
            let i = [0, 1, 2].map(|k| t[k] as usize);
            let [a, b, c] = i.map(|k| p[k]);
            if x < a.x.min(b.x).min(c.x) - 1e-5
                || x > a.x.max(b.x).max(c.x) + 1e-5
                || y < a.y.min(b.y).min(c.y) - 1e-5
                || y > a.y.max(b.y).max(c.y) + 1e-5
            {
                continue;
            }
            let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
            if d.abs() < 1e-12 {
                continue;
            }
            let u = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / d;
            let v = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / d;
            let w = 1.0 - u - v;
            if u < -1e-4 || v < -1e-4 || w < -1e-4 {
                continue;
            }
            let z = a.z * u + b.z * v + c.z * w;
            if best.is_none_or(|(q, _)| z > q.z) {
                let n = self.normals[i[0]] * u + self.normals[i[1]] * v + self.normals[i[2]] * w;
                best = Some((Vec3::new(x, y, z), n.normalize()));
            }
        }
        best
    }

    /// 가운데를 둘러싼 테두리를 살갗에 붙인 조각 (안쪽으로 네 겹 나눠 볼의 굴곡을 따른다)
    pub(super) fn patch(&self, center: (f32, f32), outline: &[(f32, f32)], lift: f32) -> MeshData {
        let rings = 4;
        let n = outline.len();
        let (mut p, mut nor, mut idx) = (Vec::new(), Vec::new(), Vec::new());
        for r in 0..=rings {
            let k = r as f32 / rings as f32;
            for (x, y) in outline {
                let (px, py) = (center.0 + x * k, center.1 + y * k);
                let Some((at, normal)) = self.at(px, py) else {
                    return MeshData::default();
                };
                p.push(at + normal * lift);
                nor.push(normal);
            }
        }
        for r in 0..rings {
            for k in 0..n {
                let j = (k + 1) % n;
                let [a, b, c, d] =
                    [(r, k), (r, j), (r + 1, k), (r + 1, j)].map(|(r, k)| (r * n + k) as u32);
                idx.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        MeshData::from_triangles(p, Some(nor), idx).expect("얼굴 조각")
    }
}

pub(super) fn oval(rx: f32, ry: f32) -> Vec<(f32, f32)> {
    (0..20)
        .map(|k| {
            let a = TAU * k as f32 / 20.0;
            (a.cos() * rx, a.sin() * ry)
        })
        .collect()
}

pub(super) fn star(r: f32) -> Vec<(f32, f32)> {
    (0..10)
        .map(|k| {
            let a = PI * 0.5 + TAU * k as f32 / 10.0;
            let r = if k % 2 == 0 { r } else { r * 0.48 };
            (a.cos() * r, a.sin() * r)
        })
        .collect()
}

pub(super) fn heart(r: f32) -> Vec<(f32, f32)> {
    (0..28)
        .map(|k| {
            let a = -TAU * k as f32 / 28.0;
            let x = a.sin().powi(3);
            let y =
                (13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos())
                    / 16.0;
            (x * r, y * r)
        })
        .collect()
}

/// 물방울 (위가 뾰족하다)
fn drop(r: f32) -> Vec<(f32, f32)> {
    (0..20)
        .map(|k| {
            let a = TAU * k as f32 / 20.0;
            let up = a.sin().max(0.0);
            (
                a.cos() * r * (1.0 - up * 0.55),
                a.sin() * r * (1.0 + up * 0.7),
            )
        })
        .collect()
}

/// 기울인 둥근 막대
fn bar(half: f32, r: f32, tilt: f32) -> Vec<(f32, f32)> {
    let (s, c) = tilt.sin_cos();
    (0..20)
        .map(|k| {
            let a = TAU * (k as f32 + 0.5) / 20.0;
            let x = a.cos() * r + if a.cos() > 0.0 { half } else { -half };
            let y = a.sin() * r;
            (x * c - y * s, x * s + y * c)
        })
        .collect()
}

/// 볼 화장과 얼굴 장식을 살갗에 붙인다 (avatar의 볼·얼굴 장식 번호 순서)
fn faces(groups: &mut Groups) {
    let eye = Feature::Face {
        expr: Expression::Neutral,
        blink: true,
    };
    let eyes = groups
        .iter()
        .filter(|(l, _)| l.feature == eye)
        .filter_map(|(_, m)| m.bounds())
        .reduce(|(a, b), (lo, hi)| {
            (
                Vec3::new(a.x.min(lo.x), a.y.min(lo.y), a.z.min(lo.z)),
                Vec3::new(b.x.max(hi.x), b.y.max(hi.y), b.z.max(hi.z)),
            )
        });
    let Some((eye_lo, eye_hi)) = eyes else { return };
    let ey = (eye_lo.y + eye_hi.y) * 0.5;
    let Some(head) = groups
        .iter()
        .find(|(l, _)| {
            l.bone == Some(Bone::Head) && l.tint == Some(Tint::Skin) && l.feature == Feature::None
        })
        .map(|(_, m)| m.clone())
    else {
        return;
    };
    let Some((lo, hi)) = head.bounds() else {
        return;
    };
    // 남자 모델의 머리 높이(0.30m)를 1로 본 크기
    let s = (hi.y - lo.y) / 0.30;
    // 앞을 보는 얼굴 부분만 훑는다 (머리통 전체는 삼각형이 너무 많다)
    let p = head.positions();
    let face = head.filter(|t| {
        t.iter().all(|&i| {
            let (dx, dy) = (p[i].x.abs(), p[i].y - ey);
            p[i].z > 0.0 && dx < 0.12 * s && dy < 0.02 * s && dy > -0.11 * s
        })
    });
    let skin = Skin::of(&face);
    let look = |feature, tint, color| Look {
        color,
        outline: false,
        night: NightLight::None,
        tint,
        surface: Surface::Fine,
        bone: Some(Bone::Head),
        bend: None,
        feature,
        material: Material::Skin,
    };
    let mut add = |x: f32, y: f32, shape: Vec<(f32, f32)>, layer: f32, look: Look| {
        let shape: Vec<_> = shape.iter().map(|(a, b)| (a * s, b * s)).collect();
        let mut m = skin.patch((x * s, ey + y * s), &shape, LIFT + layer * 0.0004);
        if m.vertex_count() > 0 {
            m.map_joints(|j| j, Bone::Head.index() as u8);
            groups.push((look, m));
        }
    };
    let sides = [-1.0f32, 1.0];
    // 볼: 겹쳐 놓은 타원 셋 (바깥이 옅다)
    let blushes: [(u8, Rgb, f32, f32); 3] = [
        (1, [0.50, 0.21, 0.13], 0.025, 0.013),
        (2, [0.50, 0.11, 0.17], 0.024, 0.013),
        (3, [0.48, 0.10, 0.09], 0.021, 0.012),
    ];
    for (kind, color, rx, ry) in blushes {
        for (layer, (size, amount)) in [(1.0, 0.2), (0.78, 0.36), (0.55, 0.5)].iter().enumerate() {
            let tint = Some(Tint::Blush((amount * 100.0) as u8));
            let l = look(Feature::Blush(kind), tint, color);
            for side in sides {
                add(
                    0.06 * side,
                    -0.046,
                    oval(rx * size, ry * size),
                    layer as f32,
                    l,
                );
            }
            if kind == 3 {
                add(
                    0.0,
                    -0.036,
                    oval(0.011 * size, 0.008 * size),
                    layer as f32,
                    l,
                );
            }
        }
    }
    let freckle = look(Feature::Blush(4), Some(Tint::Blush(55)), [0.16, 0.06, 0.03]);
    for (x, y) in [
        (0.038, -0.036),
        (0.047, -0.044),
        (0.054, -0.034),
        (0.062, -0.043),
        (0.071, -0.036),
        (0.021, -0.039),
        (0.012, -0.032),
    ] {
        for side in sides {
            let wobble = if side > 0.0 { 0.0 } else { 0.002 };
            add(x * side, y + wobble, oval(0.0019, 0.0017), 0.0, freckle);
        }
    }
    // 얼굴 장식
    let mark = |k, c| look(Feature::Mark(k), None, c);
    let mole = [0.03, 0.014, 0.012];
    add(0.058, -0.034, oval(0.0027, 0.0027), 3.0, mark(1, mole));
    add(0.024, -0.078, oval(0.0024, 0.0024), 3.0, mark(2, mole));
    let (tan, pad) = ([0.42, 0.22, 0.12], [0.47, 0.34, 0.24]);
    add(-0.062, -0.052, bar(0.012, 0.0065, 0.35), 3.0, mark(3, tan));
    add(-0.062, -0.052, bar(0.002, 0.0045, 0.35), 4.0, mark(3, pad));
    add(0.066, -0.045, star(0.0115), 3.0, mark(4, [0.5, 0.32, 0.03]));
    add(
        0.066,
        -0.045,
        heart(0.0095),
        3.0,
        mark(5, [0.48, 0.06, 0.12]),
    );
    for side in sides {
        for (y, half) in [(-0.040, 0.013), (-0.050, 0.010)] {
            let paint = mark(6, [0.42, 0.07, 0.06]);
            add(0.066 * side, y, bar(half, 0.0022, -0.12 * side), 3.0, paint);
        }
    }
    let scar = [0.42, 0.20, 0.17];
    add(0.058, -0.048, bar(0.015, 0.0013, 0.9), 3.0, mark(7, scar));
    for k in [-0.008, 0.0, 0.008] {
        let (x, y) = (0.058 + k * 0.62, -0.048 + k * 0.78);
        add(x, y, bar(0.0035, 0.0011, -0.67), 3.0, mark(7, scar));
    }
    add(
        0.058,
        -0.040,
        drop(0.0055),
        3.0,
        mark(8, [0.14, 0.34, 0.52]),
    );
    for k in 0..5 {
        let a = PI * 0.5 + TAU * k as f32 / 5.0;
        let (x, y) = (0.066 + a.cos() * 0.0062, -0.047 + a.sin() * 0.0062);
        let petal = mark(9, [0.52, 0.24, 0.32]);
        add(x, y, oval(0.0048, 0.0048), 3.0, petal);
    }
    let heart = mark(9, [0.52, 0.40, 0.08]);
    add(0.066, -0.047, oval(0.0032, 0.0032), 4.0, heart);
    // 수염: 머리와 같은 색
    let beard = |n| {
        let own = BAKED_HAIR;
        look(Feature::Pick(Field::Beard, n), Some(Tint::Hair), own)
    };
    for n in [1, 3] {
        for side in sides {
            add(
                0.0095 * side,
                -0.0665,
                bar(0.0085, 0.0021, -0.22 * side),
                3.0,
                beard(n),
            );
        }
    }
    for n in [2, 3] {
        add(0.0, -0.0975, oval(0.0075, 0.0046), 3.0, beard(n));
    }
    for k in 0..64 {
        // 턱을 따라 흩어진 짧은 점
        let t = (k as f32 * 0.618_034).fract() * 2.0 - 1.0;
        let u = (k as f32 * 0.569_840).fract();
        let x = t * 0.034;
        let y = -0.086 - u * 0.016 + t * t * 0.018;
        add(x, y, oval(0.0010, 0.0010), 3.0, beard(4));
    }
}
