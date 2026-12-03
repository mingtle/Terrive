//! 서버 게임 상태: 접속 관리, 입력 반영, 시뮬레이션, 스냅샷 전송.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Instant;

use terrive_core::WorldClock;
use terrive_core::ecs::{Entity, World};
use terrive_math::Vec3;
use terrive_net::Endpoint;
use terrive_shared::components::{Collider, Motion, MoveInput, Mover, Transform};
use terrive_shared::movement::movement_system;
use terrive_shared::protocol::{
    self, ClientMsg, EntityState, MAX_PLAYERS, ServerMsg, TIMEOUT_SECS,
};
use terrive_shared::{PROTOCOL_VERSION, TICK_RATE, worldgen};

/// 서버 쪽 플레이어 정보
#[derive(Debug, Clone, Copy)]
struct PlayerLook(u8);

struct Client {
    id: u32,
    entity: Entity,
    name: String,
    last_heard: Instant,
    last_input_seq: u32,
    /// 다음 틱까지 받은 점프 입력 (패킷 사이에 눌렀다 뗀 것도 놓치지 않게)
    pending_jump: bool,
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
            ClientMsg::Input {
                seq,
                dir_x,
                dir_z,
                run,
                jump,
            } => {
                let Some(c) = self.clients.get_mut(&from) else {
                    return;
                };
                if seq <= c.last_input_seq && c.last_input_seq != 0 {
                    return; // 늦게 도착한 옛 입력
                }
                c.last_input_seq = seq;
                c.pending_jump |= jump;
                let entity = c.entity;
                // 길이 1을 넘는 방향은 1로 줄인다 (속도 핵 방지)
                let mut direction = Vec3::new(dir_x, 0.0, dir_z);
                if direction.length() > 1.0 {
                    direction = direction.normalize();
                }
                if let Some(input) = self.world.get_mut::<MoveInput>(entity) {
                    input.direction = direction;
                    input.run = run;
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
            MoveInput::default(),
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
            last_input_seq: 0,
            pending_jump: false,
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

        for c in self.clients.values_mut() {
            if let Some(input) = self.world.get_mut::<MoveInput>(c.entity) {
                input.jump = c.pending_jump;
            }
            c.pending_jump = false;
        }

        self.world.resource_mut::<WorldClock>().advance(dt as f64);
        movement_system(&mut self.world, dt);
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
                c.last_input_seq,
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
    use terrive_shared::protocol::Snapshot;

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

    #[test]
    fn connect_move_and_leave() {
        let mut server = Server::new(Endpoint::bind("127.0.0.1:0").unwrap());
        let server_addr = server.endpoint.local_addr().unwrap();
        let mut client = Endpoint::bind("127.0.0.1:0").unwrap();
        let send = |c: &Endpoint, m: ClientMsg| c.send(server_addr, &m.encode());

        // 접속
        send(
            &client,
            ClientMsg::Hello {
                version: PROTOCOL_VERSION,
                name: "테스터".into(),
            },
        );
        let msgs = pump(&mut server, &mut client);
        let Some(ServerMsg::Welcome { entity, .. }) = msgs.first().cloned() else {
            panic!("Welcome을 못 받음: {msgs:?}");
        };
        assert_eq!(server.player_count(), 1);
        let start_pos = server
            .world
            .get::<Transform>(Entity::from_bits(entity))
            .unwrap()
            .position;

        // +Z로 걷기
        send(
            &client,
            ClientMsg::Input {
                seq: 1,
                dir_x: 0.0,
                dir_z: 1.0,
                run: false,
                jump: false,
            },
        );
        server.receive();
        std::thread::sleep(Duration::from_millis(20));
        server.receive();
        // 0.5초: 시작 지점 주변의 빈 공간 안에서만 움직이도록 짧게
        for _ in 0..10 {
            server.tick(0.05);
        }
        server.broadcast();
        let msgs = pump(&mut server, &mut client);
        let snap = snapshot(&msgs).expect("스냅샷을 못 받음");
        assert_eq!(snap.ack_input, 1);
        let me = snap
            .entities
            .iter()
            .find(|e| e.id == entity)
            .expect("내 엔티티가 스냅샷에 없음");
        let moved = me.position.z - start_pos.z;
        assert!(
            (moved - 2.5).abs() < 0.1,
            "서버가 입력대로 움직이지 않음: {moved}"
        );

        // 조작된 입력: 방향 길이 100 → 속도는 그대로여야 한다
        send(
            &client,
            ClientMsg::Input {
                seq: 2,
                dir_x: 100.0,
                dir_z: 0.0,
                run: false,
                jump: false,
            },
        );
        std::thread::sleep(Duration::from_millis(20));
        server.receive();
        let before = server
            .world
            .get::<Transform>(Entity::from_bits(entity))
            .unwrap()
            .position;
        server.tick(0.05);
        let after = server
            .world
            .get::<Transform>(Entity::from_bits(entity))
            .unwrap()
            .position;
        assert!(
            (after - before).length() <= Mover::default().walk_speed * 0.05 + 1e-3,
            "속도 핵이 통함"
        );

        // 퇴장
        send(&client, ClientMsg::Bye);
        std::thread::sleep(Duration::from_millis(20));
        server.receive();
        assert_eq!(server.player_count(), 0);
        assert!(!server.world.is_alive(Entity::from_bits(entity)));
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
}
