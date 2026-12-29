//! 몸 빚기: 높이마다 정한 굵기 곡선으로 어깨·가슴·허리·팔·다리의 윤곽을 만든다.
//!
//! 뼈마다 통째로 늘이면 팔다리가 대롱 같아진다. 그래서 몸통 아홉, 팔 여덟, 다리 여덟 높이의 굵기를
//! 팔레트에 실어 보내고, 셰이더(toon.wgsl의 `sculpted`)가 매끈한 곡선으로 이어 정점을 옮긴다.
//! 살과 옷이 같은 곡선을 따르므로 어떤 체형에서도 옷이 몸에 맞는다.

use terrive_math::Mat4;

/// 팔레트에서 차지하는 행렬 수 (한 줄이 숫자 넷, 행렬 하나에 네 줄)
pub const FLESH_COUNT: usize = 7;

/// (너비, 앞, 뒤) 굵기
type Ring = [f32; 3];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sculpt {
    /// 어깨 끝을 올리는 높이, 목 옆 근육이 솟는 높이 (m)
    pub slope: f32,
    pub traps: f32,
    /// 가슴·엉덩이·머리뼈에 이미 든 배율 (너비, 앞뒤)
    pub chest: (f32, f32),
    pub hips: (f32, f32),
    pub head: f32,
    /// 목에서 골반까지. 뼈의 배율까지 친 마지막 굵기
    pub torso: [Ring; 9],
    /// 어깨 끝에서 손목까지, 골반에서 발목까지. 뼈의 배율에 곱한다
    pub arms: [Ring; 8],
    pub legs: [Ring; 8],
}

impl Sculpt {
    /// 셰이더가 읽는 숫자들. `k`: 여자 모델에 견준 몸 크기
    pub fn matrices(&self, k: f32) -> [Mat4; FLESH_COUNT] {
        let mut rows = [[0.0f32; 4]; FLESH_COUNT * 4];
        rows[0] = [1.0, k, self.slope, self.traps];
        rows[1] = [self.chest.0, self.hips.0, self.chest.1, self.hips.1];
        rows[2][0] = self.head;
        let rings = self.torso.iter().chain(&self.arms).chain(&self.legs);
        for (row, r) in rows[3..].iter_mut().zip(rings) {
            row[..3].copy_from_slice(r);
        }
        std::array::from_fn(|i| Mat4 {
            cols: std::array::from_fn(|c| rows[i * 4 + c]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figure::Figure;
    use terrive_shared::avatar::{Avatar, Field, REACH, at_percent};

    /// 셰이더의 자리 번호와 같다
    #[test]
    fn shader_reads_the_right_place() {
        let shader = include_str!("../../terrive_render/src/toon.wgsl");
        let at = crate::skeleton::BONE_COUNT + crate::face::EXTRA_COUNT;
        assert!(shader.contains(&format!("BODY_AT: u32 = {at}u;")));
        assert_eq!(3 + 9 + 8 + 8, FLESH_COUNT * 4);
    }

    /// 어떤 체형에 어떤 막대를 끝까지 밀어도 굵기가 말이 되고 이웃한 높이와 이어진다
    #[test]
    fn every_body_stays_in_one_piece() {
        let slides: Vec<Field> = Field::ALL.into_iter().filter(|f| f.slides()).collect();
        for body in 0..2 {
            for figure in 0..Avatar::default().count(Field::Figure) {
                let base = Avatar::default()
                    .with(Field::Body, body)
                    .with(Field::Figure, figure);
                let mut all = vec![base];
                for p in [-REACH, REACH] {
                    all.extend(slides.iter().map(|f| base.with(*f, at_percent(p))));
                    all.push(slides.iter().fold(base, |a, f| a.with(*f, at_percent(p))));
                }
                for a in all {
                    let s = Figure::of(&a).sculpt;
                    for list in [&s.torso[..], &s.arms, &s.legs] {
                        for r in list.iter().flatten() {
                            assert!((0.45..2.6).contains(r), "{a:?} {r}");
                        }
                        for (n, w) in list.windows(2).enumerate() {
                            let jump = w[0][0] / w[1][0];
                            // 목과 어깨 사이는 원래 크게 달라진다
                            let most = if n == 0 { 2.0 } else { 1.7 };
                            assert!((1.0 / most..most).contains(&jump), "{a:?} {n} {jump}");
                        }
                    }
                }
            }
        }
    }
}
