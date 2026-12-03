//! 클라이언트 네트워크: 접속, 입력 전송, 스냅샷 반영, 다른 플레이어 표시.
//!
//! 3단계 방식:
//! - 내 캐릭터는 바로 움직이고(로컬 예측), 서버 위치와 크게 어긋날 때만 보정한다.
//! - 다른 플레이어는 서버가 알려준 위치를 향해 부드럽게 따라간다.
//! (4단계에서 입력 순번 기반 재조정과 보간 버퍼로 정교하게 만든다.)

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Instant;

use terrive_core::WorldClock;
use terrive_core::ecs::{Entity, World};
use terrive_math::lerp_angle;
use terrive_net::Endpoint;
use terrive_shared::PROTOCOL_VERSION;
use terrive_shared::components::{Motion, MoveInput, Transform};
use terrive_shared::protocol::{ClientMsg, EntityState, ServerMsg, Snapshot, TIMEOUT_SECS};

use crate::components::{CharacterLook, LocalPlayer, NetTarget, Remote, WalkAnim};

const HELLO_INTERVAL: f32 = 0.5;
/// 이 시간 동안 스냅샷에 안 나온 다른 플레이어는 지운다
const REMOTE_STALE_SECS: f32 = 1.0;
/// 내 위치가 서버와 이만큼 넘게 어긋나면 서버 위치로 옮긴다
const SNAP_DISTANCE: f32 = 3.0;
/// 멈춰 있을 때 이만큼 넘게 어긋나면 서버 위치로 천천히 맞춘다
const SETTLE_DISTANCE: f32 = 0.05;
/// 점프 입력을 이 시간 동안 계속 보낸다 (패킷이 하나 사라져도 점프가 먹히게)
const JUMP_LATCH_SECS: f32 = 0.15;

#[derive(Debug, Clone, PartialEq)]
pub enum NetState {
    Connecting,
    Connected { client_id: u32, players: usize },
    Rejected(String),
}

pub struct NetClient {
    endpoint: Endpoint,
    server: SocketAddr,
    name: String,
    pub state: NetState,
    since_hello: f32,
    last_heard: Instant,
    input_seq: u32,
    jump_latch: f32,
    my_id: Option<u64>,
    remotes: HashMap<u64, Entity>,
    bye_sent: bool,
}

impl NetClient {
    pub fn connect(server: SocketAddr, name: String) -> std::io::Result<Self> {
        let bind = if server.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        Ok(Self {
            endpoint: Endpoint::bind(bind)?,
            server,
            name,
            state: NetState::Connecting,
            since_hello: HELLO_INTERVAL,
            last_heard: Instant::now(),
            input_seq: 0,
            jump_latch: 0.0,
            my_id: None,
            remotes: HashMap::new(),
            bye_sent: false,
        })
    }

    pub fn server(&self) -> SocketAddr {
        self.server
    }

    pub fn say_goodbye(&mut self) {
        if matches!(self.state, NetState::Connected { .. }) && !self.bye_sent {
            self.endpoint.send(self.server, &ClientMsg::Bye.encode());
            self.bye_sent = true;
        }
    }

    fn send(&self, msg: &ClientMsg) {
        self.endpoint.send(self.server, &msg.encode());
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
                });
            }
        }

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
                        println!("[net] 접속 완료: #{client_id} (서버 {})", net.server);
                        if world_seed != terrive_shared::worldgen::WORLD_SEED {
                            eprintln!("[net] 경고: 서버 월드 시드가 다릅니다 ({world_seed})");
                        }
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
            for (_, e) in net.remotes.drain() {
                world.despawn(e);
            }
        }
    });
}

fn apply_snapshot(world: &mut World, net: &mut NetClient, s: &Snapshot) {
    world.resource_mut::<WorldClock>().set(s.day, s.time_of_day);

    for state in &s.entities {
        if Some(state.id) == net.my_id {
            reconcile_local(world, state);
        } else {
            update_remote(world, net, state);
        }
    }
    if let NetState::Connected { players, .. } = &mut net.state {
        *players = net.remotes.len() + 1;
    }
}

/// 내 캐릭터: 서버와 크게 어긋났을 때만 맞춘다
fn reconcile_local(world: &mut World, state: &EntityState) {
    let Some((e, _)) = world.query::<LocalPlayer>().next() else {
        return;
    };
    world.insert(e, CharacterLook::from_index(state.look));
    let moving = world
        .get::<MoveInput>(e)
        .is_some_and(|i| i.direction.length() > 0.01);
    let Some(t) = world.get_mut::<Transform>(e) else {
        return;
    };
    let error = (state.position - t.position).length();
    if error > SNAP_DISTANCE {
        t.position = state.position;
    } else if !moving && error > SETTLE_DISTANCE {
        t.position = t.position.lerp(state.position, 0.2);
    }
}

/// 다른 플레이어: 처음 보면 만들고, 이미 있으면 목표 위치만 갱신
fn update_remote(world: &mut World, net: &mut NetClient, state: &EntityState) {
    let motion = Motion {
        vertical_speed: state.vertical_speed,
        ground_speed: state.ground_speed,
        on_ground: state.on_ground,
    };
    let target = NetTarget {
        position: state.position,
        yaw: state.yaw,
        age: 0.0,
    };
    if let Some(&e) = net.remotes.get(&state.id) {
        if world.is_alive(e) {
            world.insert(e, target);
            world.insert(e, motion);
            world.insert(e, CharacterLook::from_index(state.look));
            return;
        }
    }
    let e = world.spawn_with((
        Transform::at(state.position).with_yaw(state.yaw),
        motion,
        target,
        WalkAnim::default(),
        CharacterLook::from_index(state.look),
        Remote { id: state.id },
    ));
    net.remotes.insert(state.id, e);
}

/// 내 입력을 서버로 보낸다
pub fn net_send(world: &mut World, dt: f32) {
    let Some(input) = world
        .query2::<LocalPlayer, MoveInput>()
        .map(|(_, _, i)| *i)
        .next()
    else {
        return;
    };
    let Some(net) = world.try_resource_mut::<NetClient>() else {
        return;
    };
    if !matches!(net.state, NetState::Connected { .. }) {
        return;
    }
    if input.jump {
        net.jump_latch = JUMP_LATCH_SECS;
    }
    let jump = net.jump_latch > 0.0;
    net.jump_latch = (net.jump_latch - dt).max(0.0);
    net.input_seq = net.input_seq.wrapping_add(1).max(1);
    net.send(&ClientMsg::Input {
        seq: net.input_seq,
        dir_x: input.direction.x,
        dir_z: input.direction.z,
        run: input.run,
        jump,
    });
}

/// 다른 플레이어를 서버 위치로 부드럽게 옮기고, 오래 소식 없는 플레이어는 지운다
pub fn remote_smoothing(world: &mut World, dt: f32) {
    let t = 1.0 - (-15.0 * dt).exp();
    let mut stale = Vec::new();
    for (e, transform, target) in world.query2_mut::<Transform, NetTarget>() {
        target.age += dt;
        if target.age > REMOTE_STALE_SECS {
            stale.push(e);
            continue;
        }
        transform.position = transform.position.lerp(target.position, t);
        transform.yaw = lerp_angle(transform.yaw, target.yaw, t);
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
