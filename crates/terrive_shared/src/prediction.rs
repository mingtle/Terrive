//! 내 캐릭터 예측과 재조정 (client-side prediction + server reconciliation).
//!
//! 1. 클라이언트는 매 틱 입력에 순번을 붙여 기록하고, 서버 응답을 기다리지 않고 바로 움직인다.
//! 2. 서버는 같은 입력을 같은 이동 규칙으로 처리하고, "몇 번 입력까지 처리했다(ack)"와 그때의 위치를 보낸다.
//! 3. 클라이언트는 서버 위치로 되돌린 뒤, 서버가 아직 처리하지 않은 입력을 다시 적용한다.
//!    서버와 같은 규칙이므로 보통은 결과가 그대로이고, 다르면(다른 무언가에 밀림 등) 그 차이만큼만 고쳐진다.

use std::collections::VecDeque;

use terrive_math::Vec3;

use crate::components::{Motion, MoveInput, Mover, Transform};
use crate::map::{OUTDOOR, WorldMap, ZoneId};
use crate::movement;
use crate::protocol::InputFrame;

/// 기억해 두는 입력 수 (60틱 기준 2초). 응답이 이보다 늦으면 오래된 입력은 버린다.
const HISTORY: usize = 120;

/// 움직이는 몸의 상태 (위치·방향 + 속도)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub transform: Transform,
    pub motion: Motion,
    pub zone: ZoneId,
}

impl Body {
    pub fn at(position: Vec3) -> Self {
        Self {
            transform: Transform::at(position),
            motion: Motion {
                on_ground: true,
                ..Default::default()
            },
            zone: OUTDOOR,
        }
    }

    /// 서버 스냅샷에 담긴 상태로 (예측을 여기서 다시 시작한다)
    pub fn from_state(s: &crate::protocol::EntityState) -> Self {
        Self {
            transform: Transform::at(s.position).with_yaw(s.yaw),
            motion: Motion {
                velocity: s.velocity,
                jump_buffer: s.jump_buffer,
                climb: s.climb,
                vertical_speed: s.vertical_speed,
                ground_speed: s.ground_speed,
                on_ground: s.on_ground,
                stance: s.stance,
                vault: s.vault,
                look: s.look_at,
                face_look: s.face_look,
                lean: s.lean,
                ..Default::default()
            },
            zone: s.zone,
        }
    }
}

pub struct Predictor {
    pub body: Body,
    pub mover: Mover,
    history: VecDeque<InputFrame>,
    next_seq: u32,
    last_ack: u32,
    /// 집 가구 같은 더해진 장애물 (서버가 쓰는 것과 같게 맞춰 둔다)
    pub obstacles: movement::ZoneObstacles,
}

impl Predictor {
    pub fn new(body: Body) -> Self {
        Self {
            body,
            mover: Mover::default(),
            history: VecDeque::with_capacity(HISTORY),
            next_seq: 1,
            last_ack: 0,
            obstacles: Default::default(),
        }
    }

    /// 입력 하나를 기록하고 바로 한 틱 움직인다. 서버로 보낼 입력을 돌려준다.
    pub fn predict(&mut self, input: MoveInput, map: &WorldMap, dt: f32) -> InputFrame {
        let frame = InputFrame::from_input(self.next_seq, &input);
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(frame);
        self.apply(&frame, map, dt);
        frame
    }

    /// 서버가 `ack`번 입력까지 처리한 결과가 `server`일 때, 아직 처리 안 된 입력을 다시 적용한다.
    /// 예측 위치가 얼마나 바뀌었는지(새 위치 - 이전 위치)를 돌려준다.
    pub fn reconcile(&mut self, ack: u32, server: Body, map: &WorldMap, dt: f32) -> Vec3 {
        if ack < self.last_ack {
            return Vec3::ZERO; // 순서가 뒤바뀌어 늦게 온 옛 스냅샷
        }
        self.last_ack = ack;
        let before = self.body.transform.position;
        while self.history.front().is_some_and(|f| f.seq <= ack) {
            self.history.pop_front();
        }
        self.body = server;
        let pending: Vec<InputFrame> = self.history.iter().copied().collect();
        for frame in &pending {
            self.apply(frame, map, dt);
        }
        self.body.transform.position - before
    }

    /// 서버가 아직 처리했다고 알려주지 않은 입력 중 최근 `max`개 (오래된 것부터).
    /// 매 패킷에 겹쳐 보내면 패킷 몇 개가 사라져도 서버가 입력을 빠짐없이 받는다.
    pub fn unacked(&self, max: usize) -> Vec<InputFrame> {
        let skip = self.history.len().saturating_sub(max);
        self.history.iter().skip(skip).copied().collect()
    }

    pub fn pending_count(&self) -> usize {
        self.history.len()
    }

