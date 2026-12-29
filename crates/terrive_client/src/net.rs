//! 클라이언트 네트워크: 접속, 스냅샷 반영, 다른 플레이어 보간.
//!
//! - 내 캐릭터: local.rs가 예측해서 움직이고, 여기서는 서버 결과가 오면 재조정만 부른다.
//! - 다른 플레이어: 받은 스냅샷을 보간 버퍼에 쌓고, 약 0.1초 과거 시점을 매끄럽게 이어 그린다.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::Instant;

use terrive_core::WorldClock;
use terrive_core::ecs::{Entity, World};
use terrive_net::secure::{SecureClient, SecureError, fingerprint};
use terrive_net::{Conditions, Endpoint};
use terrive_shared::PROTOCOL_VERSION;
use terrive_shared::avatar::resident_index;
use terrive_shared::components::{Action, InZone, Pose, Transform};
use terrive_shared::interpolation::{Sample, ServerClock};
use terrive_shared::map::ZoneId;
use terrive_shared::people;
use terrive_shared::prediction::{Body, Predictor};
use terrive_shared::profile::Progress;
use terrive_shared::protocol::{
    AskView, ClientMsg, EntityState, FriendView, MAX_NAME_CHARS, MAX_WHOIS, ServerMsg, Snapshot,
    TIMEOUT_SECS, TOKEN_LEN, clean_text,
};

use crate::actions::{ActionState, SIT_CONFIRM_SECS};
use crate::chat::ChatState;
use crate::components::{
    BUBBLE_SECS, CharacterLook, ChatBubble, DisplayName, Interpolated, LocalPlayer, LookTag, NetId,
    Remote, Resident, WalkAnim,
};
use crate::local::LocalSim;

const HELLO_INTERVAL: f32 = 0.5;
/// 이 시간 동안 스냅샷에 안 나온 다른 플레이어는 지운다
const REMOTE_STALE_SECS: f32 = 1.0;
/// 핑 계산용으로 기억하는 보낸 입력 수
const SENT_HISTORY: usize = 240;
/// 이름을 모르는 사람이 있으면 이 간격으로 물어본다
const WHOIS_INTERVAL: f32 = 1.0;
/// 요청(사기·쓰기)을 겹쳐 보내는 횟수
const REQUEST_COPIES: u8 = 3;

/// 서버가 알려 준 내 지갑과 가방
#[derive(Default)]
pub struct WalletView {
    pub coins: i64,
    pub items: Vec<(terrive_shared::items::ItemId, u32)>,
    /// 서버에서 한 번이라도 받았는지
    pub known: bool,
}

/// 서버가 알려 준 내 진행 (외형·안내·부탁·할 일·도감)
#[derive(Default)]
pub struct MeView {
    pub progress: Progress,
    pub known: bool,
}

/// 친구들과 기다리는 신청, 지금 있는 집의 방명록
#[derive(Default)]
pub struct SocialView {
    pub friends: Vec<FriendView>,
    pub asks: Vec<AskView>,
    pub notes: Option<(ZoneId, Vec<(String, String)>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NetState {
    Connecting,
    Connected { client_id: u64, players: usize },
    Rejected(String),
}

pub struct NetClient {
    endpoint: SecureClient,
    server: SocketAddr,
    /// 사용자가 적은 서버 주소 (서버 신원 키를 기억할 때 이름으로 쓴다)
    server_label: String,
    /// 처음 접속하는 서버라 키를 아직 기억하지 않았다
    learning_key: bool,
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
    whois_timer: f32,
    /// 모습이 바뀌어 다시 물어봐야 하는 사람들
    unknown: std::collections::HashSet<u64>,
    /// 요청 번호 (이 접속에서 늘어난다)
    last_request: u32,
    /// 겹쳐 보낼 요청과 남은 횟수
    requests: Vec<(ClientMsg, u8)>,
}

impl NetClient {
    pub fn connect(
        server: SocketAddr,
        server_label: String,
        trusted: Option<[u8; 32]>,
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
            endpoint: SecureClient::new(endpoint, server, trusted),
            server,
            server_label,
            learning_key: trusted.is_none(),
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
            whois_timer: 0.0,
            unknown: Default::default(),
            last_request: 0,
            requests: Vec::new(),
        })
    }

