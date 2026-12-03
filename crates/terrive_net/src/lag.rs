//! 지연 시뮬레이터: 일부러 패킷을 늦추고, 순서를 섞고, 버린다.
//! 집 안 같은 PC에서도 "멀리 있는 서버"나 "불안정한 와이파이" 상황을 재현해 시험할 수 있다.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

/// 한쪽 방향에 적용할 네트워크 상태
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Conditions {
    /// 기본 지연
    pub latency: Duration,
    /// 지연에 더해지는 0 ~ jitter 사이의 무작위 지연 (패킷 순서가 바뀔 수 있다)
    pub jitter: Duration,
    /// 패킷을 버릴 확률 (0.0 ~ 1.0)
    pub loss: f32,
}

impl Conditions {
    /// 왕복 지연(ms), 흔들림(ms), 손실(%)로 만든다. 양방향에 반씩 나눠 적용하는 용도.
    pub fn from_round_trip(rtt_ms: u32, jitter_ms: u32, loss_percent: f32) -> Self {
        Self {
            latency: Duration::from_millis((rtt_ms / 2) as u64),
            jitter: Duration::from_millis((jitter_ms / 2) as u64),
            loss: (loss_percent / 100.0).clamp(0.0, 1.0),
        }
    }

    pub fn is_perfect(&self) -> bool {
        self.latency.is_zero() && self.jitter.is_zero() && self.loss <= 0.0
    }
}

struct Delayed {
    due: Instant,
    addr: SocketAddr,
    bytes: Vec<u8>,
}

/// 지연 대기 중인 패킷 줄
pub(crate) struct LagQueue {
    conditions: Conditions,
    rng: u64,
    queue: Vec<Delayed>,
}

impl LagQueue {
    pub(crate) fn new(conditions: Conditions, seed: u64) -> Self {
        Self {
            conditions,
            rng: seed | 1,
            queue: Vec::new(),
        }
    }

    fn next_f32(&mut self) -> f32 {
        // xorshift64
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// 패킷을 줄에 넣는다 (확률에 따라 버린다)
    pub(crate) fn push(&mut self, addr: SocketAddr, bytes: Vec<u8>, now: Instant) {
        if self.next_f32() < self.conditions.loss {
            return;
        }
        let jitter = self.conditions.jitter.mul_f32(self.next_f32());
        self.queue.push(Delayed {
            due: now + self.conditions.latency + jitter,
            addr,
            bytes,
        });
    }

    /// 시간이 된 패킷 중 가장 먼저 도착할 것 하나
    pub(crate) fn pop_due(&mut self, now: Instant) -> Option<(SocketAddr, Vec<u8>)> {
        let (i, _) = self
            .queue
            .iter()
            .enumerate()
            .filter(|(_, d)| d.due <= now)
            .min_by_key(|(_, d)| d.due)?;
        let d = self.queue.swap_remove(i);
        Some((d.addr, d.bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr() -> SocketAddr {
        "127.0.0.1:1".parse().unwrap()
    }

    #[test]
    fn delays_packets() {
        let mut q = LagQueue::new(
            Conditions {
                latency: Duration::from_millis(100),
                ..Default::default()
            },
            7,
        );
        let t0 = Instant::now();
        q.push(addr(), vec![1], t0);
        assert!(q.pop_due(t0 + Duration::from_millis(50)).is_none());
        assert_eq!(
            q.pop_due(t0 + Duration::from_millis(100)).unwrap().1,
            vec![1]
        );
        assert!(q.pop_due(t0 + Duration::from_secs(1)).is_none());
    }

    #[test]
    fn drops_about_the_right_share() {
        let mut q = LagQueue::new(
            Conditions {
                loss: 0.25,
                ..Default::default()
            },
            12345,
        );
        let t0 = Instant::now();
        for i in 0..4000u32 {
            q.push(addr(), i.to_le_bytes().to_vec(), t0);
        }
        let mut kept = 0;
        while q.pop_due(t0).is_some() {
            kept += 1;
        }
        assert!((2800..3200).contains(&kept), "{kept}");
    }

    #[test]
    fn round_trip_is_split() {
        let c = Conditions::from_round_trip(200, 40, 5.0);
        assert_eq!(c.latency, Duration::from_millis(100));
        assert_eq!(c.jitter, Duration::from_millis(20));
        assert!((c.loss - 0.05).abs() < 1e-6);
        assert!(Conditions::default().is_perfect());
    }
}
