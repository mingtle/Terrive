//! 서버 게임 상태: 접속 관리, 입력 반영, 시뮬레이션, 스냅샷 전송.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::Instant;

use terrive_core::WorldClock;
use terrive_core::ecs::{Entity, World};
use terrive_math::Vec3;
use terrive_net::Endpoint;
use terrive_shared::components::{Collider, Motion, MoveInput, Mover, Transform};
use terrive_shared::movement::movement_system;
use terrive_shared::protocol::{
    self, ClientMsg, EntityState, InputFrame, MAX_PLAYERS, ServerMsg, TIMEOUT_SECS,
};
use terrive_shared::{PROTOCOL_VERSION, SNAPSHOT_EVERY, TICK_RATE, worldgen};

/// 클라이언트별로 쌓아 두는 입력 최대 수 (0.5초). 넘치면 오래된 것부터 버린다.
const MAX_QUEUED_INPUTS: usize = 30;
/// 입력이 이 틱 수보다 오래 끊기면 손을 뗀 것으로 보고 멈춘 입력으로 움직인다(중력 등).
/// 그 전까지는 입력이 올 때까지 기다린다: 예측한 클라이언트와 결과를 정확히 맞추기 위해.
const STARVE_TICKS: u32 = 15;

/// 서버 쪽 플레이어 정보
#[derive(Debug, Clone, Copy)]
struct PlayerLook(u8);

struct Client {
    id: u32,
    entity: Entity,
    name: String,
    last_heard: Instant,
    /// 받은 입력 중 가장 최근 순번 (중복 제거용)
    last_received_seq: u32,
    /// 마지막으로 처리한 입력 순번 (스냅샷으로 알려준다)
    ack: u32,
    /// 아직 처리하지 않은 입력. 한 틱에 하나씩 꺼낸다.
    inputs: VecDeque<InputFrame>,
    /// 입력 없이 지나간 틱 수
    starved: u32,
}

pub struct Server {
    endpoint: Endpoint,
    world: World,
    clients: HashMap<SocketAddr, Client>,
    next_client_id: u32,
    tick: u32,
}

impl Server {
    pub fn new(endpoint: Endpoint) -> Self {
        let mut world = World::new();
        world.insert_resource(terrive_shared::new_world_clock());

        let props = worldgen::generate(worldgen::WORLD_SEED);
        let mut colliders = 0;
        for p in &props {
            if let Some(radius) = p.collider_radius() {
                world.spawn_with((Transform::at(p.position), Collider { radius }));
                colliders += 1;
            }
        }
        println!(
            "[server] 월드 생성: 시드 {}, 충돌체 {colliders}개",
            worldgen::WORLD_SEED
        );

        Self {
            endpoint,
            world,
            clients: HashMap::new(),
            next_client_id: 1,
            tick: 0,
        }
    }

    pub fn player_count(&self) -> usize {
        self.clients.len()
    }

    pub fn clock(&self) -> &WorldClock {
        self.world.resource::<WorldClock>()
    }

    /// 도착한 패킷을 모두 처리
    pub fn receive(&mut self) {
        while let Some((from, bytes)) = self.endpoint.receive() {
            let Some(msg) = ClientMsg::decode(&bytes) else {
                continue; // 형식이 맞지 않는 패킷은 조용히 버린다
            };
            self.handle(from, msg);
        }
    }

    fn handle(&mut self, from: SocketAddr, msg: ClientMsg) {
        if let Some(c) = self.clients.get_mut(&from) {
            c.last_heard = Instant::now();
        }
        match msg {
            ClientMsg::Hello { version, name } => self.on_hello(from, version, name),
            ClientMsg::Input { frames } => {
                let Some(c) = self.clients.get_mut(&from) else {
                    return;
                };
                for f in frames {
                    if f.seq <= c.last_received_seq {
                        continue; // 이미 받은 입력 (겹쳐 보낸 것)
                    }
                    c.last_received_seq = f.seq;
                    if c.inputs.len() == MAX_QUEUED_INPUTS {
                        // 너무 밀렸다: 오래된 입력은 처리한 셈 치고 버린다
                        if let Some(old) = c.inputs.pop_front() {
                            c.ack = old.seq;
                        }
                    }
                    c.inputs.push_back(f);
                }
            }
            ClientMsg::Bye => self.disconnect(from, "종료"),
        }
    }

