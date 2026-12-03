//! 서버 게임 상태: 접속 관리, 입력 반영, 시뮬레이션, 스냅샷 전송, 저장.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::Instant;

use terrive_core::WorldClock;
use terrive_core::ecs::{Entity, World};
use terrive_core::sha256::sha256;
use terrive_math::Vec3;
use terrive_net::Endpoint;
use terrive_shared::components::{Collider, Motion, MoveInput, Mover, Transform};
use terrive_shared::movement::movement_system;
use terrive_shared::protocol::{
    self, ClientMsg, EntityState, InputFrame, MAX_PLAYERS, ServerMsg, TIMEOUT_SECS,
};
use terrive_shared::{PROTOCOL_VERSION, SNAPSHOT_EVERY, TICK_RATE, worldgen};
use terrive_store::{Account, CharacterRecord, Job, Store, StoreWorker, WorldRecord};

/// 클라이언트별로 쌓아 두는 입력 최대 수 (0.5초). 넘치면 오래된 것부터 버린다.
const MAX_QUEUED_INPUTS: usize = 30;
/// 입력이 이 틱 수보다 오래 끊기면 손을 뗀 것으로 보고 멈춘 입력으로 움직인다(중력 등).
/// 그 전까지는 입력이 올 때까지 기다린다: 예측한 클라이언트와 결과를 정확히 맞추기 위해.
const STARVE_TICKS: u32 = 15;
/// 접속 중인 캐릭터와 월드 시각을 이 틱마다 저장한다 (10초). 서버가 갑자기 꺼져도 잃는 건 최대 10초.
const AUTOSAVE_TICKS: u32 = TICK_RATE * 10;

/// 서버 쪽 플레이어 정보
#[derive(Debug, Clone, Copy)]
struct PlayerLook(u8);

struct Client {
    /// 계정 번호
    id: u64,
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

/// 저장소에서 계정을 불러오는 중인 접속 요청
struct PendingLogin {
    addr: SocketAddr,
    requested: Instant,
}

pub struct Server {
    endpoint: Endpoint,
    world: World,
    clients: HashMap<SocketAddr, Client>,
    store: StoreWorker,
    pending: HashMap<u64, PendingLogin>,
    next_ticket: u64,
    tick: u32,
}

impl Server {
    /// 저장소에서 월드 상태(시각)를 불러오고, 이후 저장 작업은 별도 스레드로 넘긴다.
    pub fn new(endpoint: Endpoint, mut store: Box<dyn Store>) -> Self {
        let mut world = World::new();
        let mut clock = terrive_shared::new_world_clock();
        println!("[server] 저장소: {}", store.describe());
        match store.load_world() {
            Ok(Some(w)) => {
                clock.set(w.day, w.time_of_day);
                println!(
                    "[server] 저장된 월드를 이어서 시작: {}일차 {:02}시",
                    w.day + 1,
                    clock.hour() as u32
                );
            }
            Ok(None) => println!("[server] 새 월드"),
            Err(e) => eprintln!("[server] 월드 상태를 불러오지 못함 (새로 시작): {e}"),
        }
        world.insert_resource(clock);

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
            store: StoreWorker::start(store),
            pending: HashMap::new(),
            next_ticket: 1,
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
        self.finish_logins();
    }

