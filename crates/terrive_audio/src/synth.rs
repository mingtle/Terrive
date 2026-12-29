//! 소리 만들기 재료: 잡음, 거르개, 감쇠 곡선, 이어 붙이기.

use std::f32::consts::TAU;

use crate::{RATE, Sound};

/// 씨앗이 같으면 늘 같은 잡음
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9) | 1)
    }

    /// 0..1
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }

    /// -1..1
    pub fn white(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// 두 번 거르는 거르개 (낮은 소리·가운데 소리만 남기기)
#[derive(Default)]
pub struct Filter {
    low: f32,
    band: f32,
}

impl Filter {
    /// (낮은 소리, 가운데 소리, 높은 소리). `cut`: 자르는 높이(Hz), `q`: 울림 (0.5 부드럽게 ~ 10 날카롭게)
    pub fn step(&mut self, x: f32, cut: f32, q: f32) -> (f32, f32, f32) {
        let f = 2.0 * (std::f32::consts::PI * (cut / RATE as f32).min(0.16)).sin();
        let high = x - self.low - self.band / q.max(0.5);
        self.band += f * high;
        self.low += f * self.band;
        (self.low, self.band, high)
    }
}

pub fn samples(secs: f32) -> usize {
    (secs * RATE as f32) as usize
}

/// 시각(초)을 받아 값을 내는 함수로 소리를 만든다
pub fn render(secs: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    (0..samples(secs))
        .map(|i| f(i as f32 / RATE as f32))
        .collect()
}

/// 빨리 올라와 서서히 줄어드는 크기
pub fn decay(t: f32, attack: f32, half: f32) -> f32 {
    (t / attack.max(1e-4)).min(1.0) * 0.5f32.powf(t / half)
}

pub fn sine(t: f32, hz: f32) -> f32 {
    (t * hz * TAU).sin()
}

/// 가장 큰 값을 `peak`로 맞추고, 끝을 부드럽게 닫는다
pub fn finish(mut s: Vec<f32>, peak: f32) -> Sound {
    normalize(&mut s, peak);
    let n = s.len();
    let tail = samples(0.004).min(n);
    for (k, v) in s[n - tail..].iter_mut().enumerate() {
        *v *= 1.0 - (k + 1) as f32 / tail as f32;
    }
    s.into()
}

/// 끝과 처음을 겹쳐 이음매 없이 도는 소리로 만든다 (`overlap`초만큼 짧아진다)
pub fn seamless(s: Vec<f32>, overlap: f32, peak: f32) -> Sound {
    let o = samples(overlap).min(s.len() / 2);
    let n = s.len() - o;
    let mut out = s[..n].to_vec();
    for i in 0..o {
        let k = i as f32 / o as f32;
        // 서로 다른 잡음끼리라 세기(제곱)가 같게 섞는다
        out[i] = s[i] * k.sqrt() + s[n + i] * (1.0 - k).sqrt();
    }
    normalize(&mut out, peak);
    out.into()
}

fn normalize(s: &mut [f32], peak: f32) {
    let top = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if top > 1e-6 {
        for v in s {
            *v *= peak / top;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_have_no_seam() {
        let mut n = Noise::new(3);
        let mut f = Filter::default();
        let raw = render(1.0, |_| f.step(n.white(), 300.0, 0.7).0);
        let s = seamless(raw, 0.2, 0.8);
        let inside = s
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        let seam = (s[0] - s[s.len() - 1]).abs();
        assert!(seam <= inside * 1.5, "이음매 {seam} > {inside}");
        assert!(s.iter().all(|v| v.is_finite() && v.abs() <= 0.801));
    }

    #[test]
    fn finished_sounds_end_quietly() {
        let s = finish(render(0.1, |t| sine(t, 440.0)), 0.5);
        assert!(s[s.len() - 1].abs() < 1e-3);
    }
}
