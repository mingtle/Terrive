//! 늘어지는 옷자락(치마·코트·망토·앞치마)과 꼬리.
//!
//! 허리 둘레를 열두 줄로 나누고 줄마다 허벅지·무릎·끝 세 점을 둔다. 점은 제 모양으로 돌아가려 하면서
//! 중력에 처지고, 움직이면 뒤처지고 바람을 받고, 두 다리·바닥·의자에 닿으면 밀려난다. 줄마다 뼈 셋이
//! 그 점들을 따라가고, 옷의 정점은 가까운 두 줄을 섞어 따른다 (`hang`).
//!
//! 셈은 캐릭터를 따라다니는 좌표에서 한다: 순간이동해도 옷이 튀지 않는다.

use std::f32::consts::{PI, TAU};

use terrive_math::{Mat4, Vec3};
use terrive_render::{MeshData, SkinWeights};
use terrive_shared::avatar::{Avatar, Field};
use terrive_shared::map::SEAT_HEIGHT;

use crate::face::smooth;
use crate::skeleton::{BONE_COUNT, Blend, Bone};

pub const PANELS: usize = 12;
/// 줄마다 이어진 마디 (짧은 옷은 둘만 쓴다)
const JOINTS: usize = 3;
pub const CLOTH_BONES: usize = PANELS * JOINTS;
/// 팔레트 안의 첫 자리 (관절 도우미 뼈 다음)
const FIRST: usize = crate::bend::FIRST + crate::bend::HELPER_COUNT;

/// 여자 모델에서 허리와 접히는 곳의 높이, 그 둘레 (x, z 반지름)
const WAIST: (f32, f32, f32) = (0.87, 0.122, 0.106);
const FOLD: (f32, f32, f32) = (0.665, 0.172, 0.165);
/// 둘째로 접히는 곳 (무릎)
const KNEE: f32 = 0.46;

fn joint(panel: usize, level: usize) -> u8 {
    (FIRST + (panel % PANELS) * JOINTS + level) as u8
}

fn around(panel: usize, (y, rx, rz): (f32, f32, f32)) -> Vec3 {
    let a = panel as f32 / PANELS as f32 * TAU;
    Vec3::new(a.sin() * rx, y, a.cos() * rz)
}

/// 자락의 끝 높이에서 둘레 (치마가 퍼지는 기울기를 잇는다)
fn hem_ring(y: f32) -> (f32, f32, f32) {
    let t = ((FOLD.0 - y) / 0.225).max(0.1);
    (y, FOLD.1 + 0.03 * t, FOLD.2 + 0.03 * t)
}

/// 늘어지는 정점이 따르는 뼈. `top`: 이 뼈가 허리 위를 잡고 있다 (치마는 엉덩이, 망토는 가슴)
fn weights(p: Vec3, k: f32, top: Bone, from: f32, to: f32) -> SkinWeights {
    let p = p * (1.0 / k);
    let a = p.x.atan2(p.z).rem_euclid(TAU) / TAU * PANELS as f32;
    let (i, f) = (a.floor() as usize, a.fract());
    let hang = smooth(from, to, p.y);
    // 높이로는 이웃한 두 마디만 섞인다 (무게는 정점마다 넷까지)
    let mid = smooth(FOLD.0 + 0.05, FOLD.0 - 0.05, p.y);
    let low = smooth(KNEE + 0.05, KNEE - 0.05, p.y);
    let mut pairs = vec![(top.index() as u8, 1.0 - hang)];
    for (level, w) in [1.0 - mid, mid * (1.0 - low), low].into_iter().enumerate() {
        pairs.push((joint(i, level), hang * w * (1.0 - f)));
        pairs.push((joint(i + 1, level), hang * w * f));
    }
    SkinWeights::from_pairs(&pairs)
}

/// 옷자락의 정점을 줄에 매단다. `k`: 여자 모델에 견준 몸 크기, `cape`: 어깨에서부터 늘어진다
pub fn hang(mesh: MeshData, k: f32, cape: bool) -> MeshData {
    let skin = mesh
        .positions()
        .iter()
        .map(|p| {
            if cape {
                weights(*p, k, Bone::Chest, 1.03, 0.80)
            } else {
                weights(*p, k, Bone::Hips, 0.90, 0.80)
            }
        })
        .collect();
    mesh.with_skin(skin).expect("정점 수")
}