    pub fn server(&self) -> SocketAddr {
        self.server
    }

    /// 접속해서 내 캐릭터 상태를 한 번이라도 받았는지 (불러오기 화면을 걷을 때)
    pub fn synced(&self) -> bool {
        matches!(self.state, NetState::Connected { .. }) && self.my_last_tick > 0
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

    pub fn connected(&self) -> bool {
        matches!(self.state, NetState::Connected { .. })
    }

    /// 사기·쓰기 같은 요청: 새 번호를 붙여 몇 프레임에 걸쳐 겹쳐 보낸다 (서버가 번호로 중복을 거른다)
    pub fn request(&mut self, make: impl FnOnce(u32) -> ClientMsg) {
        self.last_request += 1;
        self.requests
            .push((make(self.last_request), REQUEST_COPIES));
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
            if net.learning_key
                && let Some(key) = net.endpoint.server_key()
            {
                net.learning_key = false;
                println!("[net] 처음 접속하는 서버: 키 지문 {}를 기억합니다", fingerprint(&key));
                if let Err(e) = crate::identity::remember_server_key(&net.server_label, &key) {
                    eprintln!("[net] 서버 키를 저장하지 못함: {e}");
                }
            }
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
                            let obstacles = std::mem::take(&mut sim.predictor.obstacles);
                            sim.predictor = Predictor::new(sim.predictor.body);
                            sim.predictor.obstacles = obstacles;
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
                ServerMsg::Chat { id, entity, text } => on_chat(world, net, id, entity, &text),
                ServerMsg::Wallet { coins, items } => {
                    let view = world.resource_mut::<WalletView>();
                    view.coins = coins;
                    view.items = items;
                    view.known = true;
                }
                ServerMsg::Work { today, working } => {
                    let view = world.resource_mut::<crate::hud::WorkView>();
                    view.today = today;
                    view.working = working;
                    view.known = true;
                }
                ServerMsg::Homes { entries } => {
                    world.resource_mut::<crate::home::HomeView>().neighbors = entries
                        .into_iter()
                        .map(|(id, name)| (id, clean_text(&name, MAX_NAME_CHARS)))
                        .collect();
                }
                ServerMsg::Decor {
                    zone,
                    owner,
                    pieces,
                } => crate::home::apply_decor(
                    world,
                    zone,
                    clean_text(&owner, MAX_NAME_CHARS),
                    pieces,
                ),
                ServerMsg::Garden { zone, plots } => {
                    let view = world.resource_mut::<crate::garden::GardenView>();
                    view.zone = Some(zone);
                    view.plots = plots;
                }
                ServerMsg::Race { next, elapsed_ms } => {
                    world
                        .resource_mut::<crate::race::RaceView>()
                        .receive(next, elapsed_ms);
                }
                ServerMsg::RaceBoard { entries } => {
                    world.resource_mut::<crate::race::RaceView>().board = entries
                        .into_iter()
                        .take(terrive_shared::race::LEADERBOARD)
                        .map(|(name, ms)| (clean_text(&name, MAX_NAME_CHARS), ms))
                        .collect();
                }
                ServerMsg::Fishing { state } => {
                    world.resource_mut::<crate::play::FishView>().state = state;
                }
                ServerMsg::Ground { items } => {
                    let zone = crate::systems::current_zone(world);
                    if let Some(view) = world.try_resource_mut::<crate::ground::GroundView>() {
                        view.receive(items, zone);
                    }
                }
                ServerMsg::Ball {
                    position,
                    velocity,
                    score,
                    ..
                } => world
                    .resource_mut::<crate::play::BallView>()
                    .receive(position, velocity, score),
                ServerMsg::Me { name, progress } => {
                    let me = world.query::<LocalPlayer>().map(|(e, _)| e).next();
                    if let Some(e) = me {
                        world.insert(e, DisplayName(clean_text(&name, MAX_NAME_CHARS)));
                    }
                    let view = world.resource_mut::<MeView>();
                    view.progress = progress;
                    view.known = true;
                }
                ServerMsg::Friends { friends, asks } => {
                    let view = world.resource_mut::<SocialView>();
                    view.friends = friends;
                    view.asks = asks;
                    for f in &mut view.friends {
                        f.name = clean_text(&f.name, MAX_NAME_CHARS);
                    }
                    for a in &mut view.asks {
                        a.name = clean_text(&a.name, MAX_NAME_CHARS);
                    }
                }
                ServerMsg::Notes { zone, entries } => {
                    world.resource_mut::<SocialView>().notes = Some((
                        zone,
                        entries
                            .into_iter()
                            .map(|(n, t)| {
                                (
                                    clean_text(&n, MAX_NAME_CHARS),
                                    clean_text(&t, terrive_shared::profile::MAX_NOTE_CHARS),
                                )
                            })
                            .collect(),
                    ));
                }
                ServerMsg::Whisper {
                    id,
                    name,
                    text,
                    mine,
                } => {
                    let chat = world.resource_mut::<ChatState>();
                    if chat.first_time(id) {
                        let name = clean_text(&name, MAX_NAME_CHARS);
                        let who = if mine {
                            format!("{name}에게 귓속말")
                        } else {
                            format!("{name}의 귓속말")
                        };
                        chat.add_line(&who, &text, mine);
                    }
                }
                ServerMsg::Notice { text } => {
                    if let Some(actions) = world.try_resource_mut::<ActionState>() {
                        actions.notify(text);
                    }
                }
                ServerMsg::Names { entries } => {
                    for (id, name, avatar) in entries {
                        if let Some(&e) = net.remotes.get(&id)
                            && world.is_alive(e)
                        {
                            world.insert(e, DisplayName(clean_text(&name, MAX_NAME_CHARS)));
                            // 도장이 맞지 않으면 묻는 사이에 또 바뀐 것: 다시 묻는다
                            let tag = world.get::<LookTag>(e).map_or(0, |t| t.0);
                            if tag as u16 == avatar.tag() {
                                world.insert(e, CharacterLook::from_avatar(avatar));
                                net.unknown.remove(&id);
                            }
                        }
                    }
                }
            }
        }

