//! 월드 생성 규칙: 시드 하나로 서버와 클라이언트가 똑같은 지형을 만든다.
//! 서버는 충돌 판정에, 클라이언트는 화면 표시에 쓴다. (색은 클라이언트가 정한다.)

use terrive_core::Rng;
use terrive_math::Vec3;

use crate::WORLD_HALF;

pub const WORLD_SEED: u64 = 20261203;
const SPAWN_CLEAR_RADIUS: f32 = 7.0;

#[derive(Debug, Clone, PartialEq)]
pub enum PropKind {
    /// 둥근 활엽수. leaf: 잎 색 번호, blossom: 꽃나무 여부
    RoundTree { leaf: u8, blossom: bool },
    /// 뾰족한 침엽수
    Pine { leaf: u8 },
    /// 납작한 바위
    Rock,
    /// 꽃 무리. 각 꽃의 상대 위치
    Flowers { color: u8, offsets: Vec<Vec3> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Prop {
    pub kind: PropKind,
    pub position: Vec3,
    pub yaw: f32,
    /// 크기 배율
    pub size: f32,
}

impl Prop {
    /// 충돌 반지름. 없으면 None (꽃처럼 지나갈 수 있는 것)
    pub fn collider_radius(&self) -> Option<f32> {
        match self.kind {
            PropKind::RoundTree { .. } => Some(0.35 * self.size),
            PropKind::Pine { .. } => Some(0.3 * self.size),
            PropKind::Rock => Some(0.55 * self.size),
            PropKind::Flowers { .. } => None,
        }
    }
}

pub fn generate(seed: u64) -> Vec<Prop> {
    let mut rng = Rng::new(seed);
    let mut props = Vec::new();

    let spot = |rng: &mut Rng| loop {
        let x = rng.range(-WORLD_HALF + 2.0, WORLD_HALF - 2.0);
        let z = rng.range(-WORLD_HALF + 2.0, WORLD_HALF - 2.0);
        if x * x + z * z > SPAWN_CLEAR_RADIUS * SPAWN_CLEAR_RADIUS {
            return Vec3::new(x, 0.0, z);
        }
    };
    let yaw = |rng: &mut Rng| rng.range(0.0, std::f32::consts::TAU);
    let index = |rng: &mut Rng, n: u64| (rng.next_u64() % n) as u8;

    for _ in 0..1300 {
        let position = spot(&mut rng);
        let size = rng.range(0.8, 1.4);
        let yaw = yaw(&mut rng);
        let blossom = rng.next_f32() < 0.15;
        let leaf = index(&mut rng, 4);
        props.push(Prop {
            kind: PropKind::RoundTree { leaf, blossom },
            position,
            yaw,
            size,
        });
    }
    for _ in 0..500 {
        let position = spot(&mut rng);
        let size = rng.range(0.9, 1.6);
        let yaw = yaw(&mut rng);
        let leaf = index(&mut rng, 4);
        props.push(Prop {
            kind: PropKind::Pine { leaf },
            position,
            yaw,
            size,
        });
    }
    for _ in 0..220 {
        let position = spot(&mut rng);
        let size = rng.range(0.6, 1.8);
        let yaw = yaw(&mut rng);
        props.push(Prop {
            kind: PropKind::Rock,
            position,
            yaw,
            size,
        });
    }
    for _ in 0..600 {
        let position = spot(&mut rng);
        let color = index(&mut rng, 4);
        let offsets = (0..6)
            .map(|_| Vec3::new(rng.range(-1.2, 1.2), 0.18, rng.range(-1.2, 1.2)))
            .collect();
        props.push(Prop {
            kind: PropKind::Flowers { color, offsets },
            position,
            yaw: 0.0,
            size: 1.0,
        });
    }
    props
}

/// 공원 숲: `area` 안에 나무를 촘촘히 (호수 `lake`(중심, 반지름) 둘레는 비운다)
pub fn park(seed: u64, area: crate::map::Rect, lake: (Vec3, f32), count: usize) -> Vec<Prop> {
    let mut rng = Rng::new(seed);
    let mut props = Vec::new();
    while props.len() < count {
        let x = rng.range(area.min_x, area.max_x);
        let z = rng.range(area.min_z, area.max_z);
        let (dx, dz) = (x - lake.0.x, z - lake.0.z);
        let size = rng.range(0.9, 1.6);
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        let leaf = (rng.next_u64() % 4) as u8;
        let pine = rng.next_f32() < 0.35;
        let blossom = rng.next_f32() < 0.1;
        if (dx * dx + dz * dz).sqrt() < lake.1 + 9.0 {
            continue;
        }
        props.push(Prop {
            kind: if pine {
                PropKind::Pine { leaf }
            } else {
                PropKind::RoundTree { leaf, blossom }
            },
            position: Vec3::new(x, 0.0, z),
            yaw,
            size,
        });
    }
    props
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_world() {
        assert_eq!(generate(WORLD_SEED), generate(WORLD_SEED));
        assert_ne!(generate(1), generate(2));
    }

    #[test]
    fn spawn_area_is_clear() {
        for p in generate(WORLD_SEED) {
            let d = (p.position.x * p.position.x + p.position.z * p.position.z).sqrt();
            assert!(d > SPAWN_CLEAR_RADIUS);
        }
    }
}