/// 이 차림에서 가장 긴 자락의 끝 높이 (여자 모델 기준). 늘어진 것이 없으면 None
pub fn hem_of(a: &Avatar) -> Option<f32> {
    let name = |f: Field| {
        a.choices(f)
            .get(a.get(f) as usize)
            .map_or("", |(_, n, _)| *n)
    };
    let bottom = match name(Field::BottomLength) {
        "skirt0" => Some(0.52),
        "skirt1" => Some(0.40),
        "skirt2" => Some(0.26),
        "skirt3" => Some(0.10),
        _ => None,
    };
    let outer = match name(Field::Outer) {
        "coat" => Some(0.45),
        "cape" => Some(0.60),
        "apron" => Some(0.55),
        _ => None,
    };
    match (bottom, outer) {
        (Some(a), Some(b)) => Some(f32::min(a, b)),
        (a, b) => a.or(b),
    }
}

/// 이번 프레임의 몸
pub struct Wearer<'a> {
    /// 캐릭터 자리에서 본 뼈 변환 (체형까지 넣은 것)
    pub bones: &'a [Mat4; BONE_COUNT],
    /// 모델의 관절 자리
    pub rest: &'a [Vec3; BONE_COUNT],
    /// 여자 모델에 견준 몸 크기, 살집
    pub size: f32,
    pub girth: f32,
    pub hem: f32,
    /// 의자에 앉은 정도
    pub sit: f32,
    /// 앉아서 (의자든 바닥이든) 가만히 있는 정도: 자락이 다리에 얹힌 채로 있다
    pub calm: f32,
    /// 캐릭터가 보는 쪽 기준 속도 (m/s), 도는 빠르기 (rad/s)
    pub velocity: Vec3,
    pub turn: f32,
    pub time: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cloth {
    at: [[Vec3; JOINTS]; PANELS],
    speed: [[Vec3; JOINTS]; PANELS],
    legs: [Vec3; LEG_POINTS],
    velocity: Vec3,
    pub ready: bool,
}

/// 마디마다 자락이 안으로 들어올 수 있는 데까지 (제 모양의 몇 배 거리)
const INWARD: [f32; JOINTS] = [0.85, 0.72, 0.65];

/// 엉덩이에 고정된 모양: 자락이 매달린 점들과, 제 모양일 때의 자리
struct Shape {
    /// 쓰는 마디 수
    levels: usize,
    frame: Mat4,
    waist: [Vec3; PANELS],
    rest: [[Vec3; JOINTS]; PANELS],
    goal: [[Vec3; JOINTS]; PANELS],
    /// 엉덩이가 서 있는 정도 (엎드리면 0)
    upright: f32,
}

fn direction(m: &Mat4, axis: usize) -> Vec3 {
    let c = m.cols[axis];
    Vec3::new(c[0], c[1], c[2]).normalize()
}