        // 겹쳐 보내는 요청
        if net.connected() {
            for (msg, left) in &mut net.requests {
                net.endpoint.send(net.server, &msg.encode());
                *left -= 1;
            }
            net.requests.retain(|(_, left)| *left > 0);
        } else {
            net.requests.clear();
        }

        // 이름을 모르는 사람이 보이면 물어본다
        if matches!(net.state, NetState::Connected { .. }) {
            net.whois_timer -= dt;
            if net.whois_timer <= 0.0 {
                net.whois_timer = WHOIS_INTERVAL;
                let ids: Vec<u64> = net
                    .remotes
                    .iter()
                    .filter(|(id, e)| {
                        world.is_alive(**e)
                            && (!world.has::<DisplayName>(**e) || net.unknown.contains(*id))
                    })
                    .map(|(id, _)| *id)
                    .take(MAX_WHOIS)
                    .collect();
                if !ids.is_empty() {
                    net.send(&ClientMsg::WhoIs { ids });
                }
            }
        }

        // 서버 신원 키가 기억과 다르다: 가짜 서버일 수 있으니 접속하지 않는다
        if let Some(SecureError::KeyMismatch { expected, got }) = net.endpoint.error()
            && !matches!(net.state, NetState::Rejected(_))
        {
            let reason = format!(
                "서버 키가 바뀌었습니다 (기억 {} / 지금 {}). 서버를 다시 설치한 게 확실하면 known_servers.txt에서 그 줄을 지우세요",
                fingerprint(expected),
                fingerprint(got)
            );
            eprintln!("[net] {reason}");
            net.state = NetState::Rejected(reason);
        }

        // 서버가 사라짐 → 다시 접속 시도
        if matches!(net.state, NetState::Connected { .. })
            && net.last_heard.elapsed().as_secs_f32() > TIMEOUT_SECS
        {
            eprintln!("[net] 서버 응답 없음. 다시 접속을 시도합니다.");
            net.state = NetState::Connecting;
            net.endpoint.reset();
            net.my_id = None;
            net.clock.reset();
            net.ping_ms = None;
            for (_, e) in net.remotes.drain() {
                world.despawn(e);
            }
        }
    });
}

