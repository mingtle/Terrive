//! 소리 만들기 재료: 음, 크기 맞추기, 이어 붙이기.

use std::f32::consts::TAU;

use crate::{RATE, Sound};

pub fn samples(secs: f32) -> usize {
    (secs * RATE as f32) as usize
}

/// 시각(초)을 받아 값을 내는 함수로 소리를 만든다
pub fn render(secs: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    (0..samples(secs))
        .map(|i| f(i as f32 / RATE as f32))
        .collect()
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
    pack(&s)
}

/// 섞을 때 쓰는 꼴로 (16비트로 담아 메모리를 반으로 줄인다)
pub fn pack(s: &[f32]) -> Sound {
    s.iter()
        .map(|v| (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
        .collect()
}

/// 끝과 처음을 겹쳐 이음매 없이 도는 소리로 만든다 (`overlap`초만큼 짧아진다)
pub fn seamless(s: &[f32], overlap: f32) -> Sound {
    let o = samples(overlap).min(s.len() / 2);
    let n = s.len() - o;
    let mut out = s[..n].to_vec();
    for i in 0..o {
        let k = i as f32 / o as f32;
        // 서로 다른 잡음끼리라 세기(제곱)가 같게 섞는다
        out[i] = s[i] * k.sqrt() + s[n + i] * (1.0 - k).sqrt();
    }
    pack(&out)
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
        // 끝과 처음의 높이가 다른 소리도 이어진다
        let raw = render(1.0, |t| 0.8 * sine(t, 37.3) * (0.3 + 0.7 * t));
        let s = seamless(&raw, 0.2);
        let inside = s
            .windows(2)
            .map(|w| (w[1] as i32 - w[0] as i32).abs())
            .max()
            .unwrap();
        let seam = (s[0] as i32 - s[s.len() - 1] as i32).abs();
        assert!(seam <= inside * 3 / 2, "이음매 {seam} > {inside}");
    }

    #[test]
    fn finished_sounds_end_quietly() {
        let s = finish(render(0.1, |t| sine(t, 440.0)), 0.5);
        assert!(s[s.len() - 1].abs() < 40);
        assert!(
            s.iter()
                .all(|v| v.unsigned_abs() <= i16::MAX as u16 / 2 + 1)
        );
    }
}