impl Shape {
    fn of(w: &Wearer) -> Shape {
        // 치마 뼈는 엉덩이를 그대로 따른다 (체형의 허리·다리 길이가 들어 있다)
        let frame = w.bones[Bone::Skirt.index()];
        let k = w.size;
        let at = |p: Vec3| frame.transform_point(p * k);
        let knee = hem_ring(if w.hem < KNEE - 0.03 { KNEE } else { w.hem });
        let hem = hem_ring(w.hem);
        let center = at(Vec3::Y * WAIST.0);
        let up = direction(&frame, 1);
        let upright = up.y.clamp(0.0, 1.0);
        // 엉덩이가 기울어도 자락은 아래로 늘어진다: 기운 것을 되돌린 모양과 섞는다
        let ahead = direction(&frame, 2);
        let yaw = ahead.x.atan2(ahead.z);
        let hips = crate::moves::turned_back(&w.bones[Bone::Hips.index()]);
        let hips = {
            // 뼈에 든 배율을 빼고 회전만
            let mut m = Mat4::IDENTITY;
            for c in 0..3 {
                let r = Vec3::new(hips.cols[0][c], hips.cols[1][c], hips.cols[2][c]).normalize();
                (m.cols[0][c], m.cols[1][c], m.cols[2][c]) = (r.x, r.y, r.z);
            }
            m
        };
        let level = Mat4::from_rotation_y(yaw) * hips;
        let levels = if w.hem < KNEE - 0.03 { 3 } else { 2 };
        let mut out = Shape {
            levels,
            frame,
            waist: [Vec3::ZERO; PANELS],
            rest: [[Vec3::ZERO; JOINTS]; PANELS],
            goal: [[Vec3::ZERO; JOINTS]; PANELS],
            upright,
        };
        for i in 0..PANELS {
            out.waist[i] = at(around(i, WAIST));
            for (j, ring) in [FOLD, knee, hem].into_iter().enumerate() {
                let p = at(around(i, ring));
                out.rest[i][j] = p;
                let hung = center + level.transform_point(p - center);
                let goal = p.lerp(hung, 0.75 * upright);
                let own = around(i, ring) * k;
                let a = i as f32 / PANELS as f32 * TAU;
                // 들린 다리 쪽 자락은 그 다리 위에 얹혀 함께 간다 (앞으로 들면 앞자락, 뒤로 뻗으면 뒷자락)
                let (mut sum, mut total) = (Vec3::ZERO, 0.0);
                for (thigh, shin, sign) in [
                    (Bone::ThighL, Bone::ShinL, 1.0),
                    (Bone::ThighR, Bone::ShinR, -1.0),
                ] {
                    let t = &w.bones[thigh.index()];
                    let ahead_by = -hips.transform_point(direction(t, 1)).z;
                    let share = smooth(-0.45, 0.45, a.sin() * sign)
                        * smooth(-0.65, 0.05, a.cos() * ahead_by.signum())
                        * smooth(0.0, 0.25, ahead_by.abs());
                    let knee = w.rest[shin.index()].y;
                    let below = smooth(knee + 0.03 * k, knee - 0.06 * k, own.y);
                    // 든 허벅지 위에서는 허리에서 남은 길이만큼 무릎 쪽으로 펴지고 다리에 얹힌다
                    let up = ahead_by.max(0.0);
                    let mut own = own;
                    if a.cos() > 0.0 {
                        own.y -= 0.06 * k * up;
                        own.z += (own.z.min(0.105 * k) - own.z) * up;
                    }
                    let on = t
                        .transform_point(own)
                        .lerp(w.bones[shin.index()].transform_point(own), below);
                    sum += on * share;
                    total += share;
                }
                let mut goal = goal * (1.0 - total).max(0.0) + sum;
                rest_on(&mut goal, w);
                out.goal[i][j] = goal;
            }
        }
        out
    }
}

/// 바닥과 의자 위로 올린다
fn rest_on(p: &mut Vec3, w: &Wearer) {
    p.y = p.y.max(0.012);
    if w.sit > 0.3 {
        // 엉덩이 뒤는 의자 등받이, 아래는 앉는 판
        if p.z < 0.12 {
            p.y = p.y.max(SEAT_HEIGHT * w.sit + 0.012);
        }
        p.z = p.z.max(-0.2);
    }
}

/// 점이 다리(캡슐) 속에 있으면 `n` 쪽으로 겉에 닿을 때까지 밀어낸다
fn out_of_leg(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32, n: impl Fn() -> Vec3) -> Option<Vec3> {
    let ab = b - a;
    let deep = |p: Vec3| {
        let t = ((p - a).dot(ab) / ab.dot(ab).max(1e-6)).clamp(0.0, 1.0);
        ra + (rb - ra) * t - (p - a - ab * t).length()
    };
    if deep(p) <= 0.0 {
        return None;
    }
    let n = n();
    let mut far = 0.0;
    for _ in 0..8 {
        let d = deep(p + n * far);
        if d < 0.001 {
            break;
        }
        far += d + 0.001;
    }
    Some(n * far.min(0.3))
}

/// `a` 쪽에 늘어진 천의 한 점을 두 다리 밖으로 옮길 거리
fn push_off(
    p: Vec3,
    a: f32,
    w: &Wearer,
    leg: &[Vec3; LEG_POINTS],
    (hip, knee, ankle): (f32, f32, f32),
) -> Vec3 {
    // 이 줄이 있는 쪽: 다리가 돌면 함께 돈다 (든 허벅지의 앞은 위쪽이다)
    let outward = |b: Bone| {
        let c = &w.bones[b.index()].cols;
        Vec3::new(
            c[0][0] * a.sin() + c[2][0] * a.cos(),
            c[0][1] * a.sin() + c[2][1] * a.cos(),
            c[0][2] * a.sin() + c[2][2] * a.cos(),
        )
        .normalize()
    };
    let (left, right) = (Bone::ThighL, Bone::ThighR);
    let mut push = Vec3::ZERO;
    for (a, b, ra, rb, n) in [
        (0, 1, hip, knee, left),
        (1, 2, knee, ankle, left),
        (3, 4, hip, knee, right),
        (4, 5, knee, ankle, right),
        // 신발: 긴 자락은 뒤로 찬 발에도 걸린다
        (2, 6, ankle, ankle, left),
        (5, 7, ankle, ankle, right),
    ] {
        if let Some(d) = out_of_leg(p + push, leg[a], leg[b], ra, rb, || outward(n)) {
            push += d;
        }
    }
    // 앉은 모양은 이미 다리 겉에 맞춰 있다
    push * (1.0 - w.calm)
}