fn on_chat(world: &mut World, net: &NetClient, id: u32, entity: u64, text: &str) {
    if !world.resource_mut::<ChatState>().first_time(id) {
        return;
    }
    let speaker = net
        .remotes
        .get(&entity)
        .copied()
        .filter(|e| world.is_alive(*e));
    let name = speaker
        .and_then(|e| world.get::<DisplayName>(e))
        .map_or_else(|| "누군가".to_string(), |n| n.0.clone());
    if let Some(e) = speaker {
        world.insert(
            e,
            ChatBubble {
                text: text.to_string(),
                remaining: BUBBLE_SECS,
            },
        );
    }
    world
        .resource_mut::<ChatState>()
        .add_line(&name, text, false);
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
        // 주민은 사람 수에 넣지 않는다
        *players = net
            .remotes
            .values()
            .filter(|e| !world.has::<Resident>(**e))
            .count()
            + 1;
    }
}

/// 내 캐릭터: 서버가 처리한 입력까지의 결과에서 다시 예측한다
fn reconcile_local(world: &mut World, ack: u32, state: &EntityState) {
    let player = world.query::<LocalPlayer>().map(|(e, _)| e).next();
    if let Some(e) = player {
        let avatar = world.resource::<MeView>().progress.avatar;
        world.insert(e, CharacterLook::from_avatar(avatar));
    }
    if let Some(sim) = world.try_resource_mut::<LocalSim>() {
        sim.reconcile(ack, Body::from_state(state));
    }
    // 앉으려 했는데 서버가 앉혀 주지 않는다: 다른 사람이 먼저 앉았다
    if let Some(actions) = world.try_resource_mut::<ActionState>()
        && matches!(actions.current, Action::Sit(_))
        && actions.elapsed > SIT_CONFIRM_SECS
        && state.pose != Pose::Sit
    {
        actions.set(Action::None);
        actions.notify("다른 사람이 앉아 있어요");
    }
}

/// 다른 플레이어: 처음 보면 만들고, 이미 있으면 보간 버퍼에 추가
fn update_remote(world: &mut World, net: &mut NetClient, tick: u32, state: &EntityState) {
    let sample = Sample {
        tick,
        position: state.position,
        yaw: state.yaw,
    };
    let motion = Body::from_state(state).motion;
    if let Some(&e) = net.remotes.get(&state.id)
        && world.is_alive(e)
    {
        if let Some(interp) = world.get_mut::<Interpolated>(e) {
            interp.buffer.push(sample);
            interp.age = 0.0;
        }
        world.insert(e, motion);
        world.insert(e, InZone(state.zone));
        world.insert(e, state.pose);
        // 모습이 바뀌었다: 새 모습을 물어본다 (올 때까지 옛 모습 그대로)
        if world.get::<LookTag>(e).is_none_or(|t| t.0 != state.look) {
            world.insert(e, LookTag(state.look));
            net.unknown.insert(state.id);
            net.whois_timer = 0.0;
        }
        return;
    }
    let mut interp = Interpolated::default();
    interp.buffer.push(sample);
    let e = world.spawn_with((
        Transform::at(state.position).with_yaw(state.yaw),
        motion,
        interp,
        WalkAnim::default(),
        LookTag(state.look),
        Remote,
        InZone(state.zone),
    ));
    world.insert(e, state.pose);
    world.insert(e, NetId(state.id));
    if let Some(i) = resident_index(state.look) {
        world.insert(e, Resident(i));
        if let Some(r) = people::ALL.get(i as usize) {
            world.insert(e, CharacterLook::from_avatar(r.avatar));
        }
    } else {
        // 모습을 알게 될 때까지는 그리지 않는다
        net.unknown.insert(state.id);
        net.whois_timer = 0.0;
    }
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
        let remotes = &net.remotes;
        net.unknown.retain(|id| remotes.contains_key(id));
    }
}