    fn on_hello(&mut self, from: SocketAddr, version: u32, name: String) {
        if version != PROTOCOL_VERSION {
            self.send(
                from,
                &ServerMsg::Reject {
                    reason: format!("버전 불일치 (서버 v{PROTOCOL_VERSION})"),
                },
            );
            return;
        }
        // 이미 접속한 클라이언트의 재전송 Hello면 Welcome만 다시 보낸다
        if let Some(c) = self.clients.get(&from) {
            let welcome = welcome(c);
            self.send(from, &welcome);
            return;
        }
        if self.clients.len() >= MAX_PLAYERS {
            self.send(
                from,
                &ServerMsg::Reject {
                    reason: "서버가 가득 찼습니다".into(),
                },
            );
            return;
        }

        let id = self.next_client_id;
        self.next_client_id += 1;
        // 시작 지점 근처에 겹치지 않게 둥글게 배치
        let angle = id as f32 * 2.399; // 황금각
        let spawn = Vec3::new(angle.cos(), 0.0, angle.sin()) * (1.5 + (id % 4) as f32);
        let entity = self.world.spawn_with((
            Transform::at(spawn),
            Mover::default(),
            Motion {
                on_ground: true,
                ..Default::default()
            },
            PlayerLook((id % 8) as u8),
        ));
        let name = if name.trim().is_empty() {
            format!("손님{id}")
        } else {
            name
        };
        println!("[server] 접속: #{id} {name} ({from})");
        let client = Client {
            id,
            entity,
            name,
            last_heard: Instant::now(),
            last_received_seq: 0,
            ack: 0,
            inputs: VecDeque::new(),
            starved: 0,
        };
        let welcome = welcome(&client);
        self.clients.insert(from, client);
        self.send(from, &welcome);
    }

    fn disconnect(&mut self, addr: SocketAddr, reason: &str) {
        if let Some(c) = self.clients.remove(&addr) {
            self.world.despawn(c.entity);
            println!("[server] 퇴장: #{} {} ({reason})", c.id, c.name);
        }
    }

    /// 월드를 한 틱 진행
    pub fn tick(&mut self, dt: f32) {
        self.tick = self.tick.wrapping_add(1);

        let timed_out: Vec<_> = self
            .clients
            .iter()
            .filter(|(_, c)| c.last_heard.elapsed().as_secs_f32() > TIMEOUT_SECS)
            .map(|(a, _)| *a)
            .collect();
        for addr in timed_out {
            self.disconnect(addr, "응답 없음");
        }

        // 클라이언트마다 입력 하나씩. 입력이 없으면 이번 틱은 그 캐릭터를 움직이지 않는다.
        for c in self.clients.values_mut() {
            match c.inputs.pop_front() {
                Some(frame) => {
                    c.ack = frame.seq;
                    c.starved = 0;
                    self.world.insert(c.entity, frame.to_input());
                }
                None => {
                    c.starved += 1;
                    if c.starved > STARVE_TICKS {
                        self.world.insert(c.entity, MoveInput::default());
                    } else {
                        self.world.remove::<MoveInput>(c.entity);
                    }
                }
            }
        }

        self.world.resource_mut::<WorldClock>().advance(dt as f64);
        movement_system(&mut self.world, dt);
    }

    /// 스냅샷을 보낼 틱인지
    pub fn snapshot_due(&self) -> bool {
        self.tick.is_multiple_of(SNAPSHOT_EVERY)
    }

    /// 모든 클라이언트에게 현재 상태를 보낸다
    pub fn broadcast(&self) {
        let states: Vec<EntityState> = self
            .world
            .query2::<Transform, Motion>()
            .filter_map(|(e, t, m)| {
                let look = self.world.get::<PlayerLook>(e)?;
                Some(EntityState {
                    id: e.to_bits(),
                    position: t.position,
                    yaw: t.yaw,
                    vertical_speed: m.vertical_speed,
                    ground_speed: m.ground_speed,
                    on_ground: m.on_ground,
                    look: look.0,
                })
            })
            .collect();
        let clock = self.clock();
        for (addr, c) in &self.clients {
            // 3단계: 모두에게 모두를 보낸다. (6단계에서 주변만 보내도록 바꾼다)
            for packet in protocol::split_snapshot(
                self.tick,
                clock.day(),
                clock.time_of_day(),
                c.ack,
                &states,
            ) {
                self.endpoint.send(*addr, &packet);
            }
        }
    }

    fn send(&self, to: SocketAddr, msg: &ServerMsg) {
        self.endpoint.send(to, &msg.encode());
    }
}