impl Cloth {
    /// 자리를 새로 잡아 가라앉힌다 (처음 나타날 때)
    pub fn settle(w: &Wearer) -> Cloth {
        let shape = Shape::of(w);
        let mut c = Cloth {
            at: shape.goal,
            legs: legs_of(w),
            velocity: w.velocity,
            ready: true,
            ..Default::default()
        };
        for _ in 0..24 {
            c.advance(w, 1.0 / 60.0);
        }
        c
    }

    pub fn step(&mut self, w: &Wearer, dt: f32) {
        if !self.ready || dt > 0.2 {
            *self = Self::settle(w);
        } else if dt > 0.0 {
            self.advance(w, dt);
        }
    }

    fn advance(&mut self, w: &Wearer, dt: f32) {
        let s = Shape::of(w);
        let legs = legs_of(w);
        let was = self.legs;
        let n = (dt * 110.0).ceil().clamp(1.0, 16.0) as usize;
        let h = dt / n as f32;
        // 빨라지고 느려질 때 뒤처지는 힘
        let mut lag = (w.velocity - self.velocity) * (-0.45 / dt);
        if lag.length() > 22.0 {
            lag = lag.normalize() * 22.0;
        }
        self.velocity = w.velocity;
        let v = w.velocity;
        let drag = Vec3::new(-v.x * v.x.abs() * 0.06, -v.y * 0.9, -v.z * v.z.abs() * 0.06);
        let fast = (v.length() / 9.0).min(1.0);
        let stiff = 8.0 + 62.0 * s.upright + 240.0 * w.calm;
        let fall = 1.0 + 9.0 * (1.0 - s.upright) * (1.0 - w.calm);
        let damp = 6.5 + 14.0 * w.calm;
        let k = w.size;
        let thick = 0.012 * k;
        let g = w.girth * k;
        // 허벅지 위쪽은 골반에 묻혀 있다: 굵게 잡으면 서 있기만 해도 치마 옆이 불룩해진다
        let (hip, knee, ankle) = (0.072 * g + thick, 0.075 * g + thick, 0.042 * g + thick);
        for step in 1..=n {
            let part = step as f32 / n as f32;
            let leg: [Vec3; LEG_POINTS] = std::array::from_fn(|i| was[i].lerp(legs[i], part));
            let before = self.at;
            for i in 0..PANELS {
                let a = i as f32 / PANELS as f32 * TAU;
                let side = Vec3::new(a.sin(), 0.0, a.cos());
                let along = Vec3::new(a.cos(), 0.0, -a.sin());
                for j in 0..s.levels {
                    let loose = [0.5, 0.85, 1.0][j];
                    let wave = (w.time * (7.0 + fast * 9.0) + a * 2.0 - j as f32 * 1.1).sin();
                    let wind = side * (wave * (0.25 + 4.5 * fast * fast));
                    let spin = side * (w.turn * w.turn * 0.12).min(9.0) - along * (w.turn * 0.9);
                    let pull = (s.goal[i][j] - self.at[i][j]) * stiff;
                    let force = pull + (lag + drag + wind + spin) * loose - Vec3::Y * fall;
                    let mut u = (self.speed[i][j] + force * h) * (-damp * h).exp();
                    let most = 6.0;
                    if u.length() > most {
                        u = u.normalize() * most;
                    }
                    self.at[i][j] += u * h;
                }
            }
            for _ in 0..3 {
                self.hold(&s, w, &leg, (hip, knee, ankle));
            }
            self.clear_between(&s, w, &leg, (hip, knee, ankle));
            for i in 0..PANELS {
                for j in 0..s.levels {
                    self.speed[i][j] = (self.at[i][j] - before[i][j]) * (1.0 / h);
                }
            }
        }
        self.legs = legs;
    }

