//! 손: 손가락을 하나하나 빚는다.
//!
//! 모델에 든 손은 편 손·주먹·쥔 손뿐이라 "최고"도 "가리키기"도 주먹이 되었다. 손바닥과 마디마다
//! 막대를 놓고 부드럽게 이어 붙여, 동작에 맞는 손을 만든다. 손목 위쪽은 모델의 손과 굵기가 같아
//! 소매 속에서 그대로 이어진다.

use terrive_math::Vec3;
use terrive_render::{MeshData, SkinWeights};

use super::clay::{egg, join, sculpt, slab, stick, v3};
use super::tailor::Groups;
use super::{Feature, HandShape, Look};
use crate::face::smooth;
use crate::skeleton::Bone;

/// 여자 모델의 왼 손목과, 늘어뜨린 손이 바깥으로 기운 각도
const WRIST: Vec3 = Vec3::new(0.1685, 0.8244, 0.001);
const TILT: f32 = 0.18;

/// 손가락 하나: 뿌리의 앞뒤 자리, 길이, 마디를 굽힌 각도 셋, 벌린 각도
#[derive(Clone, Copy)]
struct Finger {
    z: f32,
    long: f32,
    curl: [f32; 3],
    spread: f32,
}

/// 손의 자리: x 손등 쪽, y 손끝 쪽, z 엄지 쪽 (손목이 원점, m)
struct Hand {
    fingers: [Finger; 4],
    thumb: [Vec3; 3],
}

/// 검지부터 새끼까지의 뿌리 자리와 길이
const ROOTS: [(f32, f32); 4] = [
    (0.0160, 0.050),
    (0.0054, 0.055),
    (-0.0054, 0.052),
    (-0.0155, 0.042),
];
const KNUCKLE: f32 = 0.064;

/// 주먹: 첫 마디는 손바닥 앞으로, 다음 마디는 되돌아와 손끝이 손바닥에 묻힌다
const CLENCHED: [f32; 3] = [1.42, 1.66, 1.25];

fn hand(shape: HandShape) -> Hand {
    let all = |curl: [f32; 3], spread: f32| {
        std::array::from_fn(|i| Finger {
            z: ROOTS[i].0,
            long: ROOTS[i].1,
            curl,
            spread: spread * (1.5 - i as f32),
        })
    };
    // 주먹 쥔 손가락 위를 가로지르는 엄지
    let across = [
        v3(-0.010, 0.030, 0.019),
        v3(-0.0235, 0.054, 0.0185),
        v3(-0.0275, 0.062, 0.000),
    ];
    match shape {
        HandShape::Palm => Hand {
            fingers: all([0.04, 0.10, 0.10], 0.125),
            thumb: [
                v3(-0.006, 0.022, 0.019),
                v3(-0.011, 0.043, 0.037),
                v3(-0.011, 0.062, 0.050),
            ],
        },
        HandShape::Flat => Hand {
            fingers: all([0.03, 0.05, 0.05], 0.0),
            thumb: [
                v3(-0.008, 0.024, 0.018),
                v3(-0.012, 0.046, 0.026),
                v3(-0.010, 0.068, 0.0265),
            ],
        },
        HandShape::Thumb => Hand {
            fingers: all(CLENCHED, 0.0),
            thumb: [
                v3(-0.007, 0.028, 0.019),
                v3(-0.010, 0.042, 0.040),
                v3(-0.008, 0.043, 0.066),
            ],
        },
        HandShape::Point => {
            let mut fingers = all(CLENCHED, 0.0);
            fingers[0].curl = [0.02, 0.05, 0.05];
            Hand {
                fingers,
                thumb: across,
            }
        }
        HandShape::Chin => {
            let mut fingers = all([1.05, 1.45, 0.9], 0.0);
            fingers[0].curl = [0.25, 0.55, 0.35];
            Hand {
                fingers,
                thumb: [
                    v3(-0.008, 0.024, 0.020),
                    v3(-0.014, 0.042, 0.038),
                    v3(-0.018, 0.058, 0.052),
                ],
            }
        }
        _ => Hand {
            fingers: all(CLENCHED, 0.0),
            thumb: across,
        },
    }
}

