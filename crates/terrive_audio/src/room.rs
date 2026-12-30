//! 방 울림: 벽에서 되돌아온 소리. 빗살 거르개 넷을 더하고 두 번 흩뜨린다 (슈뢰더 방식).

use crate::RATE;

/// 되돌아오는 데 걸리는 시간 (표본). 서로 나누어떨어지지 않아 쇳소리가 나지 않는다
const COMBS: [usize; 4] = [1116, 1277, 1422, 1617];
/// 두 귀에 조금 다르게 들린다
const SPREAD: usize = 23;
const DIFFUSE: [usize; 2] = [556, 225];

struct Comb {
    line: Vec<f32>,
    at: usize,
    /// 벽이 높은 소리를 먼저 먹는다
    dull: f32,
}

impl Comb {
    fn step(&mut self, x: f32, back: f32, damp: f32) -> f32 {
        let y = self.line[self.at];
        self.dull = y + (self.dull - y) * damp;
        self.line[self.at] = x + self.dull * back;
        self.at = (self.at + 1) % self.line.len();
        y
    }
}

struct Spread {
    line: Vec<f32>,
    at: usize,
}

impl Spread {
    fn step(&mut self, x: f32) -> f32 {
        let y = self.line[self.at];
        self.line[self.at] = x + y * 0.5;
        self.at = (self.at + 1) % self.line.len();
        y - x * 0.5
    }
}

/// 한쪽 귀
struct Ear {
    combs: [Comb; 4],
    spreads: [Spread; 2],
}

pub struct Room {
    ears: [Ear; 2],
    /// 되돌아오는 소리의 크기 (0이면 바깥)
    wet: f32,
    want: f32,
    /// 울림이 1/1000로 줄어드는 시간 (초)
    secs: f32,
    back: [f32; 4],
    /// 조용해진 지 몇 표본: 모두 사그라들면 셈을 쉰다
    quiet: u32,
}

impl Room {
    pub fn new() -> Self {
        let ear = |shift: usize| Ear {
            combs: COMBS.map(|n| Comb {
                line: vec![0.0; n + shift],
                at: 0,
                dull: 0.0,
            }),
            spreads: DIFFUSE.map(|n| Spread {
                line: vec![0.0; n + shift],
                at: 0,
            }),
        };
        let mut room = Self {
            ears: [ear(0), ear(SPREAD)],
            wet: 0.0,
            want: 0.0,
            secs: 0.0,
            back: [0.0; 4],
            quiet: u32::MAX,
        };
        room.set(0.0, 0.4);
        room
    }

    pub fn set(&mut self, wet: f32, secs: f32) {
        self.want = wet.clamp(0.0, 1.0);
        if (secs - self.secs).abs() > 1e-3 {
            self.secs = secs;
            self.back = COMBS.map(|n| 0.001f32.powf(n as f32 / RATE as f32 / secs.clamp(0.1, 6.0)));
        }
    }

    /// 방에서 난 소리 하나를 받아 양쪽 귀에 되돌아온 소리를 낸다
    pub fn step(&mut self, x: f32) -> [f32; 2] {
        self.wet += (self.want - self.wet) * 0.0004;
        if x.abs() > 1e-5 {
            self.quiet = 0;
        } else {
            self.quiet = self.quiet.saturating_add(1);
        }
        if self.wet < 1e-3 || self.quiet > RATE * 4 {
            return [0.0; 2];
        }
        let (back, wet) = (self.back, self.wet);
        // 아주 작은 값이 끝없이 도는 것(셈이 느려진다)을 막는 티끌
        let x = x + 1e-12;
        self.ears.each_mut().map(|ear| {
            let mut y = 0.0;
            for (c, b) in ear.combs.iter_mut().zip(back) {
                y += c.step(x, b, 0.35);
            }
            for s in &mut ear.spreads {
                y = s.step(y);
            }
            y * 0.25 * wet
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tail(wet: f32, secs: f32) -> (f32, f32) {
        let mut r = Room::new();
        r.set(wet, secs);
        let (mut near, mut far) = (0.0, 0.0);
        for i in 0..RATE {
            // 방에 들어선 뒤 손뼉
            r.wet = wet;
            let y = r.step(if i < 40 { 0.8 } else { 0.0 });
            let e = y[0] * y[0] + y[1] * y[1];
            assert!(y.iter().all(|v| v.is_finite() && v.abs() < 1.5));
            if i < RATE / 4 {
                near += e;
            } else if i > RATE / 2 {
                far += e;
            }
        }
        (near, far)
    }

    #[test]
    fn rooms_ring_and_die_out() {
        assert_eq!(tail(0.0, 1.0), (0.0, 0.0), "바깥은 울리지 않는다");
        let (near, far) = tail(0.8, 0.4);
        assert!(near > 1e-3 && far < near * 1e-2, "{near} {far}");
        let (_, hall) = tail(0.8, 2.0);
        assert!(hall > far * 10.0, "큰 방이 오래 울린다: {hall} {far}");
    }
}