    /// 지켜야 할 것: 천은 늘어나지 않고, 다리·바닥·의자를 뚫지 않는다
    fn hold(
        &mut self,
        s: &Shape,
        w: &Wearer,
        leg: &[Vec3; LEG_POINTS],
        (hip, knee, ankle): (f32, f32, f32),
    ) {
        for i in 0..PANELS {
            let a = i as f32 / PANELS as f32 * TAU;
            let top = s.waist[i];
            let collide = |p: Vec3| push_off(p, a, w, leg, (hip, knee, ankle));
            let mut p = self.at[i];
            // 점과 점 사이도 본다 (무릎이 그 사이로 빠져나오지 않게)
            p[0] += collide(top.lerp(p[0], 0.65)) * 1.3;
            for j in 1..s.levels {
                for t in [0.33, 0.67] {
                    let d = collide(p[j - 1].lerp(p[j], t));
                    p[j - 1] += d * (1.0 - t) * 1.4;
                    p[j] += d * t * 1.4;
                }
            }
            // 길이: 조금은 늘어나고 (무릎·발이 밀 때), 앉아서 접힌 곳은 접힌 채로 둔다
            let long = |a: Vec3, b: Vec3, rest: f32, folded: f32| {
                let d = b - a;
                let n = d.length().max(1e-4);
                let to = if n > rest * 1.15 {
                    rest * 1.15
                } else if n < folded {
                    n + (folded - n) * 0.25
                } else {
                    n
                };
                a + d * (to / n)
            };
            let span = |a: Vec3, b: Vec3| (b - a).length();
            let (mut a, mut rest, mut goal) = (top, top, top);
            for j in 0..s.levels {
                p[j] += collide(p[j]);
                rest_on(&mut p[j], w);
                let r = span(rest, s.rest[i][j]);
                p[j] = long(a, p[j], r, r.min(span(goal, s.goal[i][j])));
                (a, rest, goal) = (p[j], s.rest[i][j], s.goal[i][j]);
            }
            self.at[i] = p;
        }
        // 옆 줄과도 천으로 이어져 있다
        for j in 0..s.levels {
            for i in 0..PANELS {
                let o = (i + 1) % PANELS;
                let rest = (s.rest[i][j] - s.rest[o][j])
                    .length()
                    .max((s.goal[i][j] - s.goal[o][j]).length())
                    * 1.12;
                let d = self.at[o][j] - self.at[i][j];
                let n = d.length();
                if n > rest {
                    let fix = d * ((n - rest) / n * 0.5);
                    self.at[i][j] += fix;
                    self.at[o][j] -= fix;
                }
            }
        }
        self.keep_side(s, w);
    }

    /// 옆 줄과의 사이도 천이다: 종아리가 줄 사이로 빠져나오지 않게 두 줄을 함께 민다
    fn clear_between(
        &mut self,
        s: &Shape,
        w: &Wearer,
        leg: &[Vec3; LEG_POINTS],
        (hip, knee, ankle): (f32, f32, f32),
    ) {
        // 치마 뼈는 휘지 않는 마디라서, 마디 사이 천은 종아리에서 조금 더 떨어져 있어야 한다
        let thick = (hip, knee + 0.006 * w.size, ankle + 0.012 * w.size);
        if w.calm > 0.99 {
            return;
        }
        // 한 줄을 밀면 옆 칸이 따라 움직이므로 두 번 돈다
        for i in (0..PANELS).chain(0..PANELS) {
            let o = (i + 1) % PANELS;
            for j in 1..s.levels {
                // 다리에서 먼 칸은 볼 것도 없다
                let c = [(i, j - 1), (i, j), (o, j - 1), (o, j)].map(|(i, j)| self.at[i][j]);
                let mid = (c[0] + c[1] + c[2] + c[3]) * 0.25;
                let wide = c.iter().fold(0.0f32, |m, p| m.max((*p - mid).length()));
                if LEG_PARTS.iter().all(|&(a, b)| {
                    let (a, ab) = (leg[a], leg[b] - leg[a]);
                    let t = ((mid - a).dot(ab) / ab.dot(ab).max(1e-6)).clamp(0.0, 1.0);
                    (mid - a - ab * t).length() > wide + thick.0.max(thick.1)
                }) {
                    continue;
                }
                for t in [0.25, 0.5, 0.75, 1.0] {
                    for u in [0.0, 0.25, 0.5, 0.75] {
                        let a = (i as f32 + u) / PANELS as f32 * TAU;
                        let on = |c: &Self, i: usize| c.at[i][j - 1].lerp(c.at[i][j], t);
                        let d = push_off(on(self, i).lerp(on(self, o), u), a, w, leg, thick);
                        if d == Vec3::ZERO {
                            continue;
                        }
                        for (i, u) in [(i, 1.0 - u), (o, u)] {
                            self.at[i][j - 1] += d * ((1.0 - t) * u * 1.4);
                            self.at[i][j] += d * (t * u * 1.4);
                        }
                    }
                }
            }
        }
    }

