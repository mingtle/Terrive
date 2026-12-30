//! 서버 게임 상태: 접속 관리, 입력 반영, 시뮬레이션, 스냅샷 전송, 저장.

mod garden;
mod ground;
mod home;
mod people;
mod play;
mod profile;
mod race;
mod social;

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::time::Instant;

use terrive_core::WorldClock;
use terrive_core::ecs::{Entity, World};
use terrive_core::sha256::sha256;
use terrive_math::Vec3;
use terrive_net::secure::SecureServer;
use terrive_shared::avatar::Avatar;
use terrive_shared::components::{Action, InZone, Motion, MoveInput, Mover, Transform};
use terrive_shared::daily::Task;
use terrive_shared::guide::{self, Guide};
use terrive_shared::home::DecorPiece;
use terrive_shared::items::{self, Inventory, ItemId, format_coins, object_particle};
use terrive_shared::map::{
    OUTDOOR, SHOP_REACH, SharedMap, WorldMap, ZoneKind, home_zone_of, horizontal_distance, is_home,
};
use terrive_shared::movement::movement_system;
use terrive_shared::protocol::{
    self, ClientMsg, EntityState, InputFrame, MAX_CHAT_CHARS, MAX_NAME_CHARS, MAX_PLAYERS,
    MAX_WHOIS, ServerMsg, TIMEOUT_SECS, clean_text,
};
use terrive_shared::work::{self, WorkDay, format_clock, format_duration};
use terrive_shared::{PROTOCOL_VERSION, SNAPSHOT_EVERY, TICK_RATE, worldgen};
use terrive_store::{
    Account, CharacterRecord, Job, Store, StoreWorker, WalletRecord, WorkDayRecord, WorldRecord,
};

/// 클라이언트별로 쌓아 두는 입력 최대 수 (0.5초). 넘치면 오래된 것부터 버린다.
const MAX_QUEUED_INPUTS: usize = 30;
/// 입력이 이 틱 수보다 오래 끊기면 손을 뗀 것으로 보고 멈춘 입력으로 움직인다(중력 등).
/// 그 전까지는 입력이 올 때까지 기다린다: 예측한 클라이언트와 결과를 정확히 맞추기 위해.
const STARVE_TICKS: u32 = 15;
/// 접속 중인 캐릭터와 월드 시각을 이 틱마다 저장한다 (10초). 서버가 갑자기 꺼져도 잃는 건 최대 10초.
const AUTOSAVE_TICKS: u32 = TICK_RATE * 10;
/// 바깥에서는 이 거리 안의 존재만 알려준다 (실내는 같은 방이면 모두)
const INTEREST_RADIUS: f32 = 70.0;
/// 바깥에서 말이 들리는 거리 (실내는 같은 방이면 모두)
pub const CHAT_RADIUS: f32 = 30.0;
/// 한 사람이 말을 이 틱 간격보다 자주 하면 무시한다 (도배 방지)
const CHAT_COOLDOWN_TICKS: u32 = TICK_RATE / 3;
/// 말을 처음 보낸 뒤 이만큼 지나서 한 번 더 보낸다 (패킷 손실 대비)
const CHAT_ECHO_TICKS: u32 = 3;
/// 지갑 내용을 이 틱마다 다시 보낸다 (바뀔 때 보낸 패킷이 사라졌을 때 대비)
const WALLET_RESEND_TICKS: u32 = TICK_RATE * 2;

/// 서버 쪽 플레이어 정보
#[derive(Debug, Clone, Copy)]
struct PlayerLook(Avatar, u32);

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
    /// 마지막으로 처리한 동작 (입력이 끊겼을 때 유지)
    last_action: Action,
    /// 마지막 입력 (소식이 끊겨도 자세와 시선은 그대로 둔다)
    last_input: MoveInput,
    /// 받은 채팅 중 가장 최근 순번 (중복 제거용)
    last_chat_seq: u32,
    last_chat_tick: Option<u32>,
    /// 지갑과 가방 (바뀔 때마다 바로 저장한다)
    wallet: Inventory,
    /// 처리한 사기·쓰기 요청 중 가장 최근 번호 (중복 제거용)
    last_request: u32,
    /// 오늘 근무 기록
    work: WorkDay,
    /// 지난 틱에 회사 안에 있었는지 (들어오고 나가는 순간을 알기 위해)
    in_office: bool,
    /// 지금 일하는 중인지
    working: bool,
    /// 집에서 나가면 돌아갈 곳 (들어온 집 입구)
    return_to: Vec3,
    /// 낚싯대를 드리운 상태
    cast: Option<play::Cast>,
    /// 축제 중 광장에서 춤춘 게임 시간 (지급 단위로 쌓는다)
    festival_seconds: f64,
    /// 달리는 중인 경주
    race: Option<race::RaceRun>,
    /// 달리기 가장 빠른 기록 (밀리초)
    race_best: Option<u32>,
}

/// 한 번 더 보낼 말
struct ChatEcho {
    due: u32,
    speaker: Entity,
    msg: ServerMsg,
}

/// 저장소에서 계정을 불러오는 중인 접속 요청
struct PendingLogin {
    addr: SocketAddr,
    requested: Instant,
}

pub struct Server {
    endpoint: SecureServer,
    world: World,
    clients: HashMap<SocketAddr, Client>,
    store: StoreWorker,
    pending: HashMap<u64, PendingLogin>,
    next_ticket: u64,
    tick: u32,
    next_chat_id: u32,
    chat_echoes: Vec<ChatEcho>,
    /// 계정별 집에 놓인 가구 (접속한 적 있는 사람의 것을 기억한다)
    homes: HashMap<u64, Vec<DecorPiece>>,
    /// 계정별 집 화분
    gardens: HashMap<u64, [terrive_shared::garden::Plot; terrive_shared::garden::PLOTS]>,
    /// 집주인 이름 (집에 손님만 남아 있을 때도 보여 주려고)
    home_owner_names: HashMap<u64, String>,
    rng: terrive_core::Rng,
    /// 운동장 공과 점수 (서쪽 팀, 동쪽 팀)
    ball: terrive_shared::play::Ball,
    score: (u16, u16),
    field_idle_ticks: u32,
    festival_was_on: bool,
    /// 계정별 오늘 축제에서 받은 코인 (날짜, 금액)
    festival_earned: HashMap<u64, (u64, i64)>,
    /// 달리기 순위표 (계정, 이름, 밀리초), 빠른 순
    race_board: Vec<(u64, String, u32)>,
    /// 계정별 진행 기록 (접속한 적 있는 사람의 것을 기억한다: 없을 때도 방명록을 남길 수 있게)
    profiles: HashMap<u64, terrive_shared::profile::Profile>,
    /// 대답을 기다리는 친구 신청과 초대
    asks: Vec<social::Ask>,
    /// 마을 주민
    residents: Vec<people::Walker>,
    /// 누가 이름을 바꿨다: 모두에게 이름을 다시 알린다
    names_changed: bool,
    /// 계정별 오늘 공차기로 받은 코인 (날짜, 금액)
    goal_earned: HashMap<u64, (u64, i64)>,
    /// 바닥에 놓인 물건
    ground: Vec<ground::Dropped>,
    next_ground_id: u32,
}

impl Server {
    /// 저장소에서 월드 상태(시각)를 불러오고, 이후 저장 작업은 별도 스레드로 넘긴다.
    pub fn new(endpoint: SecureServer, mut store: Box<dyn Store>) -> Self {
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
        let festival_was_on = terrive_shared::play::festival_on(clock.hour());
        let race_board = match store.race_leaders(terrive_shared::race::LEADERBOARD) {
            Ok(rows) => rows
                .into_iter()
                .map(|r| (r.account, r.name, r.ms))
                .collect(),
            Err(e) => {
                eprintln!("[server] 달리기 순위표를 불러오지 못함: {e}");
                Vec::new()
            }
        };
        world.insert_resource(clock);

        let map = WorldMap::shared();
        println!(
            "[server] 지도: 구역 {}곳, 문 {}개, 가게 {}곳",
            map.zones.len(),
            map.zones.iter().map(|z| z.doors.len()).sum::<usize>(),
            map.shops.len()
        );
        world.insert_resource::<SharedMap>(map);
        // 집에 놓인 가구처럼 지도 밖에서 더해지는 장애물
        world.insert_resource(terrive_shared::movement::ZoneObstacles::default());

        Self {
            endpoint,
            world,
            clients: HashMap::new(),
            store: StoreWorker::start(store),
            pending: HashMap::new(),
            next_ticket: 1,
            tick: 0,
            next_chat_id: 1,
            chat_echoes: Vec::new(),
            homes: HashMap::new(),
            gardens: HashMap::new(),
            home_owner_names: HashMap::new(),
            rng: terrive_core::Rng::new(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(7, |d| d.as_nanos() as u64),
            ),
            ball: Default::default(),
            score: (0, 0),
            field_idle_ticks: 0,
            festival_was_on,
            festival_earned: HashMap::new(),
            race_board,
            profiles: HashMap::new(),
            asks: Vec::new(),
            residents: Vec::new(),
            names_changed: false,
            goal_earned: HashMap::new(),
            ground: Vec::new(),
            next_ground_id: 1,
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
            ClientMsg::Chat { seq, text } => self.on_chat(from, seq, &text),
            ClientMsg::WhoIs { ids } => self.on_whois(from, &ids),
            ClientMsg::Buy {
                request,
                shop,
                item,
                count,
            } => self.on_buy(from, request, shop, item, count as u32),
            ClientMsg::UseItem { request, item } => self.on_use(from, request, item),
            ClientMsg::EnterHome { request, host } => self.on_enter_home(from, request, host),
            ClientMsg::LeaveHome { request } => self.on_leave_home(from, request),
            ClientMsg::ListHomes => self.on_list_homes(from),
            ClientMsg::PickUp { request, piece } => self.on_pickup(from, request, piece),
            ClientMsg::Reel { request } => self.on_reel(from, request),
            ClientMsg::Tend { request, slot } => self.on_tend(from, request, slot),
            ClientMsg::Race { request } => self.on_race(from, request),
            ClientMsg::Drop {
                request,
                item,
                count,
            } => self.on_drop(from, request, item, count),
            ClientMsg::Take { request, id } => self.on_take(from, request, id),
            ClientMsg::SetLook {
                request,
                name,
                avatar,
            } => self.on_set_look(from, request, &name, avatar),
            ClientMsg::Talk { request, entity } => self.on_talk(from, request, entity),
            ClientMsg::Social { request, op, who } => self.on_social(from, request, op, who),
            ClientMsg::Whisper { request, to, text } => self.on_whisper(from, request, to, &text),
            ClientMsg::WriteNote { request, text } => self.on_write_note(from, request, &text),
            ClientMsg::GiveUp { request, guide } => self.on_give_up(from, request, guide),
        }
    }

    /// 새 요청이면 true (겹쳐 보낸 같은 요청은 한 번만 처리)
    fn fresh_request(&mut self, from: SocketAddr, request: u32) -> bool {
        match self.clients.get_mut(&from) {
            Some(c) if request > c.last_request => {
                c.last_request = request;
                true
            }
            _ => false,
        }
    }