impl Finger {
    /// 뿌리에서 끝까지의 마디 (네 점)
    fn bones(&self) -> [Vec3; 4] {
        let mut p = v3(0.002, KNUCKLE, self.z);
        // 가운뎃손가락 뿌리가 가장 멀다
        p.y -= (self.z - 0.003).abs() * 0.22;
        let mut out = [p; 4];
        let mut angle = 0.0;
        for (i, (c, part)) in self.curl.into_iter().zip([0.46, 0.30, 0.24]).enumerate() {
            angle += c;
            let dir = v3(-angle.sin(), angle.cos(), self.spread.tan() * angle.cos());
            p += dir * (self.long * part);
            out[i + 1] = p;
        }
        out
    }
}

/// 손 전체까지의 거리
fn distance(h: &Hand, bones: &[[Vec3; 4]; 4], p: Vec3) -> f32 {
    // 손목과 아래팔 (소매 속에서 모델의 팔과 굵기가 같다)
    let t = smooth(-0.045, -0.004, p.y);
    let (rx, rz) = (0.0162 - 0.0042 * t, 0.0190 - 0.0040 * t);
    let arm = slab(p.x, p.z, rx, rz, 2.0)
        .max(-0.069 - p.y)
        .max(p.y - 0.014);
    // 손바닥: 손가락 쪽으로 넓어지고 얇아진다
    let w = smooth(0.0, 0.050, p.y);
    let palm = slab(p.x, p.z, 0.0118 - 0.0022 * w, 0.0165 + 0.0058 * w, 2.7)
        .max(0.004 - p.y)
        .max(p.y - KNUCKLE - 0.001);
    let mut d = join(arm, palm, 0.014);
    // 엄지 두덩과 새끼 쪽 두덩
    d = join(
        d,
        egg(p, v3(-0.008, 0.027, 0.011), v3(0.0085, 0.021, 0.010)),
        0.010,
    );
    d = join(
        d,
        egg(p, v3(-0.007, 0.030, -0.012), v3(0.0070, 0.022, 0.008)),
        0.010,
    );
    let mut fingers = f32::MAX;
    for b in bones {
        let r = [0.0063, 0.0058, 0.0053, 0.0045];
        let mut one = f32::MAX;
        for i in 0..3 {
            one = join(one, stick(p, b[i], b[i + 1], r[i], r[i + 1]), 0.0015);
        }
        // 손가락 사이에는 골이 남는다
        fingers = join(fingers, one, 0.0012);
    }
    d = join(d, fingers, 0.0045);
    let [a, b, c] = h.thumb;
    let thumb = join(
        stick(p, a, b, 0.0085, 0.0068),
        stick(p, b, c, 0.0068, 0.0053),
        0.002,
    );
    join(d, thumb, 0.0040)
}

/// 손 하나를 빚는다 (왼손, 여자 모델의 자리)
fn sculpted(shape: HandShape) -> super::clay::Sheet {
    let h = hand(shape);
    let bones = h.fingers.map(|f| f.bones());
    let (mut lo, mut hi) = (v3(-0.024, -0.072, -0.026), v3(0.020, 0.070, 0.026));
    for p in bones.iter().flatten().chain(&h.thumb) {
        let r = 0.012;
        lo = v3(lo.x.min(p.x - r), lo.y, lo.z.min(p.z - r));
        hi = v3(hi.x.max(p.x + r), hi.y.max(p.y + r), hi.z.max(p.z + r));
    }
    sculpt(lo, hi, 0.0021, |p| distance(&h, &bones, p)).calm(1)
}

/// 손의 자리를 모델의 자리로. `side`: 왼손 1, 오른손 -1
fn placed(p: Vec3, side: f32, k: f32) -> Vec3 {
    let (s, c) = TILT.sin_cos();
    let q = WRIST + turned(p, s, c);
    v3(q.x * side, q.y, q.z) * k
}

fn turned(p: Vec3, s: f32, c: f32) -> Vec3 {
    v3(p.x * c + p.y * s, p.x * s - p.y * c, p.z)
}