    /// 자락은 제 쪽에 머물며 아래로 늘어진다: 뛸 때 안으로 쏠려 반대쪽까지 넘어가면 치마가 꼬이고,
    /// 바람에 뒤집혀 올라가면 다시 내려오지 못한다
    fn keep_side(&mut self, s: &Shape, w: &Wearer) {
        let firm = s.upright * (1.0 - w.calm) * 0.6;
        for j in 0..s.levels {
            let mid =
                (0..PANELS).fold(Vec3::ZERO, |sum, i| sum + s.goal[i][j]) * (1.0 / PANELS as f32);
            for i in 0..PANELS {
                let mut out = s.goal[i][j] - mid;
                out.y = 0.0;
                let far = out.length();
                if far > 1e-3 {
                    let out = out * (1.0 / far);
                    let short = far * INWARD[j] - (self.at[i][j] - mid).dot(out);
                    self.at[i][j] += out * (short.max(0.0) * firm);
                }
                let (above, goal) = if j == 0 {
                    (s.waist[i], s.waist[i])
                } else {
                    (self.at[i][j - 1], s.goal[i][j - 1])
                };
                let lowest = above.y - (goal.y - s.goal[i][j].y) * 0.7;
                self.at[i][j].y -= (self.at[i][j].y - lowest).max(0.0) * firm;
            }
        }
    }

    /// 줄마다 뼈들의 변환 (캐릭터 자리에서). `base`: 캐릭터를 세상에 놓는 변환
    pub fn bones(&self, w: &Wearer, base: Mat4) -> [Mat4; CLOTH_BONES] {
        let s = Shape::of(w);
        if !self.ready {
            return [base * s.frame; CLOTH_BONES];
        }
        let mut out = [Mat4::IDENTITY; CLOTH_BONES];
        let turned = |a0: Vec3, b0: Vec3, t0: Vec3, a: Vec3, b: Vec3, t: Vec3| {
            // 옛 마디(a0→b0)를 새 마디(a→b)로 옮긴다. 옆 방향은 이웃 줄에서
            let frame = |a: Vec3, b: Vec3, t: Vec3| {
                let e1 = (b - a).normalize();
                let e2 = (t - e1 * t.dot(e1)).normalize();
                let e3 = e1.cross(e2);
                (e1, e2, e3)
            };
            let (p, q) = (frame(a0, b0, t0), frame(a, b, t));
            let k = ((b - a).length() / (b0 - a0).length().max(1e-4)).clamp(0.2, 1.3);
            let mut from = Mat4::IDENTITY;
            let mut to = Mat4::IDENTITY;
            for (i, (x, y)) in [(p.0, q.0), (p.1, q.1), (p.2, q.2)].into_iter().enumerate() {
                let y = if i == 0 { y * k } else { y };
                (from.cols[0][i], from.cols[1][i], from.cols[2][i]) = (x.x, x.y, x.z);
                to.cols[i] = [y.x, y.y, y.z, 0.0];
            }
            Mat4::from_translation(a) * to * from * Mat4::from_translation(-a0)
        };
        for i in 0..PANELS {
            let (l, r) = ((i + PANELS - 1) % PANELS, (i + 1) % PANELS);
            let (mut a0, mut a) = (s.waist[i], s.waist[i]);
            for j in 0..s.levels {
                let (b0, b) = (s.rest[i][j], self.at[i][j]);
                let t0 = s.rest[r][j] - s.rest[l][j];
                let t = self.at[r][j] - self.at[l][j];
                out[i * JOINTS + j] = base * turned(a0, b0, t0, a, b, t) * s.frame;
                (a0, a) = (b0, b);
            }
            for j in s.levels..JOINTS {
                out[i * JOINTS + j] = out[i * JOINTS + s.levels - 1];
            }
        }
        out
    }
}

const LEG_POINTS: usize = 8;
/// 다리의 토막들 (`legs_of`의 차례)
const LEG_PARTS: [(usize, usize); 6] = [(0, 1), (1, 2), (3, 4), (4, 5), (2, 6), (5, 7)];