    fn on_buy(
        &mut self,
        from: SocketAddr,
        request: u32,
        shop_index: u16,
        item: ItemId,
        count: u32,
    ) {
        if !self.fresh_request(from, request) || !(1..=items::MAX_STACK).contains(&count) {
            return;
        }
        // "커피를", 여럿이면 "커피 3개를"
        let many = |name: &str| match count {
            1 => format!("{name}{}", object_particle(name)),
            n => format!("{name} {n}개를"),
        };
        let map = self.world.resource::<SharedMap>().clone();
        let Some(c) = self.clients.get(&from) else {
            return;
        };
        let entity = c.entity;
        let notice = |text: String| ServerMsg::Notice { text };
        let Some(shop) = map.shop(shop_index) else {
            return;
        };
        let near =
            self.world.get::<Transform>(entity).is_some_and(|t| {
                horizontal_distance(t.position, shop.position) <= SHOP_REACH + 0.5
            }) && self
                .world
                .get::<InZone>(entity)
                .copied()
                .unwrap_or_default()
                .0
                == shop.zone;
        if !near {
            self.send(from, &notice(format!("{}에서 너무 멀어요", shop.name)));
            return;
        }
        if let Some(&(_, price)) = shop.buys.iter().find(|(i, _)| *i == item) {
            let name = items::item(item).map_or("물건", |d| d.name);
            let c = self.clients.get_mut(&from).expect("위에서 확인함");
            let price = price * count as i64;
            if c.wallet.remove(item, count) {
                c.wallet.earn(price);
                self.wallet_changed(from);
                let text = format!("{} 팔았어요 (+{}코인)", many(name), format_coins(price));
                self.send(from, &notice(text));
            } else {
                let text = format!("{} 갖고 있지 않아요", many(name));
                self.send(from, &notice(text));
            }
            return;
        }
        let Some(&(_, price)) = shop.stock.iter().find(|(i, _)| *i == item) else {
            return;
        };
        let Some(def) = items::item(item) else {
            return;
        };
        let price = price * count as i64;
        let c = self.clients.get_mut(&from).expect("위에서 확인함");
        let result = if !c.wallet.can_add(item, count) {
            Err("가방이 가득 찼어요".to_string())
        } else if !c.wallet.pay(price) {
            Err(format!(
                "코인이 모자라요 ({}코인 필요)",
                format_coins(price)
            ))
        } else {
            c.wallet.add(item, count);
            Ok(format!(
                "{} 샀어요 (-{}코인)",
                many(def.name),
                format_coins(price)
            ))
        };
        match result {
            Ok(text) => {
                println!("[shop] {} → {} {count}개 ({price}코인)", c.name, def.name);
                self.wallet_changed(from);
                self.send(from, &notice(text));
                if def.furniture.is_some() {
                    self.guide_event(from, Guide::Buy);
                }
            }
            Err(text) => self.send(from, &notice(text)),
        }
    }

    fn on_use(&mut self, from: SocketAddr, request: u32, item: ItemId) {
        if !self.fresh_request(from, request) {
            return;
        }
        let Some(def) = items::item(item) else {
            return;
        };
        if self.try_plant(from, item) || self.try_place(from, item) || self.try_wear(from, item) {
            return;
        }
        // 입지 못하는 옷과 전해 줄 꾸러미는 써도 없어지지 않는다
        if terrive_shared::avatar::wearable(item) || item == items::PARCEL {
            self.notice(from, def.use_text);
            return;
        }
        let Some(c) = self.clients.get_mut(&from) else {
            return;
        };
        if c.wallet.remove(item, 1) {
            self.wallet_changed(from);
            self.send(
                from,
                &ServerMsg::Notice {
                    text: def.use_text.into(),
                },
            );
            if item == items::COFFEE {
                self.did(from, Task::Coffee, 1);
            }
        } else {
            self.send(
                from,
                &ServerMsg::Notice {
                    text: format!("{}{} 갖고 있지 않아요", def.name, object_particle(def.name)),
                },
            );
        }
    }

    /// 지갑이 바뀌었다: 바로 저장하고 알려준다
    fn wallet_changed(&self, addr: SocketAddr) {
        let Some(c) = self.clients.get(&addr) else {
            return;
        };
        self.store.submit(Job::SaveWallet {
            account: c.id,
            wallet: WalletRecord {
                coins: c.wallet.coins,
                items: c.wallet.items.clone(),
            },
        });
        self.send(addr, &wallet_msg(c));
    }

    fn on_chat(&mut self, from: SocketAddr, seq: u32, text: &str) {
        let tick = self.tick;
        let Some(c) = self.clients.get_mut(&from) else {
            return;
        };
        if seq <= c.last_chat_seq {
            return; // 겹쳐 보낸 같은 말
        }
        c.last_chat_seq = seq;
        if c.last_chat_tick
            .is_some_and(|t| tick.wrapping_sub(t) < CHAT_COOLDOWN_TICKS)
        {
            return;
        }
        let text = clean_text(text, MAX_CHAT_CHARS);
        if text.is_empty() {
            return;
        }
        c.last_chat_tick = Some(tick);
        println!("[chat] {}: {text}", c.name);
        let speaker = c.entity;
        let msg = ServerMsg::Chat {
            id: self.next_chat_id,
            entity: speaker.to_bits(),
            text,
        };
        self.next_chat_id = self.next_chat_id.wrapping_add(1).max(1);
        self.send_to_listeners(speaker, &msg);
        self.chat_echoes.push(ChatEcho {
            due: tick.wrapping_add(CHAT_ECHO_TICKS),
            speaker,
            msg,
        });
    }

    /// 말한 사람과 같은 구역에서 들을 수 있는 거리에 있는 사람들 (말한 사람 제외)
    fn send_to_listeners(&self, speaker: Entity, msg: &ServerMsg) {
        let Some(origin) = self.world.get::<Transform>(speaker).map(|t| t.position) else {
            return;
        };
        let zone = self
            .world
            .get::<InZone>(speaker)
            .copied()
            .unwrap_or_default();
        let indoor = self
            .world
            .resource::<SharedMap>()
            .zone(zone.0)
            .is_some_and(|z| z.kind == ZoneKind::Indoor);
        let bytes = msg.encode();
        for (addr, c) in &self.clients {
            if c.entity == speaker {
                continue;
            }
            let Some(t) = self.world.get::<Transform>(c.entity) else {
                continue;
            };
            let same_zone = self
                .world
                .get::<InZone>(c.entity)
                .copied()
                .unwrap_or_default()
                == zone;
            if same_zone && (indoor || (t.position - origin).length() <= CHAT_RADIUS) {
                self.endpoint.send(*addr, &bytes);
            }
        }
    }

    /// 모두에게 접속한 사람들의 이름을 알린다
    fn send_all_names(&self) {
        let all: Vec<(u64, String, Avatar)> = self
            .clients
            .values()
            .map(|c| (c.entity.to_bits(), c.name.clone(), self.look_of(c.entity)))
            .collect();
        for entries in all.chunks(MAX_WHOIS) {
            let msg = ServerMsg::Names {
                entries: entries.to_vec(),
            };
            for addr in self.clients.keys() {
                self.send(*addr, &msg);
            }
        }
    }

    fn look_of(&self, e: Entity) -> Avatar {
        self.world
            .get::<PlayerLook>(e)
            .map_or(Avatar::default(), |l| l.0)
    }