fn welcome(c: &Client) -> ServerMsg {
    ServerMsg::Welcome {
        client_id: c.id,
        entity: c.entity.to_bits(),
        world_seed: worldgen::WORLD_SEED,
        tick_rate: TICK_RATE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use terrive_net::Conditions;
    use terrive_shared::TICK_DT;
    use terrive_shared::prediction::{Body, Predictor};
    use terrive_shared::protocol::{MAX_INPUTS_PER_PACKET, Snapshot};

    /// 서버가 처리할 시간을 주며 클라이언트 쪽 패킷을 기다린다
    fn pump(server: &mut Server, client: &mut Endpoint) -> Vec<ServerMsg> {
        let mut out = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(300) {
            server.receive();
            while let Some((_, bytes)) = client.receive() {
                out.extend(ServerMsg::decode(&bytes));
            }
            if !out.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        out
    }

    fn snapshot(msgs: &[ServerMsg]) -> Option<&Snapshot> {
        msgs.iter().rev().find_map(|m| match m {
            ServerMsg::Snapshot(s) => Some(s),
            _ => None,
        })
    }

    fn frame(seq: u32, dir_x: f32, dir_z: f32) -> InputFrame {
        InputFrame {
            seq,
            dir_x,
            dir_z,
            run: false,
            jump: false,
        }
    }

    /// 새 서버와 접속한 클라이언트 하나. (서버, 서버 주소, 클라이언트, 내 엔티티)
    fn connected() -> (Server, SocketAddr, Endpoint, Entity) {
        let mut server = Server::new(Endpoint::bind("127.0.0.1:0").unwrap());
        let server_addr = server.endpoint.local_addr().unwrap();
        let mut client = Endpoint::bind("127.0.0.1:0").unwrap();
        client.send(
            server_addr,
            &ClientMsg::Hello {
                version: PROTOCOL_VERSION,
                name: "테스터".into(),
            }
            .encode(),
        );
        let msgs = pump(&mut server, &mut client);
        let Some(ServerMsg::Welcome { entity, .. }) = msgs.first().cloned() else {
            panic!("Welcome을 못 받음: {msgs:?}");
        };
        (server, server_addr, client, Entity::from_bits(entity))
    }

    fn position(server: &Server, e: Entity) -> Vec3 {
        server.world.get::<Transform>(e).unwrap().position
    }

    /// 보낸 패킷이 서버 소켓에 도착하도록 잠깐 기다렸다 받는다
    fn deliver(server: &mut Server) {
        std::thread::sleep(Duration::from_millis(20));
        server.receive();
    }

    #[test]
    fn connect_move_and_leave() {
        let (mut server, server_addr, mut client, me) = connected();
        assert_eq!(server.player_count(), 1);
        let start = position(&server, me);

        // +Z로 30틱(0.5초) 걷기. 입력은 8개씩 묶어 보낸다.
        let frames: Vec<_> = (1..=30).map(|seq| frame(seq, 0.0, 1.0)).collect();
        for chunk in frames.chunks(MAX_INPUTS_PER_PACKET) {
            client.send(
                server_addr,
                &ClientMsg::Input {
                    frames: chunk.to_vec(),
                }
                .encode(),
            );
        }
        deliver(&mut server);
        for _ in 0..30 {
            server.tick(TICK_DT);
        }
        server.broadcast();
        let msgs = pump(&mut server, &mut client);
        let snap = snapshot(&msgs).expect("스냅샷을 못 받음");
        assert_eq!(snap.ack_input, 30);
        let mine = snap
            .entities
            .iter()
            .find(|e| e.id == me.to_bits())
            .expect("내 엔티티가 스냅샷에 없음");
        let moved = mine.position.z - start.z;
        assert!(
            (moved - 2.5).abs() < 0.01,
            "서버가 입력대로 움직이지 않음: {moved}"
        );

        // 조작된 입력: 방향 길이 100 → 속도는 그대로여야 한다
        client.send(
            server_addr,
            &ClientMsg::Input {
                frames: vec![frame(31, 100.0, 0.0)],
            }
            .encode(),
        );
        deliver(&mut server);
        let before = position(&server, me);
        server.tick(TICK_DT);
        let step = (position(&server, me) - before).length();
        assert!(
            step <= Mover::default().walk_speed * TICK_DT + 1e-4,
            "속도 조작이 통함: {step}"
        );

        // 퇴장
        client.send(server_addr, &ClientMsg::Bye.encode());
        deliver(&mut server);
        assert_eq!(server.player_count(), 0);
        assert!(!server.world.is_alive(me));
    }

    #[test]
    fn waits_for_late_inputs_and_ignores_duplicates() {
        let (mut server, server_addr, client, me) = connected();
        let start = position(&server, me);

        // 입력이 아직 안 왔으면 움직이지 않고 기다린다
        for _ in 0..5 {
            server.tick(TICK_DT);
        }
        assert_eq!(position(&server, me), start);

        // 늦게 온 입력 5개 + 같은 입력이 겹쳐 다시 온 패킷
        let frames: Vec<_> = (1..=5).map(|seq| frame(seq, 1.0, 0.0)).collect();
        for _ in 0..2 {
            client.send(
                server_addr,
                &ClientMsg::Input {
                    frames: frames.clone(),
                }
                .encode(),
            );
        }
        deliver(&mut server);
        for _ in 0..10 {
            server.tick(TICK_DT);
        }
        let moved = position(&server, me).x - start.x;
        let expect = 5.0 * Mover::default().walk_speed * TICK_DT;
        assert!((moved - expect).abs() < 1e-4, "{moved} != {expect}");
    }

    #[test]
    fn rejects_wrong_version() {
        let mut server = Server::new(Endpoint::bind("127.0.0.1:0").unwrap());
        let server_addr = server.endpoint.local_addr().unwrap();
        let mut client = Endpoint::bind("127.0.0.1:0").unwrap();
        client.send(
            server_addr,
            &ClientMsg::Hello {
                version: PROTOCOL_VERSION + 1,
                name: String::new(),
            }
            .encode(),
        );
        let msgs = pump(&mut server, &mut client);
        assert!(matches!(msgs.first(), Some(ServerMsg::Reject { .. })));
        assert_eq!(server.player_count(), 0);
    }

    /// 지연·손실이 있는 진짜 UDP 위에서, 클라이언트 예측이 서버 판정과 일치하는지
    #[test]
    fn prediction_matches_server_under_lag() {
        let (mut server, server_addr, mut client, me) = connected();
        client.simulate(Conditions::from_round_trip(60, 20, 10.0));
        let obstacles: Vec<(Vec3, f32)> = server
            .world
            .query2::<Transform, Collider>()
            .map(|(_, t, c)| (t.position, c.radius))
            .collect();
        let mut predictor = Predictor::new(Body::at(position(&server, me)));

        let mut last_seq = 0;
        let mut worst_fix: f32 = 0.0;
        let mut last_ack = 0;
        for i in 0..240 {
            // 앞 150틱은 이리저리 걷고 점프, 나머지는 가만히
            let input = if i < 150 {
                MoveInput {
                    direction: Vec3::new((i as f32 * 0.07).sin(), 0.0, 1.0).normalize(),
                    run: i > 80,
                    jump: i % 40 == 10,
                }
            } else {
                MoveInput::default()
            };
            last_seq = predictor.predict(input, &obstacles, TICK_DT).seq;
            client.send(
                server_addr,
                &ClientMsg::Input {
                    frames: predictor.unacked(MAX_INPUTS_PER_PACKET),
                }
                .encode(),
            );

            server.receive();
            server.tick(TICK_DT);
            if server.snapshot_due() {
                server.broadcast();
            }

            while let Some((_, bytes)) = client.receive() {
                let Some(ServerMsg::Snapshot(s)) = ServerMsg::decode(&bytes) else {
                    continue;
                };
                let Some(st) = s.entities.iter().find(|e| e.id == me.to_bits()) else {
                    continue;
                };
                if s.ack_input < last_ack {
                    continue;
                }
                last_ack = s.ack_input;
                let body = Body {
                    transform: Transform::at(st.position).with_yaw(st.yaw),
                    motion: Motion {
                        vertical_speed: st.vertical_speed,
                        ground_speed: st.ground_speed,
                        on_ground: st.on_ground,
                    },
                };
                let fix = predictor.reconcile(s.ack_input, body, &obstacles, TICK_DT);
                worst_fix = worst_fix.max(fix.length());
            }
            std::thread::sleep(Duration::from_millis(3));
        }

        // 패킷 10%가 사라져도 겹쳐 보낸 입력 덕분에 서버는 마지막 입력까지 다 처리했다
        let ack = server.clients.values().next().unwrap().ack;
        assert!(
            ack + 20 >= last_seq,
            "서버가 입력을 놓침: {ack} / {last_seq}"
        );
        assert!(
            worst_fix < 0.1,
            "예측이 서버와 크게 어긋남: 최대 보정 {worst_fix}m"
        );
        // 가만히 서 있는 지금, 예측 위치와 서버 위치가 같다
        let gap = (predictor.body.transform.position - position(&server, me)).length();
        assert!(gap < 0.01, "최종 위치 차이 {gap}m");
    }
}