/// 두 다리의 관절 (왼쪽 엉덩이·무릎·발목, 오른쪽)과 두 발끝
fn legs_of(w: &Wearer) -> [Vec3; LEG_POINTS] {
    let toe = Vec3::new(0.0, -0.045, 0.085) * w.size;
    [
        (Bone::ThighL, Vec3::ZERO),
        (Bone::ShinL, Vec3::ZERO),
        (Bone::FootL, Vec3::ZERO),
        (Bone::ThighR, Vec3::ZERO),
        (Bone::ShinR, Vec3::ZERO),
        (Bone::FootR, Vec3::ZERO),
        (Bone::FootL, toe),
        (Bone::FootR, toe),
    ]
    .map(|(b, more)| w.bones[b.index()].transform_point(w.rest[b.index()] + more))
}

/// 꼬리: 엉덩이 뒤에서 몸을 늦게 따라오는 두 마디 (위로 +, 왼쪽으로 +)
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TailSwing {
    pub root: [f32; 2],
    pub tip: [f32; 2],
    speed: [f32; 4],
}

impl TailSwing {
    pub fn step(&mut self, b: &Blend, speed: f32, vertical: f32, turn: f32, time: f32, dt: f32) {
        let run = (speed / 9.0).min(1.0);
        let calm = 1.0 - run * 0.7;
        // 앉으면 옆으로 돌려 놓고, 엎드리면 등 뒤로 살랑인다
        let aside = b.sit * 1.15 + b.ground * 0.95;
        let up = 0.05 + run * 0.32 + b.sit * 0.42 + b.ground * 0.34 + b.crouch * 0.12
            - b.air * (vertical * 0.05).clamp(-0.35, 0.35)
            + (time * 1.1).sin() * 0.07 * calm
            + (time * (6.0 + run * 8.0)).sin() * 0.05 * run;
        let side = aside + (time * 1.7).sin() * 0.26 * calm * (1.0 - aside * 0.6)
            - (turn * 0.16).clamp(-0.7, 0.7);
        let goal = [up, side];
        let n = (dt * 120.0).ceil().clamp(1.0, 6.0);
        let h = dt.min(0.05) / n;
        for _ in 0..n as usize {
            for i in 0..2 {
                self.speed[i] += (90.0 * (goal[i] - self.root[i]) - 11.0 * self.speed[i]) * h;
                self.root[i] += self.speed[i] * h;
                // 끝은 뿌리를 한 박자 늦게 따라가 휜다
                let late = [
                    -self.speed[0] * 0.1 - run * 0.25,
                    -self.speed[1] * 0.12 + (time * 1.7 - 0.9).sin() * 0.25 * calm + aside * 0.4,
                ];
                self.speed[i + 2] += (60.0 * (late[i] - self.tip[i]) - 8.0 * self.speed[i + 2]) * h;
                self.tip[i] = (self.tip[i] + self.speed[i + 2] * h).clamp(-1.0, 1.0);
            }
        }
    }