    fn apply(&mut self, frame: &InputFrame, map: &WorldMap, dt: f32) {
        let zone = self.body.zone;
        movement::step(
            &mut self.body.transform,
            &mut self.body.motion,
            &mut self.body.zone,
            &self.mover,
            &frame.to_input(),
            map,
            self.obstacles.get(zone),
            dt,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TICK_DT;
    use crate::map::{ZoneDef, ZoneKind};

    fn field(circles: Vec<(Vec3, f32)>) -> WorldMap {
        let mut zone = ZoneDef::empty(OUTDOOR, ZoneKind::Outdoor, 100.0, 100.0);
        zone.circles = circles;
        WorldMap {
            zones: vec![zone],
            props: Vec::new(),
            fences: Vec::new(),
            buildings: Vec::new(),
            roads: Vec::new(),
            streets: Vec::new(),
            lamps: Vec::new(),
            street_items: Vec::new(),
            furniture: Vec::new(),
            seats: Vec::new(),
            shops: Vec::new(),
            house_entrances: Vec::new(),
            home_exit: Vec3::ZERO,
            home_arrival: Vec3::ZERO,
        }
    }

    fn walk(x: f32, z: f32) -> MoveInput {
        MoveInput {
            direction: Vec3::new(x, 0.0, z),
            ..Default::default()
        }
    }

    /// 서버 역할: 받은 입력을 같은 규칙으로 순서대로 처리
    struct FakeServer {
        body: Body,
        mover: Mover,
        ack: u32,
    }

    impl FakeServer {
        fn process(&mut self, f: &InputFrame, map: &WorldMap) {
            movement::step(
                &mut self.body.transform,
                &mut self.body.motion,
                &mut self.body.zone,
                &self.mover,
                &f.to_input(),
                map,
                &[],
                TICK_DT,
            );
            self.ack = f.seq;
        }
    }

    #[test]
    fn matching_server_needs_no_correction() {
        let obstacles = field(vec![(Vec3::new(2.0, 0.0, 4.0), 1.0)]);
        let start = Body::at(Vec3::ZERO);
        let mut client = Predictor::new(start);
        let mut server = FakeServer {
            body: start,
            mover: Mover::default(),
            ack: 0,
        };
        let mut in_flight = VecDeque::new();
        for i in 0..200 {
            let input = MoveInput {
                jump: i % 50 == 0,
                ..walk((i as f32 * 0.05).sin(), 1.0)
            };
            in_flight.push_back(client.predict(input, &obstacles, TICK_DT));
            // 지연: 서버는 10틱 늦게 처리하고, 5틱마다 결과를 알려준다
            if in_flight.len() > 10 {
                let f = in_flight.pop_front().unwrap();
                server.process(&f, &obstacles);
            }
            if i % 5 == 0 {
                let fix = client.reconcile(server.ack, server.body, &obstacles, TICK_DT);
                assert!(
                    fix.length() < 1e-4,
                    "{i}틱: 같은 규칙인데 보정이 생김 {fix:?}"
                );
            }
        }
        assert!(client.pending_count() <= 15);
    }

    #[test]
    fn server_disagreement_is_corrected() {
        let mut client = Predictor::new(Body::at(Vec3::ZERO));
        let mut server = Predictor::new(Body::at(Vec3::ZERO));
        for i in 0..30 {
            client.predict(walk(0.0, 1.0), &field(vec![]), TICK_DT);
            if i < 20 {
                server.predict(walk(0.0, 1.0), &field(vec![]), TICK_DT);
            }
        }
        let expect_z = client.body.transform.position.z;
        // 서버에서는 20번 입력까지 처리했는데 무언가에 밀려 x로 1m 옆에 있다
        let mut server_body = server.body;
        server_body.transform.position.x += 1.0;
        let fix = client.reconcile(20, server_body, &field(vec![]), TICK_DT);
        assert!((fix.x - 1.0).abs() < 1e-4, "{fix:?}");
        assert!(fix.z.abs() < 1e-3);
        assert!((client.body.transform.position.z - expect_z).abs() < 1e-3);
        assert_eq!(client.pending_count(), 10);
        assert_eq!(client.unacked(4).first().map(|f| f.seq), Some(27));
    }

    #[test]
    fn old_snapshot_is_ignored() {
        let mut client = Predictor::new(Body::at(Vec3::ZERO));
        for _ in 0..10 {
            client.predict(walk(1.0, 0.0), &field(vec![]), TICK_DT);
        }
        let here = client.body;
        client.reconcile(10, here, &field(vec![]), TICK_DT);
        let fix = client.reconcile(3, Body::at(Vec3::ZERO), &field(vec![]), TICK_DT);
        assert_eq!(fix, Vec3::ZERO);
        assert_eq!(client.body, here);
    }
}
