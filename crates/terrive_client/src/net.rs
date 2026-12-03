//! 클라이언트 네트워크: 접속, 스냅샷 반영, 다른 플레이어 보간.
//!
//! - 내 캐릭터: local.rs가 예측해서 움직이고, 여기서는 서버 결과가 오면 재조정만 부른다.
//! - 다른 플레이어: 받은 스냅샷을 보간 버퍼에 쌓고, 약 0.1초 과거 시점을 매끄럽게 이어 그린다.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::Instant;

use terrive_core::WorldClock;
use terrive_core::ecs::{Entity, World};
use terrive_net::{Conditions, Endpoint};
use terrive_shared::PROTOCOL_VERSION;
use terrive_shared::components::{InZone, Motion, Transform};
use terrive_shared::interpolation::{Sample, ServerClock};
use terrive_shared::prediction::{Body, Predictor};
use terrive_shared::protocol::{
    ClientMsg, EntityState, ServerMsg, Snapshot, TIMEOUT_SECS, TOKEN_LEN,
};

use crate::components::{CharacterLook, Interpolated, LocalPlayer, Remote, WalkAnim};
use crate::local::LocalSim;

const HELLO_INTERVAL: f32 = 0.5;
/// 이 시간 동안 스냅샷에 안 나온 다른 플레이어는 지운다
const REMOTE_STALE_SECS: f32 = 1.0;
/// 핑 계산용으로 기억하는 보낸 입력 수
const SENT_HISTORY: usize = 240;

#[derive(Debug, Clone, PartialEq)]
pub enum NetState {
    Connecting,
    Connected { client_id: u64, players: usize },
    Rejected(String),
}

pub struct NetClient {
    endpoint: Endpoint,
    server: SocketAddr,
    name: String,
    token: [u8; TOKEN_LEN],
    pub state: NetState,
    since_hello: f32,
    last_heard: Instant,
    my_id: Option<u64>,
    /// 내 캐릭터에 마지막으로 반영한 스냅샷 틱
    my_last_tick: u32,
    remotes: HashMap<u64, Entity>,
    clock: ServerClock,
    /// (입력 순번, 보낸 시각): 서버가 그 입력을 처리했다고 알려오면 왕복 시간을 잰다
    sent: VecDeque<(u32, Instant)>,
    ping_ms: Option<f32>,
    bye_sent: bool,
}

impl NetClient {
    pub fn connect(
        server: SocketAddr,
        name: String,
        token: [u8; TOKEN_LEN],
        conditions: Conditions,
    ) -> std::io::Result<Self> {
        let bind = if server.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let mut endpoint = Endpoint::bind(bind)?;
        if !conditions.is_perfect() {
            println!("[net] 지연 시뮬레이터: {conditions:?} (양방향)");
            endpoint.simulate(conditions);
        }
        Ok(Self {
            endpoint,
            server,
            name,
            token,
            state: NetState::Connecting,
            since_hello: HELLO_INTERVAL,
            last_heard: Instant::now(),
            my_id: None,
            my_last_tick: 0,
            remotes: HashMap::new(),
            clock: ServerClock::default(),
            sent: VecDeque::new(),
            ping_ms: None,
            bye_sent: false,
        })
    }

    pub fn server(&self) -> SocketAddr {
        self.server
    }

    /// 입력이 서버에서 처리되어 돌아오기까지 걸린 시간 (서버 대기열 시간 포함)
    pub fn ping_ms(&self) -> Option<f32> {
        self.ping_ms
    }

    pub fn say_goodbye(&mut self) {
        if matches!(self.state, NetState::Connected { .. }) && !self.bye_sent {
            self.endpoint.send(self.server, &ClientMsg::Bye.encode());
            self.endpoint.flush();
            self.bye_sent = true;
        }
    }

    pub fn send(&self, msg: &ClientMsg) {
        self.endpoint.send(self.server, &msg.encode());
    }

    pub fn note_input_sent(&mut self, seq: u32) {
        if self.sent.back().is_some_and(|(s, _)| *s >= seq) {
            return;
        }
        if self.sent.len() == SENT_HISTORY {
            self.sent.pop_front();
        }
        self.sent.push_back((seq, Instant::now()));
    }

    fn measure_ping(&mut self, ack: u32) {
        while let Some(&(seq, at)) = self.sent.front() {
            if seq > ack {
                break;
            }
            self.sent.pop_front();
            if seq == ack {
                let ms = at.elapsed().as_secs_f32() * 1000.0;
                self.ping_ms = Some(match self.ping_ms {
                    Some(p) => p + (ms - p) * 0.1,
                    None => ms,
                });
            }
        }
    }
}

impl Drop for NetClient {
    fn drop(&mut self) {
        self.say_goodbye();
    }
}