/// 빚은 손들을 모델에 더한다. `k`: 여자 모델과의 크기 비율
pub(super) fn add(groups: &mut Groups, k: f32) {
    let model = |bone: Bone| {
        groups
            .iter()
            .find(|(l, _)| l.bone == Some(bone) && l.feature == Feature::Hand(HandShape::Open))
            .map(|(l, m)| (*l, m.mean_color()))
    };
    let (Some(left), Some(right)) = (model(Bone::ForearmL), model(Bone::ForearmR)) else {
        return;
    };
    let made: Vec<(HandShape, super::clay::Sheet)> = std::thread::scope(|s| {
        let jobs = HandShape::SCULPTED.map(|h| s.spawn(move || (h, sculpted(h))));
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    });
    let (s, c) = TILT.sin_cos();
    for (shape, sheet) in made {
        for ((look, color), side, fore, hand) in [
            (&left, 1.0, Bone::ForearmL, Bone::HandL),
            (&right, -1.0, Bone::ForearmR, Bone::HandR),
        ] {
            let p = sheet.p.iter().map(|p| placed(*p, side, k)).collect();
            let n = sheet
                .n
                .iter()
                .map(|n| {
                    let n = turned(*n, s, c);
                    v3(n.x * side, n.y, n.z)
                })
                .collect();
            // 손의 자리에서 모델로 갈 때 한 번 뒤집힌다: 왼손의 면을 뒤집고 오른손은 그대로
            let idx = if side > 0.0 {
                let turn = |t: &[u32]| [t[0], t[2], t[1]];
                sheet.idx.chunks(3).flat_map(turn).collect()
            } else {
                sheet.idx.clone()
            };
            let skin = sheet
                .p
                .iter()
                .map(|p| {
                    let t = smooth(-0.026, 0.002, p.y);
                    SkinWeights {
                        joints: [fore.index() as u8, hand.index() as u8, 0, 0],
                        weights: [1.0 - t, t, 0.0, 0.0],
                    }
                })
                .collect();
            let count = sheet.p.len();
            let mesh = MeshData::from_triangles(p, Some(n), idx)
                .and_then(|m| m.with_skin(skin))
                .and_then(|m| m.with_colors(vec![*color; count]))
                .expect("정점 수");
            let look = Look {
                feature: Feature::Hand(shape),
                ..*look
            };
            groups.push((look, mesh));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 손가락이 가야 할 곳에 있다: 엄지는 위로, 검지는 앞으로 나오고 나머지는 접힌다
    #[test]
    fn fingers_go_where_they_should() {
        let reach = |shape: HandShape| {
            let s = sculpted(shape);
            assert!(s.p.len() > 1500 && s.p.len() < 9000, "{}", s.p.len());
            let most = |f: fn(&Vec3) -> f32| s.p.iter().map(f).fold(f32::MIN, f32::max);
            (most(|p| p.y), most(|p| p.z))
        };
        let (down, front) = reach(HandShape::Thumb);
        assert!(down < 0.085 && front > 0.065, "최고: {down} {front}");
        let (down, front) = reach(HandShape::Point);
        assert!(down > 0.112 && front < 0.032, "가리키기: {down} {front}");
        let (down, front) = reach(HandShape::Palm);
        assert!(down > 0.115 && front > 0.045, "편 손: {down} {front}");
    }

    /// 두 손의 면은 바깥을 본다 (뒤집히면 속이 보인다)
    #[test]
    fn both_hands_face_out() {
        let s = sculpted(HandShape::Flat);
        let (sin, cos) = TILT.sin_cos();
        for side in [1.0, -1.0] {
            let mut good = 0;
            for t in s.idx.chunks(3) {
                let t = if side > 0.0 {
                    [t[0], t[2], t[1]]
                } else {
                    [t[0], t[1], t[2]]
                };
                let [a, b, c] = t.map(|i| placed(s.p[i as usize], side, 1.0));
                let n = turned(s.n[t[0] as usize], sin, cos);
                good += ((b - a).cross(c - a).dot(v3(n.x * side, n.y, n.z)) > 0.0) as usize;
            }
            assert!(good * 3 > s.idx.len() * 95 / 100, "{side}: {good}");
        }
    }
}