    fn handle(&mut self, from: SocketAddr, msg: ClientMsg) {
        if let Some(c) = self.clients.get_mut(&from) {
            c.last_heard = Instant::now();
        }
        match msg {
            ClientMsg::Hello {
                version,
                name,
                token,
            } => self.on_hello(from, version, name, token),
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

    fn on_hello(&mut self, from: SocketAddr, version: u32, name: String, token: [u8; 32]) {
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
        // 이미 계정을 불러오는 중
        if self.pending.values().any(|p| p.addr == from) {
            return;
        }
        if self.clients.len() + self.pending.len() >= MAX_PLAYERS {
            self.send(
                from,
                &ServerMsg::Reject {
                    reason: "서버가 가득 찼습니다".into(),
                },
            );
            return;
        }
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        self.pending.insert(
            ticket,
            PendingLogin {
                addr: from,
                requested: Instant::now(),
            },
        );
        // 토큰 원문은 저장하지 않고 해시만 넘긴다
        self.store.submit(Job::Login {
            ticket,
            token: sha256(&token),
            name: name.trim().to_string(),
        });
    }

    /// 저장소에서 끝난 로그인을 받아 캐릭터를 월드에 들인다
    fn finish_logins(&mut self) {
        while let Some(done) = self.store.poll() {
            let Some(p) = self.pending.remove(&done.ticket) else {
                continue;
            };
            match done.result {
                Ok(account) => self.enter_world(p.addr, account),
                Err(_) => self.send(
                    p.addr,
                    &ServerMsg::Reject {
                        reason: "계정을 불러오지 못했습니다. 잠시 후 다시 시도하세요".into(),
                    },
                ),
            }
        }
        // 저장소가 응답하지 않는 요청은 정리 (클라이언트가 Hello를 다시 보내면 재시도)
        self.pending
            .retain(|_, p| p.requested.elapsed().as_secs_f32() < TIMEOUT_SECS);
    }

    fn enter_world(&mut self, addr: SocketAddr, account: Account) {
        if self.clients.contains_key(&addr) {
            return;
        }
        // 같은 계정이 다른 곳에서 이미 접속해 있으면 그쪽을 내보낸다
        let elsewhere: Vec<SocketAddr> = self
            .clients
            .iter()
            .filter(|(_, c)| c.id == account.id)
            .map(|(a, _)| *a)
            .collect();
        for old in elsewhere {
            self.send(
                old,
                &ServerMsg::Reject {
                    reason: "다른 곳에서 같은 계정으로 접속했습니다".into(),
                },
            );
            self.disconnect(old, "다른 곳에서 접속");
        }

        let id = account.id;
        let (record, is_new) = match account.character {
            Some(c) => (c, false),
            None => {
                // 새 캐릭터: 시작 지점 근처에 겹치지 않게 둥글게 배치
                let angle = id as f32 * 2.399; // 황금각
                let spawn = Vec3::new(angle.cos(), 0.0, angle.sin()) * (1.5 + (id % 4) as f32);
                (
                    CharacterRecord {
                        position: spawn,
                        yaw: 0.0,
                        look: (id % 8) as u8,
                    },
                    true,
                )
            }
        };
        if is_new {
            self.store.submit(Job::SaveCharacter {
                account: id,
                character: record,
            });
        }
        let entity = self.world.spawn_with((
            Transform::at(record.position).with_yaw(record.yaw),
            Mover::default(),
            Motion {
                on_ground: record.position.y <= 0.0,
                ..Default::default()
            },
            PlayerLook(record.look),
        ));
        let name = if account.name.is_empty() {
            format!("손님{id}")
        } else {
            account.name
        };
        println!(
            "[server] 접속: 계정 {id} {name} ({addr}){}",
            if is_new { " · 새 캐릭터" } else { "" }
        );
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
        self.clients.insert(addr, client);
        self.send(addr, &welcome);
    }

    fn character_record(&self, c: &Client) -> Option<CharacterRecord> {
        let t = self.world.get::<Transform>(c.entity)?;
        let look = self.world.get::<PlayerLook>(c.entity)?;
        Some(CharacterRecord {
            // 공중에서 나가면 땅에서 다시 시작
            position: Vec3::new(t.position.x, 0.0, t.position.z),
            yaw: t.yaw,
            look: look.0,
        })
    }

    fn disconnect(&mut self, addr: SocketAddr, reason: &str) {
        if let Some(c) = self.clients.remove(&addr) {
            if let Some(record) = self.character_record(&c) {
                self.store.submit(Job::SaveCharacter {
                    account: c.id,
                    character: record,
                });
            }
            self.world.despawn(c.entity);
            println!("[server] 퇴장: 계정 {} {} ({reason})", c.id, c.name);
        }
    }

    /// 접속 중인 모든 캐릭터와 월드 시각을 저장한다
    pub fn save_all(&self) {
        for c in self.clients.values() {
            if let Some(record) = self.character_record(c) {
                self.store.submit(Job::SaveCharacter {
                    account: c.id,
                    character: record,
                });
            }
        }
        let clock = self.clock();
        self.store.submit(Job::SaveWorld(WorldRecord {
            day: clock.day(),
            time_of_day: clock.time_of_day(),
        }));
    }

    /// 월드를 한 틱 진행
    pub fn tick(&mut self, dt: f32) {
        self.tick = self.tick.wrapping_add(1);
        if self.tick.is_multiple_of(AUTOSAVE_TICKS) {
            self.save_all();
        }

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
    use terrive_shared::protocol::{MAX_INPUTS_PER_PACKET, Snapshot, TOKEN_LEN};
    use terrive_store::MemoryStore;

    fn new_server(store: &MemoryStore) -> (Server, SocketAddr) {
        let server = Server::new(
            Endpoint::bind("127.0.0.1:0").unwrap(),
            Box::new(store.clone()),
        );
        let addr = server.endpoint.local_addr().unwrap();
        (server, addr)
    }

    fn hello(token: u8) -> Vec<u8> {
        ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: "테스터".into(),
            token: [token; TOKEN_LEN],
        }
        .encode()
    }

    /// 접속해서 Welcome을 받을 때까지. 내 엔티티와 계정 번호를 돌려준다.
    fn join(
        server: &mut Server,
        server_addr: SocketAddr,
        client: &mut Endpoint,
        token: u8,
    ) -> (Entity, u64) {
        client.send(server_addr, &hello(token));
        let msgs = pump(server, client);
        let Some(ServerMsg::Welcome {
            entity, client_id, ..
        }) = msgs.first().cloned()
        else {
            panic!("Welcome을 못 받음: {msgs:?}");
        };
        (Entity::from_bits(entity), client_id)
    }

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
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut client = Endpoint::bind("127.0.0.1:0").unwrap();
        let (me, _) = join(&mut server, server_addr, &mut client, 1);
        (server, server_addr, client, me)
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
    fn character_is_saved_and_restored_after_restart() {
        let store = MemoryStore::new();
        let saved_at;
        let account;
        {
            let (mut server, server_addr) = new_server(&store);
            let mut client = Endpoint::bind("127.0.0.1:0").unwrap();
            let (me, id) = join(&mut server, server_addr, &mut client, 42);
            account = id;
            let frames: Vec<_> = (1..=8).map(|seq| frame(seq, 1.0, 0.0)).collect();
            client.send(server_addr, &ClientMsg::Input { frames }.encode());
            deliver(&mut server);
            for _ in 0..8 {
                server.tick(TICK_DT);
            }
            saved_at = position(&server, me);
            client.send(server_addr, &ClientMsg::Bye.encode());
            deliver(&mut server);
            assert_eq!(server.player_count(), 0);
        } // 서버 종료: 남은 저장 작업을 마친다

        // 서버를 다시 켜고 같은 토큰으로 접속 → 같은 계정, 같은 자리
        let (mut server, server_addr) = new_server(&store);
        let mut client = Endpoint::bind("127.0.0.1:0").unwrap();
        let (me, id) = join(&mut server, server_addr, &mut client, 42);
        assert_eq!(id, account);
        let restored = position(&server, me);
        assert!(
            (restored - saved_at).length() < 1e-4,
            "{restored:?} != {saved_at:?}"
        );

        // 다른 토큰은 다른 계정
        let mut other = Endpoint::bind("127.0.0.1:0").unwrap();
        let (_, other_id) = join(&mut server, server_addr, &mut other, 43);
        assert_ne!(other_id, account);
    }

    #[test]
    fn world_time_continues_after_restart() {
        let store = MemoryStore::new();
        let hour = {
            let (mut server, _) = new_server(&store);
            for _ in 0..120 {
                server.tick(TICK_DT);
            }
            server.save_all();
            server.clock().time_of_day()
        };
        let (server, _) = new_server(&store);
        assert!((server.clock().time_of_day() - hour).abs() < 1e-6);
    }

    #[test]
    fn same_account_elsewhere_kicks_old_connection() {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut first = Endpoint::bind("127.0.0.1:0").unwrap();
        let mut second = Endpoint::bind("127.0.0.1:0").unwrap();
        let (_, a) = join(&mut server, server_addr, &mut first, 9);
        let (_, b) = join(&mut server, server_addr, &mut second, 9);
        assert_eq!(a, b);
        assert_eq!(server.player_count(), 1);
        let msgs = pump(&mut server, &mut first);
        assert!(
            matches!(msgs.first(), Some(ServerMsg::Reject { .. })),
            "먼저 접속한 쪽이 알림을 받아야 함: {msgs:?}"
        );
    }

    #[test]
    fn rejects_wrong_version() {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut client = Endpoint::bind("127.0.0.1:0").unwrap();
        client.send(
            server_addr,
            &ClientMsg::Hello {
                version: PROTOCOL_VERSION + 1,
                name: String::new(),
                token: [0; TOKEN_LEN],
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