/// 패킷 받기 → 접속 처리 → 스냅샷 반영
pub fn net_receive(world: &mut World, dt: f32) {
    if world.try_resource::<NetClient>().is_none() {
        return;
    }
    world.resource_scope(|world, net: &mut NetClient| {
        if net.state == NetState::Connecting {
            net.since_hello += dt;
            if net.since_hello >= HELLO_INTERVAL {
                net.since_hello = 0.0;
                net.send(&ClientMsg::Hello {
                    version: PROTOCOL_VERSION,
                    name: net.name.clone(),
                    token: net.token,
                });
            }
        }
        net.endpoint.flush();

        while let Some((from, bytes)) = net.endpoint.receive() {
            if from != net.server {
                continue; // 서버가 아닌 곳에서 온 패킷은 무시
            }
            let Some(msg) = ServerMsg::decode(&bytes) else {
                continue;
            };
            net.last_heard = Instant::now();
            match msg {
                ServerMsg::Welcome {
                    client_id,
                    entity,
                    world_seed,
                    ..
                } => {
                    if net.state == NetState::Connecting {
                        println!("[net] 접속 완료: 계정 {client_id} (서버 {})", net.server);
                        if world_seed != terrive_shared::worldgen::WORLD_SEED {
                            eprintln!("[net] 경고: 서버 월드 시드가 다릅니다 ({world_seed})");
                        }
                        // 새 접속: 입력 순번을 처음부터 다시 센다
                        if let Some(sim) = world.try_resource_mut::<LocalSim>() {
                            sim.predictor = Predictor::new(sim.predictor.body);
                        }
                        net.sent.clear();
                        net.my_last_tick = 0;
                    }
                    net.state = NetState::Connected {
                        client_id,
                        players: 1,
                    };
                    net.my_id = Some(entity);
                }
                ServerMsg::Reject { reason } => {
                    eprintln!("[net] 접속 거부: {reason}");
                    net.state = NetState::Rejected(reason);
                }
                ServerMsg::Snapshot(s) => apply_snapshot(world, net, &s),
            }
        }

        // 서버가 사라짐 → 다시 접속 시도
        if matches!(net.state, NetState::Connected { .. })
            && net.last_heard.elapsed().as_secs_f32() > TIMEOUT_SECS
        {
            eprintln!("[net] 서버 응답 없음. 다시 접속을 시도합니다.");
            net.state = NetState::Connecting;
            net.my_id = None;
            net.clock.reset();
            net.ping_ms = None;
            for (_, e) in net.remotes.drain() {
                world.despawn(e);
            }
        }
    });
}

fn apply_snapshot(world: &mut World, net: &mut NetClient, s: &Snapshot) {
    if !matches!(net.state, NetState::Connected { .. }) {
        return;
    }
    world.resource_mut::<WorldClock>().set(s.day, s.time_of_day);
    net.clock.on_snapshot(s.tick);

    for state in &s.entities {
        if Some(state.id) == net.my_id {
            if s.tick > net.my_last_tick {
                net.my_last_tick = s.tick;
                net.measure_ping(s.ack_input);
                reconcile_local(world, s.ack_input, state);
            }
        } else {
            update_remote(world, net, s.tick, state);
        }
    }
    if let NetState::Connected { players, .. } = &mut net.state {
        *players = net.remotes.len() + 1;
    }
}

fn body_of(state: &EntityState) -> Body {
    Body {
        transform: Transform::at(state.position).with_yaw(state.yaw),
        motion: Motion {
            vertical_speed: state.vertical_speed,
            ground_speed: state.ground_speed,
            on_ground: state.on_ground,
        },
        zone: state.zone,
    }
}

/// 내 캐릭터: 서버가 처리한 입력까지의 결과에서 다시 예측한다
fn reconcile_local(world: &mut World, ack: u32, state: &EntityState) {
    let player = world.query::<LocalPlayer>().map(|(e, _)| e).next();
    if let Some(e) = player {
        world.insert(e, CharacterLook::from_index(state.look));
    }
    if let Some(sim) = world.try_resource_mut::<LocalSim>() {
        sim.reconcile(ack, body_of(state));
    }
}

/// 다른 플레이어: 처음 보면 만들고, 이미 있으면 보간 버퍼에 추가
fn update_remote(world: &mut World, net: &mut NetClient, tick: u32, state: &EntityState) {
    let sample = Sample {
        tick,
        position: state.position,
        yaw: state.yaw,
    };
    let motion = body_of(state).motion;
    if let Some(&e) = net.remotes.get(&state.id) {
        if world.is_alive(e) {
            if let Some(interp) = world.get_mut::<Interpolated>(e) {
                interp.buffer.push(sample);
                interp.age = 0.0;
            }
            world.insert(e, motion);
            world.insert(e, InZone(state.zone));
            world.insert(e, CharacterLook::from_index(state.look));
            return;
        }
    }
    let mut interp = Interpolated::default();
    interp.buffer.push(sample);
    let e = world.spawn_with((
        Transform::at(state.position).with_yaw(state.yaw),
        motion,
        interp,
        WalkAnim::default(),
        CharacterLook::from_index(state.look),
        Remote { id: state.id },
        InZone(state.zone),
    ));
    net.remotes.insert(state.id, e);
}

/// 다른 플레이어를 보간 버퍼에서 꺼낸 위치로 옮기고, 오래 소식 없는 플레이어는 지운다
pub fn remote_interpolation(world: &mut World, dt: f32) {
    let Some(net) = world.try_resource_mut::<NetClient>() else {
        return;
    };
    net.clock.advance(dt);
    let render_tick = net.clock.render_tick();

    let mut stale = Vec::new();
    for (e, transform, interp) in world.query2_mut::<Transform, Interpolated>() {
        interp.age += dt;
        if interp.age > REMOTE_STALE_SECS {
            stale.push(e);
            continue;
        }
        if let Some((position, yaw)) = render_tick.and_then(|t| interp.buffer.sample(t)) {
            transform.position = position;
            transform.yaw = yaw;
        }
    }
    if stale.is_empty() {
        return;
    }
    for e in &stale {
        world.despawn(*e);
    }
    if let Some(net) = world.try_resource_mut::<NetClient>() {
        net.remotes.retain(|_, e| !stale.contains(e));
    }
}