    fn on_whois(&self, from: SocketAddr, ids: &[u64]) {
        if !self.clients.contains_key(&from) {
            return;
        }
        let entries: Vec<(u64, String, Avatar)> = ids
            .iter()
            .take(MAX_WHOIS)
            .filter_map(|&id| {
                self.clients
                    .values()
                    .find(|c| c.entity.to_bits() == id)
                    .map(|c| (id, c.name.clone(), self.look_of(c.entity)))
                    .or_else(|| {
                        let i = self
                            .residents
                            .iter()
                            .position(|w| w.entity.to_bits() == id)?;
                        let r = &terrive_shared::people::ALL[i];
                        Some((id, r.name.to_string(), r.avatar))
                    })
            })
            .collect();
        if !entries.is_empty() {
            self.send(from, &ServerMsg::Names { entries });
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
            name: clean_text(&name, MAX_NAME_CHARS),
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
        let map = self.world.resource::<SharedMap>().clone();
        let (record, is_new) = match account.character {
            // 지도가 바뀌어 없어진 구역이면 바깥 시작 지점으로
            // 남의 집에서 나갔으면 바깥 집 입구에서 시작
            Some(c) if is_home(c.zone) && c.zone != home_zone_of(id) => (
                CharacterRecord {
                    zone: OUTDOOR,
                    position: map.house_entrances.first().copied().unwrap_or(Vec3::ZERO),
                    ..c
                },
                false,
            ),
            Some(c) if map.zone(c.zone).is_none() => (
                CharacterRecord {
                    zone: OUTDOOR,
                    position: Vec3::ZERO,
                    ..c
                },
                false,
            ),
            Some(c) => (c, false),
            None => {
                // 새 캐릭터: 시작 지점 근처에 겹치지 않게 둥글게 배치
                let angle = id as f32 * 2.399; // 황금각
                let spawn = Vec3::new(angle.cos(), 0.0, angle.sin()) * (1.5 + (id % 4) as f32);
                (
                    CharacterRecord {
                        zone: OUTDOOR,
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
        self.load_profile(id, account.profile.as_deref());
        let avatar = self.profiles[&id].me.avatar;
        let entity = self.world.spawn_with((
            Transform::at(record.position).with_yaw(record.yaw),
            Mover::default(),
            Motion {
                on_ground: record.position.y <= 0.0,
                ..Default::default()
            },
            PlayerLook(avatar, avatar.tag() as u32),
            InZone(record.zone),
        ));
        // 지갑: 처음이면 시작 돈과 선물, 아니면 저장된 것을 정리해서
        let (wallet, new_wallet) = match &account.wallet {
            Some(w) => (
                Inventory {
                    coins: w.coins,
                    items: w.items.clone(),
                }
                .sanitized(),
                false,
            ),
            None => (Inventory::starting(), true),
        };
        // 오늘 근무 기록이 있으면 이어서
        let today = self.clock().day();
        let work = match account.last_work_day {
            Some(w) if w.day == today => WorkDay {
                day: w.day,
                clock_in: w.clock_in,
                clock_out: w.clock_out,
                worked_seconds: w.worked_seconds,
                earned: w.earned,
            },
            _ => WorkDay::new(today),
        };
        let name = clean_text(&account.name, MAX_NAME_CHARS);
        let name = if name.is_empty() {
            format!("손님{id}")
        } else {
            name
        };
        println!(
            "[server] 접속: 계정 {id} {name} ({addr}){}",
            if is_new { " · 새 캐릭터" } else { "" }
        );
        // 집 가구: 처음 들어온 사람이면 저장소에서 읽은 것을 정리해서 기억한다
        self.homes.entry(id).or_insert_with(|| {
            let mut pieces: Vec<DecorPiece> = account
                .home
                .iter()
                .filter(|d| items::item(d.item).is_some_and(|i| i.furniture.is_some()))
                .take(terrive_shared::home::MAX_DECOR)
                .map(|d| DecorPiece {
                    id: d.id,
                    item: d.item,
                    x: d.x,
                    z: d.z,
                    yaw: d.yaw,
                })
                .collect();
            pieces.dedup_by_key(|p| p.id);
            pieces
        });
        self.home_owner_names.insert(id, name.clone());
        self.refresh_obstacles(id);
        self.load_garden(id, &account.garden);
        let client = Client {
            id,
            entity,
            name,
            last_heard: Instant::now(),
            last_received_seq: 0,
            ack: 0,
            inputs: VecDeque::new(),
            starved: 0,
            last_action: Action::None,
            last_input: MoveInput::default(),
            last_chat_seq: 0,
            last_chat_tick: None,
            wallet,
            last_request: 0,
            work,
            in_office: false,
            working: false,
            return_to: map.house_entrances.first().copied().unwrap_or(Vec3::ZERO),
            cast: None,
            festival_seconds: 0.0,
            race: None,
            race_best: account.race_best,
        };
        let welcome = welcome(&client);
        self.clients.insert(addr, client);
        self.send(addr, &welcome);
        if new_wallet {
            self.wallet_changed(addr);
        } else if let Some(c) = self.clients.get(&addr) {
            self.send(addr, &wallet_msg(c));
        }
        if let Some(c) = self.clients.get(&addr) {
            self.send(addr, &work_msg(c));
        }
        self.send(addr, &self.race_board_msg());
        self.send_me(addr);
        self.send_friends(addr);
    }

    fn character_record(&self, c: &Client) -> Option<CharacterRecord> {
        let t = self.world.get::<Transform>(c.entity)?;
        let zone = self
            .world
            .get::<InZone>(c.entity)
            .copied()
            .unwrap_or_default();
        Some(CharacterRecord {
            zone: zone.0,
            // 공중에서 나가면 땅에서 다시 시작
            position: Vec3::new(t.position.x, 0.0, t.position.z),
            yaw: t.yaw,
            // 외형은 진행 기록에 있다 (이 칸은 옛 저장 형식)
            look: 0,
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
            self.endpoint.forget(addr);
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

        if self.tick.is_multiple_of(WALLET_RESEND_TICKS) {
            for (addr, c) in &self.clients {
                self.send(*addr, &wallet_msg(c));
                self.send(*addr, &work_msg(c));
                self.send_ground(*addr);
                self.send_me(*addr);
                self.send_friends(*addr);
            }
            self.resend_decor();
            self.expire_ground();
            self.expire_asks();
        }

        if self.tick.is_multiple_of(TICK_RATE) {
            self.update_profiles();
        }
        if std::mem::take(&mut self.names_changed) {
            self.send_all_names();
        }

        // 말 한 번 더 보내기
        let tick = self.tick;
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.chat_echoes)
            .into_iter()
            .partition(|e| tick.wrapping_sub(e.due) < u32::MAX / 2);
        self.chat_echoes = later;
        for echo in due {
            self.send_to_listeners(echo.speaker, &echo.msg);
        }

        // 이미 누가 앉아 있는 자리 (자리 하나에 한 사람)
        let mut seated: HashMap<u16, Entity> = HashMap::new();
        for (e, m) in self.world.query::<Motion>() {
            if let Action::Sit(seat) = m.action {
                seated.insert(seat, e);
            }
        }
        let mut claimed: HashSet<u16> = HashSet::new();

        // 클라이언트마다 입력 하나씩. 입력이 없으면 이번 틱은 그 캐릭터를 움직이지 않는다.
        for c in self.clients.values_mut() {
            match c.inputs.pop_front() {
                Some(frame) => {
                    c.ack = frame.seq;
                    c.starved = 0;
                    let mut input = frame.to_input();
                    if let Action::Sit(seat) = input.action {
                        let someone_else = seated.get(&seat).is_some_and(|&e| e != c.entity);
                        if someone_else || !claimed.insert(seat) {
                            input.action = Action::None;
                        }
                    }
                    c.last_action = input.action;
                    c.last_input = input;
                    self.world.insert(c.entity, input);
                }
                None => {
                    c.starved += 1;
                    if c.starved > STARVE_TICKS {
                        // 손을 뗀 것으로 본다. 하던 동작(앉기 등)은 유지한다.
                        if let Action::Sit(seat) = c.last_action {
                            claimed.insert(seat);
                        }
                        self.world.insert(
                            c.entity,
                            MoveInput {
                                action: c.last_action,
                                direction: Vec3::ZERO,
                                run: false,
                                jump: false,
                                ..c.last_input
                            },
                        );
                    } else {
                        if let Action::Sit(seat) = c.last_action {
                            claimed.insert(seat);
                        }
                        self.world.remove::<MoveInput>(c.entity);
                    }
                }
            }
        }

        self.world.resource_mut::<WorldClock>().advance(dt as f64);
        self.update_residents();
        movement_system(&mut self.world, dt);
        self.update_work(dt);
        self.update_play(dt);
        self.update_race();
    }

    /// 출근·퇴근 기록과 근무 시간, 시급 지급
    fn update_work(&mut self, dt: f32) {
        let clock = self.clock();
        let (day, hour) = (clock.day(), clock.hour());
        let minute = (clock.time_of_day() / 60.0) as u16;
        let game_seconds = dt as f64 * terrive_shared::TIME_SCALE;
        let map = self.world.resource::<SharedMap>().clone();
        let addrs: Vec<SocketAddr> = self.clients.keys().copied().collect();
        for addr in addrs {
            let Some(c) = self.clients.get_mut(&addr) else {
                continue;
            };
            let entity = c.entity;
            let mut notices: Vec<String> = Vec::new();
            let mut changed = false;
            let mut paid = 0;
            let guide = self.profiles.get(&c.id).map_or(Guide::Done, |p| p.me.guide);
            let mut hours_done = 0;

            if c.work.day != day {
                c.work = WorkDay::new(day);
                changed = true;
            }
            let in_office = self
                .world
                .get::<InZone>(entity)
                .copied()
                .unwrap_or_default()
                .0
                == terrive_shared::map::OFFICE;
            if in_office
                && c.work.clock_in.is_none()
                && (hour >= work::CLOCK_IN_FROM_HOUR || guide.working())
            {
                c.work.clock_in = Some(minute);
                changed = true;
                notices.push(if c.work.late() {
                    format!("출근했어요 ({}) · 지각이에요!", format_clock(minute))
                } else {
                    format!("출근했어요 ({})", format_clock(minute))
                });
            } else if in_office && !c.in_office && c.work.clock_out.take().is_some() {
                changed = true;
                notices.push("다시 회사에 들어왔어요".into());
            }
            if !in_office && c.in_office && c.work.clock_in.is_some() {
                c.work.clock_out = Some(minute);
                changed = true;
                notices.push(format!(
                    "퇴근했어요 ({}) · 오늘 {} 일하고 {}코인 받았어요",
                    format_clock(minute),
                    format_duration(c.work.worked_seconds),
                    format_coins(c.work.earned)
                ));
            }
            c.in_office = in_office;

            // 근무 시간에 일하는 자리(책상·회의)에 앉아 있으면 일한다
            let seat = self
                .world
                .get::<Motion>(entity)
                .and_then(|m| match m.action {
                    Action::Sit(i) => map.seat(i),
                    _ => None,
                });
            let working = in_office
                && (work::is_work_hour(hour) || guide.working())
                && seat.is_some_and(|s| s.kind.is_work());
            if working {
                let hours_before = c.work.worked_seconds / 3600;
                paid = c.work.add_work(game_seconds);
                if paid > 0 {
                    c.wallet.earn(paid);
                    changed = true;
                }
                let hours = c.work.worked_seconds / 3600;
                if hours > hours_before {
                    hours_done = (hours - hours_before) as u16;
                    notices.push(format!(
                        "오늘 {hours}시간 일했어요 · 오늘 번 돈 {}코인",
                        format_coins(c.work.earned)
                    ));
                }
            }
            if working != c.working {
                c.working = working;
                changed = true;
            }

            let first_pay = working && c.work.worked_seconds >= guide::FIRST_PAY_SECONDS;
            if changed {
                self.store.submit(Job::SaveWorkDay {
                    account: c.id,
                    work: work_record(&c.work),
                });
                let msg = work_msg(c);
                self.send(addr, &msg);
            }
            if paid > 0 {
                self.wallet_changed(addr);
            }
            for text in notices {
                self.send(addr, &ServerMsg::Notice { text });
            }
            if in_office {
                self.guide_event(addr, Guide::ClockIn);
            }
            if first_pay {
                self.guide_event(addr, Guide::Work);
            }
            if hours_done > 0 {
                self.did(addr, Task::Work, hours_done);
            }
        }
    }

    /// 스냅샷을 보낼 틱인지
    pub fn snapshot_due(&self) -> bool {
        self.tick.is_multiple_of(SNAPSHOT_EVERY)
    }

    /// 모든 클라이언트에게 현재 상태를 보낸다
    pub fn broadcast(&self) {
        let ball = self.ball_msg();
        let states: Vec<EntityState> = self
            .world
            .query2::<Transform, Motion>()
            .filter_map(|(e, t, m)| {
                let look = self.world.get::<PlayerLook>(e)?;
                let zone = self.world.get::<InZone>(e).copied().unwrap_or_default();
                Some(EntityState {
                    id: e.to_bits(),
                    zone: zone.0,
                    position: t.position,
                    yaw: t.yaw,
                    vertical_speed: m.vertical_speed,
                    ground_speed: m.ground_speed,
                    velocity: m.velocity,
                    jump_buffer: m.jump_buffer,
                    climb: m.climb,
                    on_ground: m.on_ground,
                    look: look.1,
                    pose: m.action.pose(),
                    stance: m.stance,
                    look_at: m.look,
                    face_look: m.face_look,
                    lean: m.lean,
                    vault: m.vault,
                })
            })
            .collect();
        let map = self.world.resource::<SharedMap>();
        let clock = self.clock();
        for (addr, c) in &self.clients {
            let Some(me) = states.iter().find(|s| s.id == c.entity.to_bits()) else {
                continue;
            };
            let indoor = map
                .zone(me.zone)
                .is_some_and(|z| z.kind == ZoneKind::Indoor);
            // 관심 영역: 같은 구역이면서 (실내거나) 가까운 존재만. 내 캐릭터는 항상 맨 앞에.
            let mut visible = vec![*me];
            visible.extend(states.iter().filter(|s| {
                s.id != me.id
                    && s.zone == me.zone
                    && (indoor || (s.position - me.position).length() <= INTEREST_RADIUS)
            }));
            for packet in protocol::split_snapshot(
                self.tick,
                clock.day(),
                clock.time_of_day(),
                c.ack,
                &visible,
            ) {
                self.endpoint.send(*addr, &packet);
            }
            if me.zone == OUTDOOR {
                self.send(*addr, &ball);
            }
        }
    }

    fn send(&self, to: SocketAddr, msg: &ServerMsg) {
        self.endpoint.send(to, &msg.encode());
    }
}

fn work_msg(c: &Client) -> ServerMsg {
    ServerMsg::Work {
        today: c.work,
        working: c.working,
    }
}

fn work_record(w: &WorkDay) -> WorkDayRecord {
    WorkDayRecord {
        day: w.day,
        clock_in: w.clock_in,
        clock_out: w.clock_out,
        worked_seconds: w.worked_seconds,
        earned: w.earned,
    }
}

fn wallet_msg(c: &Client) -> ServerMsg {
    ServerMsg::Wallet {
        coins: c.wallet.coins,
        items: c.wallet.items.clone(),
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
    use terrive_net::secure::{SecureClient, ServerIdentity};
    use terrive_net::{Conditions, Endpoint};
    use terrive_shared::TICK_DT;
    use terrive_shared::components::{Look, Stance};
    use terrive_shared::prediction::{Body, Predictor};
    use terrive_shared::protocol::{MAX_INPUTS_PER_PACKET, Snapshot, TOKEN_LEN};
    use terrive_store::MemoryStore;

    /// 시험용 서버에 붙는 암호화된 클라이언트
    fn client_of(server_addr: SocketAddr) -> SecureClient {
        SecureClient::new(
            Endpoint::bind("127.0.0.1:0").unwrap(),
            server_addr,
            Some(ServerIdentity::from_seed([42; 32]).public_key()),
        )
    }

    fn new_server(store: &MemoryStore) -> (Server, SocketAddr) {
        let server = Server::new(
            SecureServer::new(
                Endpoint::bind("127.0.0.1:0").unwrap(),
                ServerIdentity::from_seed([42; 32]),
            ),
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
        client: &mut SecureClient,
        token: u8,
    ) -> (Entity, u64) {
        drain(client); // 이전 접속에서 남은 패킷
        client.send(server_addr, &hello(token));
        let msgs = pump(server, client);
        let Some(ServerMsg::Welcome {
            entity, client_id, ..
        }) = msgs.first().cloned()
        else {
            panic!("Welcome을 못 받음: {msgs:?}");
        };
        // 뒤따라 오는 지갑 등은 비워 둔다 (각 시험이 새로 받는 것만 보도록)
        drain(client);
        (Entity::from_bits(entity), client_id)
    }

    /// 서버가 처리할 시간을 주며 클라이언트 쪽 패킷을 기다린다
    fn pump(server: &mut Server, client: &mut SecureClient) -> Vec<ServerMsg> {
        pump_for(server, client, |_| true)
    }

    /// `wanted`에 맞는 메시지가 올 때까지 (최대 1초) 받는다.
    /// 주기적으로 다시 보내는 지갑·근무 같은 패킷이 먼저 와도 기다린 것을 놓치지 않는다.
    fn pump_for(
        server: &mut Server,
        client: &mut SecureClient,
        wanted: impl Fn(&ServerMsg) -> bool,
    ) -> Vec<ServerMsg> {
        let mut out = Vec::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1000) {
            server.receive();
            while let Some((_, bytes)) = client.receive() {
                out.extend(ServerMsg::decode(&bytes));
            }
            if out.iter().any(&wanted) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        out
    }

    fn is_snapshot(m: &ServerMsg) -> bool {
        matches!(m, ServerMsg::Snapshot(_))
    }

    fn is_notice(m: &ServerMsg) -> bool {
        matches!(m, ServerMsg::Notice { .. })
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
            walk: false,
            jump: false,
            jump_held: false,
            stance: Stance::Stand,
            look: None,
            face_look: false,
            lean: 0,
            action: Action::None,
        }
    }

    /// 새 서버와 접속한 클라이언트 하나. (서버, 서버 주소, 클라이언트, 내 엔티티)
    fn connected() -> (Server, SocketAddr, SecureClient, Entity) {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut client = client_of(server_addr);
        let (me, _) = join(&mut server, server_addr, &mut client, 1);
        (server, server_addr, client, me)
    }

    fn position(server: &Server, e: Entity) -> Vec3 {
        server.world.get::<Transform>(e).unwrap().position
    }

    /// 같은 이동 규칙으로 클라이언트가 예측한 위치 (가속이 있어 걸은 거리를 손으로 세지 않는다)
    fn predicted(server: &Server, start: Vec3, frames: &[InputFrame]) -> Vec3 {
        let map = server.world.resource::<SharedMap>().clone();
        let mut p = Predictor::new(Body::at(start));
        for f in frames {
            p.predict(f.to_input(), &map, TICK_DT);
        }
        p.body.transform.position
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
        let msgs = pump_for(&mut server, &mut client, is_snapshot);
        let snap = snapshot(&msgs).expect("스냅샷을 못 받음");
        assert_eq!(snap.ack_input, 30);
        let mine = snap
            .entities
            .iter()
            .find(|e| e.id == me.to_bits())
            .expect("내 엔티티가 스냅샷에 없음");
        let moved = mine.position.z - start.z;
        let expect = predicted(&server, start, &frames).z - start.z;
        assert!(
            (moved - expect).abs() < 0.01 && moved > 1.8,
            "서버가 입력대로 움직이지 않음: {moved} (예측 {expect})"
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
        let expect = predicted(&server, start, &frames).x - start.x;
        assert!(
            (moved - expect).abs() < 1e-4 && moved > 0.0,
            "{moved} != {expect}"
        );
    }

    #[test]
    fn character_is_saved_and_restored_after_restart() {
        let store = MemoryStore::new();
        let saved_at;
        let account;
        {
            let (mut server, server_addr) = new_server(&store);
            let mut client = client_of(server_addr);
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
        let mut client = client_of(server_addr);
        let (me, id) = join(&mut server, server_addr, &mut client, 42);
        assert_eq!(id, account);
        let restored = position(&server, me);
        assert!(
            (restored - saved_at).length() < 1e-4,
            "{restored:?} != {saved_at:?}"
        );

        // 다른 토큰은 다른 계정
        let mut other = client_of(server_addr);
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
        let mut first = client_of(server_addr);
        let mut second = client_of(server_addr);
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

    /// 스냅샷에 담긴 다른 존재들 (내 캐릭터 제외)
    fn others_seen(server: &mut Server, client: &mut SecureClient, me: Entity) -> Vec<EntityState> {
        server.broadcast();
        let msgs = pump_for(server, client, is_snapshot);
        snapshot(&msgs)
            .expect("스냅샷을 못 받음")
            .entities
            .iter()
            .filter(|e| e.id != me.to_bits())
            .copied()
            .collect()
    }

    #[test]
    fn only_nearby_people_in_same_zone_are_sent() {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut a = client_of(server_addr);
        let mut b = client_of(server_addr);
        let (me, _) = join(&mut server, server_addr, &mut a, 1);
        let (other, _) = join(&mut server, server_addr, &mut b, 2);
        assert_eq!(
            others_seen(&mut server, &mut a, me).len(),
            1,
            "가까우면 보인다"
        );

        // 멀리 떨어지면 안 보인다
        server
            .world
            .insert(other, Transform::at(Vec3::new(90.0, 0.0, 90.0)));
        assert!(others_seen(&mut server, &mut a, me).is_empty());

        // 같은 자리라도 다른 구역(실내)이면 안 보인다
        server.world.insert(other, Transform::at(Vec3::ZERO));
        server
            .world
            .insert(other, InZone(terrive_shared::map::OFFICE));
        assert!(others_seen(&mut server, &mut a, me).is_empty());

        // 나도 같은 실내로 가면 멀어도 보인다
        server.world.insert(me, InZone(terrive_shared::map::OFFICE));
        server
            .world
            .insert(other, Transform::at(Vec3::new(10.0, 0.0, -6.0)));
        let seen = others_seen(&mut server, &mut a, me);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].zone, terrive_shared::map::OFFICE);
    }

    /// 잠깐 기다렸다가 도착한 메시지를 모두 받는다
    fn drain(client: &mut SecureClient) -> Vec<ServerMsg> {
        std::thread::sleep(Duration::from_millis(30));
        let mut out = Vec::new();
        while let Some((_, bytes)) = client.receive() {
            out.extend(ServerMsg::decode(&bytes));
        }
        out
    }

    fn chats(msgs: &[ServerMsg]) -> Vec<(u32, u64, String)> {
        msgs.iter()
            .filter_map(|m| match m {
                ServerMsg::Chat { id, entity, text } => Some((*id, *entity, text.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn chat_reaches_nearby_people_twice_and_not_far_ones() {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut a = client_of(server_addr);
        let mut b = client_of(server_addr);
        let mut c = client_of(server_addr);
        let (speaker, _) = join(&mut server, server_addr, &mut a, 1);
        join(&mut server, server_addr, &mut b, 2);
        let (far, _) = join(&mut server, server_addr, &mut c, 3);
        server
            .world
            .insert(far, Transform::at(Vec3::new(80.0, 0.0, 0.0)));

        // 같은 말을 겹쳐 보낸다 (순번이 같으니 한 번만 처리돼야 함)
        let chat = ClientMsg::Chat {
            seq: 1,
            text: "  안녕하세요
여러분  "
                .into(),
        }
        .encode();
        a.send(server_addr, &chat);
        a.send(server_addr, &chat);
        deliver(&mut server);
        for _ in 0..=CHAT_ECHO_TICKS {
            server.tick(TICK_DT);
        }

        let heard = chats(&drain(&mut b));
        assert_eq!(heard.len(), 2, "처음 한 번 + 손실 대비 한 번 더: {heard:?}");
        assert_eq!(heard[0], heard[1], "같은 말 번호");
        assert_eq!(heard[0].1, speaker.to_bits());
        assert_eq!(heard[0].2, "안녕하세요 여러분");
        assert!(chats(&drain(&mut c)).is_empty(), "멀리 있으면 안 들린다");
        assert!(
            chats(&drain(&mut a)).is_empty(),
            "말한 사람에게는 다시 보내지 않는다"
        );

        // 너무 빨리 연달아 하는 말은 무시
        a.send(
            server_addr,
            &ClientMsg::Chat {
                seq: 2,
                text: "도배".into(),
            }
            .encode(),
        );
        deliver(&mut server);
        assert!(chats(&drain(&mut b)).is_empty());
    }

    #[test]
    fn names_are_given_on_request() {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut a = client_of(server_addr);
        let mut b = client_of(server_addr);
        join(&mut server, server_addr, &mut a, 1);
        let (other, _) = join(&mut server, server_addr, &mut b, 2);
        a.send(
            server_addr,
            &ClientMsg::WhoIs {
                ids: vec![other.to_bits(), 12345],
            }
            .encode(),
        );
        let msgs = pump_for(&mut server, &mut a, |m| {
            matches!(m, ServerMsg::Names { .. })
        });
        assert_eq!(
            msgs.iter().find(|m| matches!(m, ServerMsg::Names { .. })),
            Some(&ServerMsg::Names {
                entries: vec![(other.to_bits(), "테스터".into(), Avatar::default())]
            }),
            "모르는 번호는 빼고 답한다"
        );
    }

    #[test]
    fn one_seat_holds_one_person() {
        use terrive_shared::map::OFFICE;
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut a = client_of(server_addr);
        let mut b = client_of(server_addr);
        let (pa, _) = join(&mut server, server_addr, &mut a, 1);
        let (pb, _) = join(&mut server, server_addr, &mut b, 2);
        let seat = server.world.resource::<SharedMap>().seats[0];
        for p in [pa, pb] {
            server.world.insert(p, InZone(OFFICE));
            server
                .world
                .insert(p, Transform::at(seat.position + Vec3::new(0.0, 0.0, 1.0)));
        }
        let sit = |seq| InputFrame {
            action: Action::Sit(0),
            ..frame(seq, 0.0, 0.0)
        };
        let send = |ep: &mut SecureClient, f: InputFrame| {
            ep.send(server_addr, &ClientMsg::Input { frames: vec![f] }.encode());
        };
        let action = |server: &Server, p| server.world.get::<Motion>(p).unwrap().action;

        send(&mut a, sit(1));
        send(&mut b, sit(1));
        deliver(&mut server);
        server.tick(TICK_DT);
        let seated: Vec<_> = [pa, pb]
            .into_iter()
            .filter(|&p| action(&server, p) == Action::Sit(0))
            .collect();
        assert_eq!(seated.len(), 1, "둘 중 한 명만 앉는다");
        let (sitter, stander, sitter_ep, stander_ep) = if seated[0] == pa {
            (pa, pb, &mut a, &mut b)
        } else {
            (pb, pa, &mut b, &mut a)
        };
        assert_eq!(position(&server, sitter), seat.position);

        // 앉아 있는 동안은 다른 사람이 계속 원해도 못 앉는다
        send(stander_ep, sit(2));
        send(sitter_ep, sit(2));
        deliver(&mut server);
        server.tick(TICK_DT);
        assert_eq!(action(&server, stander), Action::None);
        assert_eq!(action(&server, sitter), Action::Sit(0));

        // 스냅샷으로 앉은 자세가 전해진다
        server.broadcast();
        let msgs = pump_for(&mut server, stander_ep, is_snapshot);
        let seen = snapshot(&msgs).unwrap();
        let s = seen
            .entities
            .iter()
            .find(|e| e.id == sitter.to_bits())
            .unwrap();
        assert_eq!(s.pose, terrive_shared::components::Pose::Sit);

        // 일어나면 자리가 빈다
        send(sitter_ep, frame(3, 0.0, 1.0));
        send(stander_ep, sit(3));
        deliver(&mut server);
        server.tick(TICK_DT);
        send(stander_ep, sit(4));
        deliver(&mut server);
        server.tick(TICK_DT);
        assert_eq!(action(&server, sitter), Action::None);
        assert_eq!(action(&server, stander), Action::Sit(0));
    }

    fn wallet_of(msgs: &[ServerMsg]) -> Option<(i64, Vec<(ItemId, u32)>)> {
        msgs.iter().rev().find_map(|m| match m {
            ServerMsg::Wallet { coins, items } => Some((*coins, items.clone())),
            _ => None,
        })
    }

    fn notice_of(msgs: &[ServerMsg]) -> Option<String> {
        msgs.iter().find_map(|m| match m {
            ServerMsg::Notice { text } => Some(text.clone()),
            _ => None,
        })
    }

    #[test]
    fn new_players_get_starting_money_and_it_is_saved() {
        let store = MemoryStore::new();
        let (mut server, server_addr) = new_server(&store);
        let mut client = client_of(server_addr);
        client.send(server_addr, &hello(3));
        let mut msgs = pump(&mut server, &mut client);
        msgs.extend(drain(&mut client));
        assert_eq!(
            wallet_of(&msgs),
            Some((items::START_COINS, vec![(items::COFFEE, 1)]))
        );
        drop(server); // 저장 작업을 마무리
        let saved = store.clone().login(&sha256(&[3; TOKEN_LEN]), "").unwrap();
        assert_eq!(saved.wallet.unwrap().coins, items::START_COINS);
    }

    #[test]
    fn buying_and_using_items() {
        let store = MemoryStore::new();
        let (mut server, server_addr) = new_server(&store);
        let mut client = client_of(server_addr);
        let (me, _) = join(&mut server, server_addr, &mut client, 4);
        let map = server.world.resource::<SharedMap>().clone();
        let cafe_index = map
            .shops
            .iter()
            .position(|s| s.name == "사무실 카페")
            .unwrap();
        let cafe = &map.shops[cafe_index];
        let (_, price) = cafe.stock[0];
        let item = cafe.stock[0].0;

        // 멀리서는 못 산다
        let buy = |request| {
            ClientMsg::Buy {
                request,
                shop: cafe_index as u16,
                item,
                count: 1,
            }
            .encode()
        };
        client.send(server_addr, &buy(1));
        let msgs = pump_for(&mut server, &mut client, is_notice);
        assert!(notice_of(&msgs).unwrap().contains("멀어요"));

        // 계산대 앞으로 가서 산다. 같은 요청을 겹쳐 보내도 한 번만 산다.
        server.world.insert(me, InZone(cafe.zone));
        server.world.insert(me, Transform::at(cafe.position));
        client.send(server_addr, &buy(2));
        client.send(server_addr, &buy(2));
        deliver(&mut server);
        let msgs = drain(&mut client);
        let (coins, bag) = wallet_of(&msgs).expect("지갑이 와야 함");
        assert_eq!(coins, items::START_COINS - price);
        assert!(bag.contains(&(item, 2)), "시작 선물 1 + 산 것 1: {bag:?}");
        assert!(notice_of(&msgs).unwrap().contains("샀어요"));

        // 쓰면 하나 줄어든다
        client.send(
            server_addr,
            &ClientMsg::UseItem { request: 3, item }.encode(),
        );
        deliver(&mut server);
        let msgs = drain(&mut client);
        assert!(wallet_of(&msgs).unwrap().1.contains(&(item, 1)));

        // 돈이 모자라면 못 산다
        server.clients.values_mut().next().unwrap().wallet.coins = price - 1;
        client.send(server_addr, &buy(4));
        let msgs = pump_for(&mut server, &mut client, is_notice);
        assert!(notice_of(&msgs).unwrap().contains("모자라요"));

        // 다시 접속해도 지갑이 그대로
        drop(server);
        let saved = store.clone().login(&sha256(&[4; TOKEN_LEN]), "").unwrap();
        let wallet = saved.wallet.unwrap();
        assert_eq!(wallet.coins, items::START_COINS - price);
        assert!(wallet.items.contains(&(item, 1)));
    }

    fn ground_of(msgs: &[ServerMsg]) -> Option<Vec<protocol::GroundItem>> {
        msgs.iter().rev().find_map(|m| match m {
            ServerMsg::Ground { items } => Some(items.clone()),
            _ => None,
        })
    }

    #[test]
    fn dropped_items_lie_on_the_ground_until_someone_takes_them() {
        let store = MemoryStore::new();
        let (mut server, server_addr) = new_server(&store);
        let mut a = client_of(server_addr);
        let (me, _) = join(&mut server, server_addr, &mut a, 5);
        let mut b = client_of(server_addr);
        let (other, _) = join(&mut server, server_addr, &mut b, 6);
        let spot = Vec3::new(3.0, 0.0, 4.0);
        server.world.insert(me, Transform::at(spot));
        server
            .world
            .insert(other, Transform::at(spot + Vec3::new(20.0, 0.0, 0.0)));
        server.clients.values_mut().for_each(|c| {
            c.wallet.add(items::COOKIE, 3);
        });
        drain(&mut a);
        drain(&mut b);

        // 가진 것보다 많이는 못 버린다
        let drop_msg = |request, count| {
            ClientMsg::Drop {
                request,
                item: items::COOKIE,
                count,
            }
            .encode()
        };
        a.send(server_addr, &drop_msg(1, 9));
        let msgs = pump_for(&mut server, &mut a, is_notice);
        assert!(notice_of(&msgs).unwrap().contains("갖고 있지 않아요"));

        // 둘을 내려놓으면 가방에서 빠지고, 같은 구역의 둘 다 바닥에서 본다
        a.send(server_addr, &drop_msg(2, 2));
        deliver(&mut server);
        let msgs = drain(&mut a);
        assert!(wallet_of(&msgs).unwrap().1.contains(&(items::COOKIE, 1)));
        let ground = ground_of(&msgs).expect("바닥 물건");
        assert_eq!(ground.len(), 1);
        assert_eq!((ground[0].item, ground[0].count), (items::COOKIE, 2));
        assert!(horizontal_distance(ground[0].position, spot) < 1.5);
        let id = ground[0].id;
        assert_eq!(ground_of(&drain(&mut b)).map(|g| g.len()), Some(1));

        // 멀리서는 못 줍고, 가까이 가면 줍는다 (한 번만)
        b.send(server_addr, &ClientMsg::Take { request: 1, id }.encode());
        let msgs = pump_for(&mut server, &mut b, is_notice);
        assert!(notice_of(&msgs).unwrap().contains("멀어요"));
        server.world.insert(other, Transform::at(spot));
        b.send(server_addr, &ClientMsg::Take { request: 2, id }.encode());
        deliver(&mut server);
        let msgs = drain(&mut b);
        assert!(wallet_of(&msgs).unwrap().1.contains(&(items::COOKIE, 5)));
        assert_eq!(ground_of(&msgs).map(|g| g.len()), Some(0));
        a.send(server_addr, &ClientMsg::Take { request: 3, id }.encode());
        let msgs = pump_for(&mut server, &mut a, is_notice);
        assert!(notice_of(&msgs).unwrap().contains("주워 갔어요"));
    }

    fn notices(msgs: &[ServerMsg]) -> Vec<String> {
        msgs.iter()
            .filter_map(|m| match m {
                ServerMsg::Notice { text } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn set_time(server: &mut Server, hour: f64) {
        server
            .world
            .resource_mut::<WorldClock>()
            .set(0, hour * 3600.0);
    }

    #[test]
    fn fishing_selling_ball_and_festival() {
        use terrive_shared::play::{self, Ball, FIELD, POND_CENTER, POND_RADIUS};
        use terrive_shared::protocol::FishState;
        let store = MemoryStore::new();
        let (mut server, server_addr) = new_server(&store);
        let mut client = client_of(server_addr);
        let (me, account) = join(&mut server, server_addr, &mut client, 3);
        let map = server.world.resource::<SharedMap>().clone();
        let stall = map
            .shops
            .iter()
            .position(|s| s.name == "낚시터 매점")
            .unwrap() as u16;
        let send = |ep: &mut SecureClient, msg: ClientMsg| ep.send(server_addr, &msg.encode());
        let cast = |s: &Server| s.clients.values().find(|c| c.id == account).unwrap().cast;
        let wallet = |s: &Server| {
            s.clients
                .values()
                .find(|c| c.id == account)
                .unwrap()
                .wallet
                .clone()
        };

        // 매점에서 낚싯대를 산다
        server
            .world
            .insert(me, Transform::at(map.shop(stall).unwrap().position));
        send(
            &mut client,
            ClientMsg::Buy {
                request: 1,
                shop: stall,
                item: items::FISHING_ROD,
                count: 1,
            },
        );
        deliver(&mut server);
        assert_eq!(wallet(&server).count(items::FISHING_ROD), 1);

        // 제철 물고기도 낚인다
        let is_fish = |i| {
            play::FISH
                .iter()
                .chain(&play::SEASON_FISH)
                .any(|f| f.item == i)
        };
        // 연못가에서 낚싯대를 드리운다
        server.world.insert(
            me,
            Transform::at(POND_CENTER + Vec3::X * (POND_RADIUS + 1.0)),
        );
        send(
            &mut client,
            ClientMsg::Input {
                frames: vec![InputFrame {
                    action: Action::Fish,
                    ..frame(1, 0.0, 0.0)
                }],
            },
        );
        deliver(&mut server);
        server.tick(TICK_DT);
        assert_eq!(cast(&server).unwrap().state, FishState::Waiting);

        // 너무 일찍 당기면 놓친다
        send(&mut client, ClientMsg::Reel { request: 2 });
        deliver(&mut server);
        assert!(wallet(&server).items.iter().all(|(i, _)| !is_fish(*i)));

        // 물었을 때 당기면 잡는다
        let now = server.tick;
        server
            .clients
            .values_mut()
            .find(|c| c.id == account)
            .unwrap()
            .cast
            .as_mut()
            .unwrap()
            .bite_tick = now;
        server.tick(TICK_DT);
        assert_eq!(cast(&server).unwrap().state, FishState::Bite);
        send(&mut client, ClientMsg::Reel { request: 3 });
        deliver(&mut server);
        let caught: Vec<_> = wallet(&server)
            .items
            .iter()
            .filter(|(i, _)| is_fish(*i))
            .copied()
            .collect();
        assert_eq!(caught.len(), 1, "물고기 한 마리");
        assert_eq!(
            cast(&server).unwrap().state,
            FishState::Waiting,
            "계속 낚시한다"
        );

        // 움직이면 낚시가 끝난다
        send(
            &mut client,
            ClientMsg::Input {
                frames: vec![frame(2, 1.0, 0.0)],
            },
        );
        deliver(&mut server);
        server.tick(TICK_DT);
        assert!(cast(&server).is_none());

        // 매점에서 물고기를 판다
        let before = wallet(&server).coins;
        server
            .world
            .insert(me, Transform::at(map.shop(stall).unwrap().position));
        send(
            &mut client,
            ClientMsg::Buy {
                request: 4,
                shop: stall,
                item: caught[0].0,
                count: 1,
            },
        );
        deliver(&mut server);
        assert!(wallet(&server).coins > before);
        assert_eq!(wallet(&server).count(caught[0].0), 0);

        // 공차기: 공 서쪽에서 동쪽을 보고 닿으면 동쪽으로 굴러간다
        server.ball = Ball::default();
        let ball = server.ball.position;
        server.world.insert(
            me,
            Transform::at(Vec3::new(ball.x - 0.6, 0.0, ball.z))
                .with_yaw(std::f32::consts::FRAC_PI_2),
        );
        server.tick(TICK_DT);
        assert!(server.ball.velocity.x > 1.0, "{:?}", server.ball.velocity);

        // 동쪽 골대에 들어가면 서쪽 팀 득점
        server
            .world
            .insert(me, Transform::at(Vec3::new(0.0, 0.0, 0.0)));
        let mid_z = (FIELD.min_z + FIELD.max_z) / 2.0;
        server.ball = Ball {
            position: Vec3::new(FIELD.max_x - 1.0, play::BALL_RADIUS, mid_z),
            velocity: Vec3::new(10.0, 0.0, 0.0),
        };
        for _ in 0..20 {
            server.tick(TICK_DT);
        }
        assert_eq!(server.score, (1, 0));

        // 축제: 저녁에 광장에서 춤추면 코인
        set_time(&mut server, 19.5);
        server
            .world
            .insert(me, Transform::at(Vec3::new(1.0, 0.0, 1.0)));
        send(
            &mut client,
            ClientMsg::Input {
                frames: vec![InputFrame {
                    action: Action::Dance,
                    ..frame(3, 0.0, 0.0)
                }],
            },
        );
        deliver(&mut server);
        server
            .clients
            .values_mut()
            .find(|c| c.id == account)
            .unwrap()
            .festival_seconds = 599.0;
        let before = wallet(&server).coins;
        server.tick(TICK_DT);
        assert_eq!(wallet(&server).coins, before + play::FESTIVAL_PAY);
        // 하루 최대를 넘지 않는다
        for _ in 0..30 {
            server
                .clients
                .values_mut()
                .find(|c| c.id == account)
                .unwrap()
                .festival_seconds = 599.0;
            server.tick(TICK_DT);
        }
        assert_eq!(wallet(&server).coins, before + play::FESTIVAL_MAX_PER_DAY);
    }

    #[test]
    fn a_working_day_clock_in_desk_pay_and_clock_out() {
        use terrive_shared::map::{OFFICE, SeatKind};
        let store = MemoryStore::new();
        let (mut server, server_addr) = new_server(&store);
        let mut client = client_of(server_addr);
        let (me, _) = join(&mut server, server_addr, &mut client, 6);
        let map = server.world.resource::<SharedMap>().clone();
        let desk = map
            .seats
            .iter()
            .position(|s| s.kind == SeatKind::Desk)
            .unwrap();

        // 8시 50분에 회사에 들어오면 출근 (지각 아님)
        set_time(&mut server, 8.0 + 50.0 / 60.0);
        server.world.insert(me, InZone(OFFICE));
        server
            .world
            .insert(me, Transform::at(map.seats[desk].position));
        server.tick(TICK_DT);
        let said = notices(&drain(&mut client));
        assert!(
            said.iter()
                .any(|t| t.contains("출근") && !t.contains("지각")),
            "{said:?}"
        );

        // 근무 시간 전에는 앉아 있어도 돈이 없다
        client.send(
            server_addr,
            &ClientMsg::Input {
                frames: vec![InputFrame {
                    action: Action::Sit(desk as u16),
                    ..frame(1, 0.0, 0.0)
                }],
            }
            .encode(),
        );
        deliver(&mut server);
        for _ in 0..120 {
            server.tick(TICK_DT);
        }
        assert_eq!(
            server.clients.values().next().unwrap().work.worked_seconds,
            0
        );

        // 10시: 책상에 앉아 게임 시간 21분 남짓 → 10분마다 10코인씩 두 번
        set_time(&mut server, 10.0);
        drain(&mut client);
        for _ in 0..1300 {
            server.tick(TICK_DT);
        }
        let c = server.clients.values().next().unwrap();
        assert!(c.working);
        assert_eq!(c.work.earned, 20);
        assert_eq!(c.wallet.coins, items::START_COINS + 20);
        let msgs = drain(&mut client);
        assert!(
            msgs.iter()
                .any(|m| matches!(m, ServerMsg::Work { working: true, .. }))
        );

        // 회사를 나가면 퇴근
        server.world.insert(me, InZone(OUTDOOR));
        server.tick(TICK_DT);
        let said = notices(&drain(&mut client));
        assert!(said.iter().any(|t| t.contains("퇴근")), "{said:?}");

        // 근무 기록과 번 돈이 저장된다
        drop(server);
        let saved = store.clone().login(&sha256(&[6; TOKEN_LEN]), "").unwrap();
        let day = saved.last_work_day.unwrap();
        assert_eq!(day.clock_in, Some(8 * 60 + 50));
        assert!(day.clock_out.is_some());
        assert_eq!(day.earned, 20);
        assert_eq!(saved.wallet.unwrap().coins, items::START_COINS + 20);
    }

    #[test]
    fn placed_furniture_blocks_walking_but_not_the_door() {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut a = client_of(server_addr);
        let (me, account) = join(&mut server, server_addr, &mut a, 11);
        let map = server.world.resource::<SharedMap>().clone();
        let send = |ep: &mut SecureClient, msg: ClientMsg| ep.send(server_addr, &msg.encode());
        let home = home_zone_of(account);
        server.world.insert(me, InZone(home));
        server
            .clients
            .values_mut()
            .find(|c| c.id == account)
            .unwrap()
            .wallet
            .add(items::BOOKSHELF, 2);

        // 문 쪽을 보고 문 앞에 놓으려 하면 거절
        server
            .world
            .insert(me, Transform::at(map.home_arrival).with_yaw(0.0));
        send(
            &mut a,
            ClientMsg::UseItem {
                request: 1,
                item: items::BOOKSHELF,
            },
        );
        deliver(&mut server);
        assert!(server.homes[&account].is_empty(), "문 앞은 막을 수 없다");

        // 방 안쪽을 보고 놓으면 된다
        server.world.insert(
            me,
            Transform::at(Vec3::new(0.0, 0.0, -1.0)).with_yaw(std::f32::consts::PI),
        );
        send(
            &mut a,
            ClientMsg::UseItem {
                request: 2,
                item: items::BOOKSHELF,
            },
        );
        deliver(&mut server);
        assert_eq!(server.homes[&account].len(), 1);
        let shelf = server.homes[&account][0];

        // 책장을 향해 걸어가도 뚫고 지나가지 못한다
        let mut seq = 0;
        for _ in 0..90 {
            seq += 1;
            let dz = if shelf.z < -1.0 { -1.0 } else { 1.0 };
            send(
                &mut a,
                ClientMsg::Input {
                    frames: vec![frame(seq, 0.0, dz)],
                },
            );
            deliver(&mut server);
            server.tick(TICK_DT);
        }
        let p = position(&server, me);
        let shape = items::item(items::BOOKSHELF).unwrap().furniture.unwrap();
        let body = Mover::default().body_radius;
        let fp = terrive_shared::home::footprint(shelf.x, shelf.z, shelf.yaw, &shape);
        assert!(
            !fp.grow(body - 0.01).contains(p.x, p.z),
            "가구 안으로 들어가면 안 된다: {p:?} / {fp:?}"
        );
    }

    #[test]
    fn race_checkpoints_in_order_and_leaderboard() {
        use terrive_shared::race::{CHECKPOINTS, START};
        let store = MemoryStore::new();
        let (mut server, server_addr) = new_server(&store);
        let mut a = client_of(server_addr);
        let (me, account) = join(&mut server, server_addr, &mut a, 13);
        let send = |ep: &mut SecureClient, msg: ClientMsg| ep.send(server_addr, &msg.encode());
        let run = |s: &Server| s.clients.values().find(|c| c.id == account).unwrap().race;
        let step = |s: &mut Server, at: Vec3| {
            s.world.insert(me, Transform::at(at));
            for _ in 0..30 {
                s.tick(1.0 / 60.0);
            }
        };

        // 출발 깃발에서 멀면 시작할 수 없다
        server.world.insert(me, InZone(OUTDOOR));
        server
            .world
            .insert(me, Transform::at(START + Vec3::X * 10.0));
        send(&mut a, ClientMsg::Race { request: 1 });
        deliver(&mut server);
        assert!(run(&server).is_none());

        server.world.insert(me, Transform::at(START));
        send(&mut a, ClientMsg::Race { request: 2 });
        deliver(&mut server);
        assert_eq!(run(&server).unwrap().next, 0);

        // 순서를 건너뛰면 세지 않는다
        step(&mut server, CHECKPOINTS[1]);
        assert_eq!(run(&server).unwrap().next, 0);
        for (i, p) in CHECKPOINTS.iter().enumerate() {
            step(&mut server, *p);
            assert_eq!(run(&server).unwrap().next, i + 1);
        }
        step(&mut server, START);
        assert!(run(&server).is_none(), "도착하면 경주가 끝난다");
        assert_eq!(server.race_board.len(), 1);
        assert_eq!(server.race_board[0].0, account);
        let ms = server.race_board[0].2;
        assert!((2_500..=3_000).contains(&ms), "틱으로 잰 시간: {ms}");
        let board = drain(&mut a).into_iter().rev().find_map(|m| match m {
            ServerMsg::RaceBoard { entries } => Some(entries),
            _ => None,
        });
        assert_eq!(board.unwrap()[0].1, ms);

        // 건물에 들어가면 경주가 끝난다
        server.world.insert(me, Transform::at(START));
        send(&mut a, ClientMsg::Race { request: 3 });
        deliver(&mut server);
        assert!(run(&server).is_some());
        server.world.insert(me, InZone(home_zone_of(account)));
        step(&mut server, Vec3::ZERO);
        assert!(run(&server).is_none());

        // 기록은 저장되고, 새 서버도 순위표를 불러온다
        drop(server);
        let saved = store.clone().login(&sha256(&[13; TOKEN_LEN]), "").unwrap();
        assert_eq!(saved.race_best, Some(ms));
        let (server, _) = new_server(&store);
        assert_eq!(server.race_board[0].2, ms);
    }

    #[test]
    fn garden_plant_water_grow_harvest_and_sell() {
        use terrive_shared::garden::{self, Stage};
        use terrive_shared::protocol::PlotView;
        let store = MemoryStore::new();
        let (mut server, server_addr) = new_server(&store);
        let mut a = client_of(server_addr);
        let (me, account) = join(&mut server, server_addr, &mut a, 12);
        let map = server.world.resource::<SharedMap>().clone();
        let send = |ep: &mut SecureClient, msg: ClientMsg| ep.send(server_addr, &msg.encode());
        let wallet = |s: &Server| {
            s.clients
                .values()
                .find(|c| c.id == account)
                .unwrap()
                .wallet
                .clone()
        };
        let seeds = map
            .shops
            .iter()
            .position(|s| s.name == "씨앗 가게")
            .unwrap() as u16;
        set_time(&mut server, 8.0);

        // 씨앗 가게에서 상추 씨앗을 산다
        server
            .world
            .insert(me, Transform::at(map.shop(seeds).unwrap().position));
        send(
            &mut a,
            ClientMsg::Buy {
                request: 1,
                shop: seeds,
                item: items::LETTUCE_SEED,
                count: 1,
            },
        );
        deliver(&mut server);
        assert_eq!(wallet(&server).count(items::LETTUCE_SEED), 1);

        // 집 밖에서 쓰면 심어지지 않는다
        send(
            &mut a,
            ClientMsg::UseItem {
                request: 2,
                item: items::LETTUCE_SEED,
            },
        );
        deliver(&mut server);
        assert_eq!(wallet(&server).count(items::LETTUCE_SEED), 1);

        // 집 화분 앞에서 쓰면 심는다
        let front = garden::planter(0) + Vec3::X * 1.0;
        server.world.insert(me, InZone(home_zone_of(account)));
        server.world.insert(me, Transform::at(front));
        send(
            &mut a,
            ClientMsg::UseItem {
                request: 3,
                item: items::LETTUCE_SEED,
            },
        );
        deliver(&mut server);
        assert_eq!(wallet(&server).count(items::LETTUCE_SEED), 0);
        assert_eq!(server.gardens[&account][0].seed, Some(items::LETTUCE_SEED));
        let plots = |msgs: &[ServerMsg]| -> Option<Vec<PlotView>> {
            msgs.iter().rev().find_map(|m| match m {
                ServerMsg::Garden { plots, .. } => Some(plots.clone()),
                _ => None,
            })
        };
        assert_eq!(plots(&drain(&mut a)).unwrap()[0].stage, Stage::Seed);

        // 물을 안 주면 자라지 않는다
        set_time(&mut server, 11.0);
        send(
            &mut a,
            ClientMsg::Tend {
                request: 4,
                slot: 0,
            },
        );
        deliver(&mut server);
        assert_eq!(
            wallet(&server).count(items::LETTUCE),
            0,
            "아직 거둘 수 없다"
        );
        let view = plots(&drain(&mut a)).unwrap()[0];
        assert!(view.wet, "방금 물을 줬다");
        assert_eq!(view.stage, Stage::Seed);

        // 두 시간 뒤 거둔다
        set_time(&mut server, 13.5);
        send(
            &mut a,
            ClientMsg::Tend {
                request: 5,
                slot: 0,
            },
        );
        deliver(&mut server);
        assert_eq!(wallet(&server).count(items::LETTUCE), 3);
        assert_eq!(server.gardens[&account][0].seed, None);

        // 씨앗 가게에 판다
        let before = wallet(&server).coins;
        server.world.insert(me, InZone(OUTDOOR));
        server
            .world
            .insert(me, Transform::at(map.shop(seeds).unwrap().position));
        send(
            &mut a,
            ClientMsg::Buy {
                request: 6,
                shop: seeds,
                item: items::LETTUCE,
                count: 1,
            },
        );
        deliver(&mut server);
        assert_eq!(wallet(&server).coins, before + 25);

        // 다시 심어 두면 저장된다
        server
            .clients
            .values_mut()
            .find(|c| c.id == account)
            .unwrap()
            .wallet
            .add(items::TOMATO_SEED, 1);
        server.world.insert(me, InZone(home_zone_of(account)));
        server
            .world
            .insert(me, Transform::at(garden::planter(2) + Vec3::X * 1.0));
        send(
            &mut a,
            ClientMsg::UseItem {
                request: 7,
                item: items::TOMATO_SEED,
            },
        );
        deliver(&mut server);
        drop(server);
        let saved = store.clone().login(&sha256(&[12; TOKEN_LEN]), "").unwrap();
        assert_eq!(saved.garden.len(), 1);
        assert_eq!(
            (saved.garden[0].slot, saved.garden[0].seed),
            (2, items::TOMATO_SEED)
        );
    }

    #[test]
    fn homes_decorating_and_visiting_neighbors() {
        let store = MemoryStore::new();
        let (mut server, server_addr) = new_server(&store);
        let mut a = client_of(server_addr);
        let mut b = client_of(server_addr);
        let (pa, account_a) = join(&mut server, server_addr, &mut a, 7);
        let (pb, _) = join(&mut server, server_addr, &mut b, 8);
        let map = server.world.resource::<SharedMap>().clone();
        let entrance = map.house_entrances[0];
        let zone_of = |s: &Server, p| s.world.get::<InZone>(p).unwrap().0;
        let send = |ep: &mut SecureClient, msg: ClientMsg| ep.send(server_addr, &msg.encode());

        // 입구에서 멀면 못 들어간다
        server
            .world
            .insert(pa, Transform::at(Vec3::new(50.0, 0.0, 50.0)));
        send(
            &mut a,
            ClientMsg::EnterHome {
                request: 1,
                host: None,
            },
        );
        deliver(&mut server);
        assert_eq!(zone_of(&server, pa), OUTDOOR);

        // 입구에서 내 집으로
        server.world.insert(pa, Transform::at(entrance));
        send(
            &mut a,
            ClientMsg::EnterHome {
                request: 2,
                host: None,
            },
        );
        deliver(&mut server);
        assert_eq!(zone_of(&server, pa), home_zone_of(account_a));
        let msgs = drain(&mut a);
        assert!(
            msgs.iter()
                .any(|m| matches!(m, ServerMsg::Decor { pieces, .. } if pieces.is_empty()))
        );

        // 가방의 소파를 쓰면 앞에 놓인다
        server
            .clients
            .values_mut()
            .find(|c| c.id == account_a)
            .unwrap()
            .wallet
            .add(items::SOFA, 1);
        send(
            &mut a,
            ClientMsg::UseItem {
                request: 3,
                item: items::SOFA,
            },
        );
        deliver(&mut server);
        let pieces = server.homes[&account_a].clone();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].item, items::SOFA);
        let msgs = drain(&mut a);
        assert!(
            msgs.iter()
                .any(|m| matches!(m, ServerMsg::Decor { pieces, .. } if pieces.len() == 1))
        );
        assert_eq!(
            server
                .clients
                .values()
                .find(|c| c.id == account_a)
                .unwrap()
                .wallet
                .count(items::SOFA),
            0
        );

        // 이웃 목록에 내가 보이고, 이웃이 놀러 온다
        server.world.insert(pb, Transform::at(entrance));
        send(&mut b, ClientMsg::ListHomes);
        let msgs = pump_for(&mut server, &mut b, |m| {
            matches!(m, ServerMsg::Homes { .. })
        });
        assert!(msgs.iter().any(
            |m| matches!(m, ServerMsg::Homes { entries } if entries == &vec![(pa.to_bits(), "테스터".to_string())])
        ));
        send(
            &mut b,
            ClientMsg::EnterHome {
                request: 1,
                host: Some(pa.to_bits()),
            },
        );
        deliver(&mut server);
        assert_eq!(zone_of(&server, pb), home_zone_of(account_a));
        let msgs = drain(&mut b);
        assert!(msgs.iter().any(|m| matches!(m, ServerMsg::Decor { pieces, owner, .. } if pieces.len() == 1 && owner == "테스터")));

        // 손님은 가구를 집어넣을 수 없다
        send(
            &mut b,
            ClientMsg::PickUp {
                request: 2,
                piece: pieces[0].id,
            },
        );
        deliver(&mut server);
        assert_eq!(server.homes[&account_a].len(), 1);

        // 주인은 가까이에서 집어넣는다
        server.world.insert(pa, Transform::at(pieces[0].position()));
        send(
            &mut a,
            ClientMsg::PickUp {
                request: 4,
                piece: pieces[0].id,
            },
        );
        deliver(&mut server);
        assert!(server.homes[&account_a].is_empty());

        // 방 안쪽을 보고 다시 놓고, 문 앞에서 나가면 들어온 입구로
        server
            .world
            .insert(pa, Transform::at(Vec3::ZERO).with_yaw(std::f32::consts::PI));
        send(
            &mut a,
            ClientMsg::UseItem {
                request: 5,
                item: items::SOFA,
            },
        );
        deliver(&mut server);
        server.world.insert(pa, Transform::at(map.home_exit));
        send(&mut a, ClientMsg::LeaveHome { request: 6 });
        deliver(&mut server);
        assert_eq!(zone_of(&server, pa), OUTDOOR);
        assert!(horizontal_distance(position(&server, pa), entrance) < 0.01);

        // 주인이 집에 없으면 놀러 갈 수 없다
        server.world.insert(pb, InZone(OUTDOOR));
        server.world.insert(pb, Transform::at(entrance));
        send(
            &mut b,
            ClientMsg::EnterHome {
                request: 3,
                host: Some(pa.to_bits()),
            },
        );
        deliver(&mut server);
        assert_eq!(zone_of(&server, pb), OUTDOOR);
        assert!(
            notices(&drain(&mut b))
                .iter()
                .any(|t| t.contains("집에 없어요"))
        );

        // 놓은 가구는 저장된다
        drop(server);
        let saved = store.clone().login(&sha256(&[7; TOKEN_LEN]), "").unwrap();
        assert_eq!(saved.home.len(), 1);
        assert_eq!(saved.home[0].item, items::SOFA);
    }

    #[test]
    fn plaintext_packets_are_ignored() {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut raw = Endpoint::bind("127.0.0.1:0").unwrap();
        raw.send(server_addr, &hello(9));
        deliver(&mut server);
        assert_eq!(
            server.player_count(),
            0,
            "암호화하지 않은 접속은 받지 않는다"
        );
        std::thread::sleep(Duration::from_millis(20));
        assert!(raw.receive().is_none(), "아무 답도 하지 않는다");
    }

    #[test]
    fn walking_into_the_office_door_enters_and_is_saved() {
        let store = MemoryStore::new();
        let (mut server, server_addr) = new_server(&store);
        let mut client = client_of(server_addr);
        let (me, _) = join(&mut server, server_addr, &mut client, 5);
        // 회사 정문 앞에 세워 두고 북쪽(-z)으로 걷기
        server
            .world
            .insert(me, Transform::at(Vec3::new(0.0, 0.0, -20.0)));
        // 실제 클라이언트처럼 입력을 조금씩 보내며 진행 (대기열 한도를 넘지 않게)
        let frames: Vec<_> = (1..=120).map(|seq| frame(seq, 0.0, -1.0)).collect();
        for chunk in frames.chunks(MAX_INPUTS_PER_PACKET) {
            client.send(
                server_addr,
                &ClientMsg::Input {
                    frames: chunk.to_vec(),
                }
                .encode(),
            );
            deliver(&mut server);
            for _ in 0..chunk.len() {
                server.tick(TICK_DT);
            }
        }
        assert_eq!(
            server.world.get::<InZone>(me).unwrap().0,
            terrive_shared::map::OFFICE,
            "문으로 들어가 사무실 안에 있어야 함"
        );
        client.send(server_addr, &ClientMsg::Bye.encode());
        deliver(&mut server);
        drop(server);

        // 다시 접속하면 사무실 안에서 시작
        let (mut server, server_addr) = new_server(&store);
        let mut client = client_of(server_addr);
        let (me, _) = join(&mut server, server_addr, &mut client, 5);
        assert_eq!(
            server.world.get::<InZone>(me).unwrap().0,
            terrive_shared::map::OFFICE
        );
    }

    /// 가게 문으로 걸어 들어가 점원 앞에서 사고, 바깥에서는 살 수 없다
    #[test]
    fn walking_into_a_shop_and_buying_from_the_keeper() {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut client = client_of(server_addr);
        let (me, _) = join(&mut server, server_addr, &mut client, 5);
        let map = server.world.resource::<SharedMap>().clone();
        let (index, shop) = map
            .shops
            .iter()
            .enumerate()
            .find(|(_, s)| s.name == "생활용품점")
            .unwrap();
        let door = shop.outside.unwrap();
        let b = map
            .buildings
            .iter()
            .find(|b| b.interior == Some(shop.zone))
            .unwrap();
        server.world.insert(me, Transform::at(door));
        let buy = |request| ClientMsg::Buy {
            request,
            shop: index as u16,
            item: shop.stock[0].0,
            count: 1,
        };
        let coins = |server: &Server| server.clients.values().next().unwrap().wallet.coins;
        let before = coins(&server);
        client.send(server_addr, &buy(1).encode());
        deliver(&mut server);
        assert_eq!(coins(&server), before, "문밖에서는 살 수 없다");

        let mut seq = 0;
        let mut walk = |server: &mut Server, z: f32, count: u32| {
            for _ in 0..count {
                seq += 1;
                client.send(
                    server_addr,
                    &ClientMsg::Input {
                        frames: vec![frame(seq, 0.0, z)],
                    }
                    .encode(),
                );
                deliver(server);
                server.tick(TICK_DT);
            }
        };
        walk(&mut server, -b.door_side, 30);
        let zone = |server: &Server| server.world.get::<InZone>(me).unwrap().0;
        assert_eq!(zone(&server), shop.zone, "문에 닿으면 들어간다");
        server.world.insert(me, Transform::at(shop.position));
        client.send(server_addr, &buy(2).encode());
        deliver(&mut server);
        assert_eq!(coins(&server), before - shop.stock[0].1);

        // 여러 개는 한꺼번에. 돈이 모자라면 하나도 사지 않는다
        let (item, price) = shop.stock[0];
        let many = |server: &mut Server, request, count| {
            let msg = ClientMsg::Buy {
                request,
                shop: index as u16,
                item,
                count,
            };
            client.send(server_addr, &msg.encode());
            deliver(server);
            let w = &server.clients.values().next().unwrap().wallet;
            (w.coins, w.count(item))
        };
        let left = before - price;
        assert_eq!(many(&mut server, 3, 3), (left - price * 3, 4));
        for (request, count) in [(4, 99), (5, 0), (6, u16::MAX)] {
            let now = many(&mut server, request, count);
            assert_eq!(now, (left - price * 3, 4), "{count}개");
        }
    }

    #[test]
    fn rejects_wrong_version() {
        let (mut server, server_addr) = new_server(&MemoryStore::new());
        let mut client = client_of(server_addr);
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
        let obstacles = server.world.resource::<SharedMap>().clone();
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
                    stance: if (40..60).contains(&i) {
                        Stance::Crouch
                    } else {
                        Stance::Stand
                    },
                    look: Some(Look {
                        yaw: i as f32 * 0.03,
                        pitch: 0.2,
                    }),
                    face_look: i > 100,
                    lean: 1,
                    ..Default::default()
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
                let body = Body::from_state(st);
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

    // ───────── 주민·안내·친구 ─────────

    fn put(server: &mut Server, e: Entity, zone: terrive_shared::map::ZoneId, at: Vec3) {
        server.world.insert(e, Transform::at(at));
        server.world.insert(e, InZone(zone));
    }

    fn addr_of_account(server: &Server, account: u64) -> SocketAddr {
        server.addr_of(account).expect("접속해 있어야 한다")
    }

    #[test]
    fn residents_keep_their_routine_all_day() {
        let store = MemoryStore::new();
        let (mut server, _) = new_server(&store);
        server.spawn_residents();
        let map: SharedMap = server.world.resource::<SharedMap>().clone();
        // 하루와 조금 더 (게임 하루는 24분)
        let minutes = 26;
        for minute in 0..minutes * 2 {
            for _ in 0..TICK_RATE * 30 {
                server.tick(TICK_DT);
            }
            let hour = server.clock().hour();
            for (i, w) in server.residents.iter().enumerate() {
                let (spot, _) = terrive_shared::people::plan(i, hour);
                // 일과가 바뀐 지 게임 두 시간이 지났으면 도착해 있어야 한다
                let settled = hour >= 2.0
                    && (0..=8)
                        .all(|q| terrive_shared::people::plan(i, hour - q as f64 * 0.25).0 == spot);
                if !settled {
                    continue;
                }
                let zone = server.world.get::<InZone>(w.entity).unwrap().0;
                let at = server.world.get::<Transform>(w.entity).unwrap().position;
                let name = terrive_shared::people::ALL[i].name;
                if matches!(spot, terrive_shared::people::Spot::Home(_)) {
                    assert!(
                        map.zone(zone).is_none(),
                        "{name} {hour:.1}시 집에 없음 {zone} {:?} 집 {:?}",
                        server.world.get::<Transform>(w.entity).unwrap().position,
                        map.house_entrances
                    );
                    continue;
                }
                let (want_zone, want) = terrive_shared::people::spot_position(spot, &map).unwrap();
                assert_eq!(zone, want_zone, "{minute} {name} {hour:.1}시 {at:?}");
                let d = terrive_shared::map::horizontal_distance(at, want);
                assert!(
                    d < 1.8,
                    "{name} {hour:.1}시: {d:.1}m 떨어짐 {at:?} / {want:?}"
                );
            }
        }
    }

    #[test]
    fn guide_runs_from_look_to_first_furniture() {
        use terrive_shared::people;
        let store = MemoryStore::new();
        let (mut server, addr) = new_server(&store);
        server.spawn_residents();
        let mut c = client_of(addr);
        let (e, account) = join(&mut server, addr, &mut c, 1);
        let me = addr_of_account(&server, account);
        let guide = |s: &Server| s.profiles[&account].me.guide;
        assert_eq!(guide(&server), Guide::Look);

        // 갖고 있지 않은 옷은 입을 수 없다
        use terrive_shared::avatar::Field;
        let avatar = Avatar::default()
            .with(Field::Hair, 1)
            .with(Field::Eyes, 5)
            .with(Field::Outfit, 1)
            .with(Field::Back, 1);
        server.on_set_look(me, 1, "하루", avatar);
        assert_eq!(server.clients[&me].name, "테스터", "주민 이름은 쓸 수 없다");
        server.on_set_look(me, 2, "  민트 ", avatar);
        assert_eq!(server.clients[&me].name, "민트");
        let saved = server.profiles[&account].me.avatar;
        let want = Avatar::default().with(Field::Hair, 1).with(Field::Eyes, 5);
        assert_eq!(saved, want);
        assert_eq!(guide(&server), Guide::Meet);

        let greeter = server.residents[people::GREETER as usize].entity;
        put(&mut server, e, OUTDOOR, Vec3::new(40.0, 0.0, 0.0));
        server.on_talk(me, 3, greeter.to_bits());
        assert_eq!(guide(&server), Guide::Meet, "멀리서는 말을 걸 수 없다");
        put(&mut server, e, OUTDOOR, people::GREETER_SPOT + Vec3::X);
        server.on_talk(me, 4, greeter.to_bits());
        assert_eq!(guide(&server), Guide::ClockIn);

        // 한밤이라도 안내 중에는 일할 수 있다
        server
            .world
            .resource_mut::<WorldClock>()
            .set(0, 23.0 * 3600.0);
        let map: SharedMap = server.world.resource::<SharedMap>().clone();
        let seat = map
            .seats
            .iter()
            .position(|s| s.kind == terrive_shared::map::SeatKind::Desk)
            .unwrap();
        put(
            &mut server,
            e,
            terrive_shared::map::OFFICE,
            map.seats[seat].position,
        );
        let before = server.clients[&me].wallet.coins;
        for _ in 0..TICK_RATE * 40 {
            // 앉기 입력을 보낸 뒤 그대로 있는 것과 같다
            let c = server.clients.get_mut(&me).unwrap();
            c.last_action = Action::Sit(seat as u16);
            c.last_heard = Instant::now();
            server.tick(TICK_DT);
        }
        assert_eq!(guide(&server), Guide::Buy);
        assert!(server.clients[&me].wallet.coins >= before + guide::FIRST_PAY);

        let shop = map
            .shops
            .iter()
            .position(|s| s.name == "생활용품점")
            .unwrap();
        put(
            &mut server,
            e,
            map.shops[shop].zone,
            map.shops[shop].position,
        );
        server.on_buy(me, 5, shop as u16, items::RUG, 1);
        assert_eq!(guide(&server), Guide::Place);
        put(&mut server, e, OUTDOOR, map.house_entrances[0]);
        server.on_enter_home(me, 6, None);
        server.on_use(me, 7, items::RUG);
        assert_eq!(guide(&server), Guide::Done);

        // 다시 접속해도 그대로
        let (mut again, addr) = {
            std::thread::sleep(Duration::from_millis(100));
            new_server(&store)
        };
        let mut c = client_of(addr);
        let (_, id) = join(&mut again, addr, &mut c, 1);
        assert_eq!(again.profiles[&id].me.guide, Guide::Done);
        assert_eq!(again.clients[&addr_of_account(&again, id)].name, "민트");
    }

    #[test]
    fn favours_are_taken_done_and_paid_once() {
        let store = MemoryStore::new();
        let (mut server, addr) = new_server(&store);
        server.spawn_residents();
        let mut c = client_of(addr);
        let (e, account) = join(&mut server, addr, &mut c, 1);
        let me = addr_of_account(&server, account);
        server.on_give_up(me, 1, true);
        let greeter = server.residents[0].entity;
        let at = server.world.get::<Transform>(greeter).unwrap().position;
        put(&mut server, e, OUTDOOR, at + Vec3::X);
        server.on_talk(me, 2, greeter.to_bits());
        let f = server.profiles[&account].me.favour.expect("부탁");
        assert_eq!(f.from, 0);
        // 꾸러미는 버리거나 써서 없앨 수 없다
        server
            .clients
            .get_mut(&me)
            .unwrap()
            .wallet
            .add(items::PARCEL, 1);
        let parcels = server.clients[&me].wallet.count(items::PARCEL);
        server.on_drop(me, 3, items::PARCEL, 1);
        server.on_use(me, 4, items::PARCEL);
        assert_eq!(server.clients[&me].wallet.count(items::PARCEL), parcels);

        // 받을 사람에게 가져다준다
        server
            .clients
            .get_mut(&me)
            .unwrap()
            .wallet
            .add(f.item, f.count);
        let target = server.residents[f.to as usize].entity;
        put(&mut server, target, OUTDOOR, at);
        let before = server.clients[&me].wallet.coins;
        server.on_talk(me, 5, target.to_bits());
        assert!(server.profiles[&account].me.favour.is_none());
        assert!(server.clients[&me].wallet.coins >= before + f.reward);
        // 오늘은 같은 사람에게서 또 받지 않는다
        put(&mut server, greeter, OUTDOOR, at);
        server.on_talk(me, 6, greeter.to_bits());
        assert!(server.profiles[&account].me.favour.is_none());
    }

    #[test]
    fn friends_whisper_invite_and_guestbook() {
        use terrive_shared::protocol::SocialOp;
        let store = MemoryStore::new();
        let (mut server, addr) = new_server(&store);
        let (mut a, mut b) = (client_of(addr), client_of(addr));
        let (ea, ida) = join(&mut server, addr, &mut a, 1);
        let (eb, idb) = join(&mut server, addr, &mut b, 2);
        let (pa, pb) = (addr_of_account(&server, ida), addr_of_account(&server, idb));

        // 친구가 아니면 귓속말도 초대도 되지 않는다
        drain(&mut b);
        server.on_whisper(pa, 1, idb, "안녕");
        server.on_social(pa, 2, SocialOp::Invite, idb);
        server.on_social(pb, 1, SocialOp::AcceptInvite, ida);
        assert_eq!(server.place_of(pb).unwrap().0, OUTDOOR);
        // 신청하지 않은 사람을 멋대로 친구로 만들 수 없다
        server.on_social(pb, 2, SocialOp::AcceptFriend, ida);
        assert!(!server.profiles[&idb].is_friend(ida));

        server.on_social(pa, 3, SocialOp::AskFriend, eb.to_bits());
        server.on_social(pb, 3, SocialOp::AcceptFriend, ida);
        assert!(server.profiles[&ida].is_friend(idb) && server.profiles[&idb].is_friend(ida));
        server.on_whisper(pa, 4, idb, "놀러 와요");
        let got = pump_for(&mut server, &mut b, |m| {
            matches!(m, ServerMsg::Whisper { .. })
        });
        assert!(got.iter().any(
            |m| matches!(m, ServerMsg::Whisper { text, mine: false, .. } if text == "놀러 와요")
        ));

        // 집에 있을 때만 초대할 수 있고, 초대받으면 어디서든 들어간다
        server.on_social(pa, 5, SocialOp::Invite, idb);
        server.on_social(pb, 4, SocialOp::AcceptInvite, ida);
        assert_eq!(server.place_of(pb).unwrap().0, OUTDOOR);
        let home = home_zone_of(ida);
        put(&mut server, ea, home, Vec3::ZERO);
        put(&mut server, eb, OUTDOOR, Vec3::new(30.0, 0.0, 1.0));
        server.on_social(pa, 6, SocialOp::Invite, idb);
        server.on_social(pb, 5, SocialOp::AcceptInvite, ida);
        assert_eq!(server.place_of(pb).unwrap().0, home);
        assert!((server.clients[&pb].return_to.x - 30.0).abs() < 0.01);

        server.on_write_note(pa, 7, "내가 쓰기");
        server.on_write_note(pb, 6, "집이 예뻐요");
        let notes = &server.profiles[&ida].notes;
        assert_eq!(notes.len(), 1);
        assert_eq!(
            (notes[0].account, notes[0].text.as_str()),
            (idb, "집이 예뻐요")
        );

        server.on_social(pb, 7, SocialOp::Unfriend, ida);
        assert!(!server.profiles[&ida].is_friend(idb) && !server.profiles[&idb].is_friend(ida));
    }
}