    /// 뿌리와 끝 뼈의 변환 (엉덩이 뼈 `hips`에 붙어, 엉덩이가 숙여도 뒤로 늘어진다)
    pub fn bones(&self, hips: Mat4, root: Vec3, tip: Vec3) -> [Mat4; 2] {
        let about = |p: Vec3, m: Mat4| Mat4::from_translation(p) * m * Mat4::from_translation(-p);
        let up = direction(&hips, 1);
        let ahead = direction(&hips, 2);
        // 앞으로 숙인 각도 (엎드리면 90도): 그만큼 거의 되돌린다
        let pitch = (-ahead.y).atan2(up.y).clamp(-PI, PI);
        let turn = |a: [f32; 2]| Mat4::from_rotation_y(-a[1]) * Mat4::from_rotation_x(a[0]);
        let base = hips * about(root, Mat4::from_rotation_x(-pitch * 0.85) * turn(self.root));
        [base, base * about(tip, turn(self.tip))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::default_pivots;

    fn pivots() -> [Vec3; BONE_COUNT] {
        let mut p = default_pivots();
        for (b, x, y) in [
            (Bone::Hips, 0.0, 0.76),
            (Bone::Skirt, 0.0, 0.88),
            (Bone::ThighL, 0.074, 0.72),
            (Bone::ThighR, -0.074, 0.72),
            (Bone::ShinL, 0.062, 0.449),
            (Bone::ShinR, -0.062, 0.449),
            (Bone::FootL, 0.052, 0.073),
            (Bone::FootR, -0.052, 0.073),
        ] {
            p[b.index()] = Vec3::new(x, y, 0.0);
        }
        p
    }

    fn worn<'a>(bones: &'a [Mat4; BONE_COUNT], rest: &'a [Vec3; BONE_COUNT]) -> Wearer<'a> {
        Wearer {
            bones,
            rest,
            size: 1.0,
            girth: 1.0,
            hem: 0.45,
            sit: 0.0,
            calm: 0.0,
            velocity: Vec3::ZERO,
            turn: 0.0,
            time: 0.0,
        }
    }

    /// 허벅지를 들면 앞자락이 그 위로 올라가고, 다리가 천을 뚫지 않는다
    #[test]
    fn raised_thigh_lifts_the_front() {
        let rest = pivots();
        let still = [Mat4::IDENTITY; BONE_COUNT];
        let calm = Cloth::settle(&worn(&still, &rest));
        let mut pose = crate::skeleton::BodyPose::default();
        let mut c = calm;
        for i in 0..60 {
            pose.rot[Bone::ThighL.index()].x = -1.3 * (i as f32 / 30.0).min(1.0);
            pose.rot[Bone::ShinL.index()].x = 1.3 * (i as f32 / 30.0).min(1.0);
            let bones = pose.part_matrices_with(Mat4::IDENTITY, &rest);
            c.step(&worn(&bones, &rest), 1.0 / 60.0);
        }
        // 왼쪽 앞 줄 (30도)
        assert!(
            c.at[1][0].y > calm.at[1][0].y + 0.04,
            "{:?} {:?}",
            c.at[1],
            calm.at[1]
        );
        assert!(c.at[1][1].z > calm.at[1][1].z + 0.05);
        let bones = pose.part_matrices_with(Mat4::IDENTITY, &rest);
        let leg = legs_of(&worn(&bones, &rest));
        for p in c.at {
            for q in &p[..2] {
                let q = *q;
                assert!(
                    out_of_leg(q, leg[0], leg[1], 0.06, 0.045, || Vec3::Z).is_none(),
                    "{q:?}"
                );
            }
        }
    }

    /// 달리다 뒤집히거나 꼬인 자락도 곧 제 쪽에서 아래로 늘어진다
    #[test]
    fn a_flipped_skirt_falls_back() {
        let rest = pivots();
        let still = [Mat4::IDENTITY; BONE_COUNT];
        let calm = Cloth::settle(&worn(&still, &rest));
        let mut c = calm;
        for p in c.at.iter_mut() {
            for q in p.iter_mut() {
                *q = Vec3::new(-q.x, 1.0, -q.z);
            }
        }
        let mut w = worn(&still, &rest);
        w.velocity = Vec3::new(0.0, 0.0, 9.0);
        for _ in 0..40 {
            c.step(&w, 1.0 / 60.0);
        }
        for (p, q) in c.at.iter().zip(&calm.at) {
            assert!(p[1].x * q[1].x + p[1].z * q[1].z > 0.0, "{p:?} {q:?}");
            assert!(p[1].y < 0.65, "{p:?}");
        }
    }

    /// 급히 서거나 빙글 돌아도 천이 터지지 않고, 멈추면 가라앉는다
    #[test]
    fn stays_calm_through_rough_moves() {
        let rest = pivots();
        let still = [Mat4::IDENTITY; BONE_COUNT];
        let mut c = Cloth::settle(&worn(&still, &rest));
        let calm = c;
        for i in 0..240 {
            let mut w = worn(&still, &rest);
            w.time = i as f32 / 60.0;
            if i < 120 {
                w.velocity = Vec3::new(0.0, 0.0, if i % 40 < 20 { 9.0 } else { -5.0 });
                w.turn = if i % 30 < 15 { 14.0 } else { -14.0 };
            }
            c.step(&w, if i % 7 == 0 { 0.05 } else { 1.0 / 60.0 });
            for p in c.at {
                for q in &p[..2] {
                    assert!(
                        q.x.abs() < 0.8 && q.z.abs() < 0.8 && q.y > 0.0 && q.y < 1.4,
                        "{i}: {q:?}"
                    );
                }
            }
        }
        for i in 0..PANELS {
            assert!((c.at[i][1] - calm.at[i][1]).length() < 0.03, "{i}");
        }
    }
}
