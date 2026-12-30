//! Terrive 네트워크 프로토콜 (UDP)
//!
//! 패킷 = MAGIC(u32) + 종류(u8) + 내용
//!
//! 접속 흐름:
//!   클라이언트 → Hello (응답이 올 때까지 0.5초마다 재전송. 계정 토큰 포함)
//!   서버 → (저장소에서 계정·캐릭터를 불러온 뒤) Welcome (계정 번호, 내 엔티티, 월드 시드)
//!   클라이언트 → Input (매 틱, 순번 붙은 최근 입력 여러 개를 겹쳐서. 패킷이 사라져도 다음 패킷이 채운다)
//!   서버 → Snapshot (3틱마다, 같은 구역의 가까운 존재들의 상태와 "몇 번 입력까지 처리했는지". 여러 패킷으로 나뉠 수 있음)
//!   클라이언트 → Bye (종료 시). 5초간 소식이 없으면 서버가 정리한다.
//!
//! 그 밖에:
//!   감정 표현·앉기는 Input 안에 동작으로 매 틱 실린다 (상태라서 사라져도 다음 입력이 채운다).
//!   Chat: 클라이언트가 같은 말을 순번과 함께 몇 번 겹쳐 보내고, 서버는 순번으로 중복을 거른 뒤
//!         같은 구역 가까운 사람들에게 두 번 전한다 (받는 쪽은 말 번호로 중복을 거른다).
//!   WhoIs → Names: 처음 보는 사람의 이름을 물어본다. 답이 없으면 잠시 뒤 다시 묻는다.
//!   Buy / UseItem: 요청 번호와 함께 몇 번 겹쳐 보내고 서버가 번호로 중복을 거른다.
//!         결과는 Notice(알림)와 Wallet(지갑 전체)으로 온다. Wallet은 바뀔 때와 몇 초마다 다시 온다.

use terrive_math::Vec3;
use terrive_net::{MAX_PACKET, Reader, Writer};

use crate::avatar::Avatar;
use crate::components::{Action, Emote, Look, MoveInput, Pose, Stance, Vault};
use crate::home::{DecorPiece, MAX_DECOR};
use crate::items::{ItemId, MAX_SLOTS};
use crate::map::ZoneId;
use crate::profile::{MAX_FRIENDS, MAX_NOTES, Progress};
use crate::profile::{read_avatar, write_avatar};
use crate::work::WorkDay;

pub const MAGIC: u32 = 0x5452_5631; // "TRV1"
pub const DEFAULT_PORT: u16 = 7777;
/// 이 시간 동안 아무 패킷도 없으면 연결이 끊긴 것으로 본다
pub const TIMEOUT_SECS: f32 = 5.0;
pub const MAX_PLAYERS: usize = 64;
/// Input 패킷 하나에 겹쳐 담는 최근 입력 수
pub const MAX_INPUTS_PER_PACKET: usize = 8;
/// 계정 토큰 길이 (바이트)
pub const TOKEN_LEN: usize = 32;
/// 이름 최대 글자 수
pub const MAX_NAME_CHARS: usize = 12;
/// 채팅 한 줄 최대 글자 수
pub const MAX_CHAT_CHARS: usize = 100;
/// WhoIs 한 번에 물어볼 수 있는 사람 수
pub const MAX_WHOIS: usize = 7;

const HEADER: usize = 5;
const SNAPSHOT_HEADER: usize = 4 + 8 + 8 + 4 + 2;
// 끝의 1 + 3 + 20: 자세 깃발, 시선, 장애물 넘기 (없으면 보내지 않지만 가장 클 때로 센다)
const ENTITY_STATE_SIZE: usize = 8 + 2 + 12 + 4 + 4 + 4 + 12 + 8 + 1 + 3 + 1 + 1 + 3 + 20;
/// 스냅샷 패킷 하나에 담을 수 있는 엔티티 수
pub const ENTITIES_PER_SNAPSHOT: usize =
    (MAX_PACKET - HEADER - SNAPSHOT_HEADER) / ENTITY_STATE_SIZE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SocialOp {
    AskFriend,
    AcceptFriend,
    Unfriend,
    Invite,
    AcceptInvite,
    /// 신청·초대 거절
    Decline,
}

impl SocialOp {
    const ALL: [SocialOp; 6] = [
        SocialOp::AskFriend,
        SocialOp::AcceptFriend,
        SocialOp::Unfriend,
        SocialOp::Invite,
        SocialOp::AcceptInvite,
        SocialOp::Decline,
    ];
}

/// 친구가 지금 있는 곳
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Whereabouts {
    Offline,
    Outside,
    Office,
    OwnHome,
    OtherHome,
}

impl Whereabouts {
    const ALL: [Whereabouts; 5] = [
        Whereabouts::Offline,
        Whereabouts::Outside,
        Whereabouts::Office,
        Whereabouts::OwnHome,
        Whereabouts::OtherHome,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendView {
    pub account: u64,
    pub name: String,
    pub place: Whereabouts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskView {
    /// 집 초대인지 (아니면 친구 신청)
    pub invite: bool,
    pub account: u64,
    pub name: String,
}

/// 한 번에 기다리는 신청·초대 수
pub const MAX_ASKS: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub enum ClientMsg {
    Hello {
        version: u32,
        name: String,
        /// 이 기기에 저장된 계정 비밀 토큰. 서버는 해시만 보관한다.
        token: [u8; TOKEN_LEN],
    },
    /// 순번이 이어지는 최근 입력들 (오래된 것부터)
    Input {
        frames: Vec<InputFrame>,
    },
    Bye,
    /// 근처 사람들에게 하는 말. seq는 이 접속에서 1부터 늘어난다 (중복 전송 걸러내기용).
    Chat {
        seq: u32,
        text: String,
    },
    /// 이 엔티티들의 이름을 알려 달라
    WhoIs {
        ids: Vec<u64>,
    },
    /// 가게에서 물건 사고팔기 (가게가 사 주는 물건이면 판다). request는 이 접속에서 늘어나는 요청 번호.
    Buy {
        request: u32,
        shop: u16,
        item: ItemId,
        count: u16,
    },
    /// 가방의 물건 하나 쓰기 (집에서 가구를 쓰면 놓는다)
    UseItem {
        request: u32,
        item: ItemId,
    },
    /// 집 입구에서 집에 들어가기. host가 없으면 내 집, 있으면 그 사람(엔티티)의 집
    EnterHome {
        request: u32,
        host: Option<u64>,
    },
    /// 집 출구에서 나가기
    LeaveHome {
        request: u32,
    },
    /// 지금 집에 있는 이웃 목록을 달라
    ListHomes,
    /// 내 집에 놓인 가구를 가방에 집어넣기
    PickUp {
        request: u32,
        piece: u32,
    },
    /// 낚싯대를 당긴다 (물고기가 물었을 때 당기면 잡는다)
    Reel {
        request: u32,
    },
    /// 내 집 화분 돌보기: 다 자랐으면 거두고, 아니면 물을 준다
    Tend {
        request: u32,
        slot: u8,
    },
    /// 가방의 물건을 발밑에 내려놓기 (count개)
    Drop {
        request: u32,
        item: ItemId,
        count: u32,
    },
    /// 바닥에 놓인 물건 줍기
    /// 이름과 외형 정하기 (빈 이름이면 그대로)
    SetLook {
        request: u32,
        name: String,
        avatar: Avatar,
    },
    /// 주민에게 말 걸기 (엔티티 번호)
    Talk {
        request: u32,
        entity: u64,
    },
    /// 친구·초대. `who`: 친구 신청이면 엔티티 번호, 나머지는 계정 번호
    Social {
        request: u32,
        op: SocialOp,
        who: u64,
    },
    /// 귓속말 (친구에게만)
    Whisper {
        request: u32,
        to: u64,
        text: String,
    },
    /// 지금 있는 집의 방명록에 남기기
    WriteNote {
        request: u32,
        text: String,
    },
    /// 그만두기: 받은 부탁(false) 또는 첫 안내(true)
    GiveUp {
        request: u32,
        guide: bool,
    },
    Take {
        request: u32,
        id: u32,
    },
    /// 출발 깃발 앞에서 달리기 경주를 시작한다 (달리는 중이면 그만둔다)
    Race {
        request: u32,
    },
}

/// 달리는 중이 아님
pub const NOT_RACING: u8 = u8::MAX;

/// 화분 하나의 보이는 상태
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlotView {
    /// 심은 씨앗 (0이면 빈 화분)
    pub seed: ItemId,
    pub stage: crate::garden::Stage,
    pub wet: bool,
}

/// 낚시 상태
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FishState {
    #[default]
    Idle,
    /// 기다리는 중
    Waiting,
    /// 물었다! 지금 당겨야 한다
    Bite,
}

/// 글에서 제어 문자를 빼고, 앞뒤 공백을 지우고, 최대 글자 수로 자른다
pub fn clean_text(text: &str, max_chars: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// 한 틱의 입력
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputFrame {
    pub seq: u32,
    /// 월드 기준 수평 이동 방향 (x, z), 길이 0~1
    pub dir_x: f32,
    pub dir_z: f32,
    pub run: bool,
    /// 천천히 걷기
    pub walk: bool,
    pub jump: bool,
    /// 점프 키를 누르고 있다 (높이 뛰기)
    pub jump_held: bool,
    pub stance: Stance,
    pub look: Option<Look>,
    pub face_look: bool,
    pub lean: i8,
    pub action: Action,
}

impl InputFrame {
    pub fn from_input(seq: u32, input: &MoveInput) -> Self {
        Self {
            seq,
            dir_x: input.direction.x,
            dir_z: input.direction.z,
            run: input.run,
            walk: input.walk,
            jump: input.jump,
            jump_held: input.jump_held,
            stance: input.stance,
            // 서버가 받을 값 그대로 예측한다
            look: input.look.map(Look::rounded),
            face_look: input.face_look,
            lean: input.lean.signum(),
            action: input.action,
        }
    }

    /// 이동 규칙에 넣을 입력. 길이 1을 넘는 방향은 1로 줄인다 (속도 조작 방지).
    pub fn to_input(&self) -> MoveInput {
        let mut direction = Vec3::new(self.dir_x, 0.0, self.dir_z);
        if direction.length() > 1.0 {
            direction = direction.normalize();
        }
        MoveInput {
            direction,
            run: self.run,
            walk: self.walk,
            jump: self.jump,
            jump_held: self.jump_held,
            stance: self.stance,
            look: self.look,
            face_look: self.face_look,
            lean: self.lean.signum(),
            action: self.action,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerMsg {
    Welcome {
        /// 계정 번호 (다시 접속해도 같다)
        client_id: u64,
        /// 서버 월드에서 내 캐릭터의 엔티티 번호
        entity: u64,
        world_seed: u64,
        tick_rate: u32,
    },
    Reject {
        reason: String,
    },
    Snapshot(Snapshot),
    /// 누군가 한 말. id는 서버 전체에서 늘어나는 말 번호 (중복 걸러내기용).
    Chat {
        id: u32,
        entity: u64,
        text: String,
    },
    /// WhoIs에 대한 답: (엔티티, 이름, 외형)
    Names {
        entries: Vec<(u64, String, Avatar)>,
    },
    /// 내 지갑과 가방 전체
    Wallet {
        coins: i64,
        items: Vec<(ItemId, u32)>,
    },
    /// 화면에 잠깐 보여 줄 알림 (산 물건, 돈이 모자람 등)
    Notice {
        text: String,
    },
    /// 오늘 내 근무 기록과 지금 일하는 중인지
    Work {
        today: WorkDay,
        working: bool,
    },
    /// 지금 자기 집에 있는 이웃: (엔티티, 이름)
    Homes {
        entries: Vec<(u64, String)>,
    },
    /// 이 집 구역에 놓인 가구 전체와 집주인 이름
    Decor {
        zone: u16,
        owner: String,
        pieces: Vec<DecorPiece>,
    },
    /// 내 낚시 상태
    Fishing {
        state: FishState,
    },
    /// 이 집 구역의 화분들
    Garden {
        zone: u16,
        plots: Vec<PlotView>,
    },
    /// 내 경주: 다음에 지날 깃발 번호 (NOT_RACING이면 달리는 중이 아님)와 지금까지 걸린 시간
    Race {
        next: u8,
        elapsed_ms: u32,
    },
    /// 달리기 순위표 (빠른 순, (이름, 밀리초))
    RaceBoard {
        entries: Vec<(String, u32)>,
    },
    /// 운동장 공 (바깥에 있는 사람에게 스냅샷과 함께 보낸다)
    Ball {
        tick: u32,
        position: Vec3,
        velocity: Vec3,
        /// (서쪽 팀, 동쪽 팀) 점수
        score: (u16, u16),
    },
    /// 내 둘레(같은 구역)의 바닥에 놓인 물건 전체 (가까운 것부터 MAX_GROUND개까지)
    Ground {
        items: Vec<GroundItem>,
    },
    /// 내 이름과 진행 (바뀔 때와 몇 초마다)
    Me {
        name: String,
        progress: Progress,
    },
    /// 친구들과, 대답을 기다리는 부탁
    Friends {
        friends: Vec<FriendView>,
        asks: Vec<AskView>,
    },
    Whisper {
        id: u32,
        /// 상대 이름
        name: String,
        text: String,
        /// 내가 보낸 말이 전해졌다는 알림
        mine: bool,
    },
    /// 지금 있는 집의 방명록 (이름, 글)
    Notes {
        zone: ZoneId,
        entries: Vec<(String, String)>,
    },
}

/// 한 번에 알려 주는 바닥 물건 수
pub const MAX_GROUND: usize = 48;

/// 바닥에 놓인 물건
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundItem {
    pub id: u32,
    pub item: ItemId,
    pub count: u32,
    pub position: Vec3,
    pub yaw: f32,
}

/// 없는 시각(None)은 이 값으로 보낸다
const NO_TIME: u16 = u16::MAX;

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub tick: u32,
    pub day: u64,
    pub time_of_day: f64,
    /// 서버가 마지막으로 처리한 이 클라이언트의 입력 순번
    pub ack_input: u32,
    pub entities: Vec<EntityState>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntityState {
    pub id: u64,
    /// 있는 구역
    pub zone: u16,
    pub position: Vec3,
    pub yaw: f32,
    pub vertical_speed: f32,
    pub ground_speed: f32,
    /// 수평 속도 (x, z): 관성이 있어 예측을 서버 상태에서 다시 시작할 때 필요하다
    pub velocity: Vec3,
    /// 미리 눌러 둔 점프의 남은 시간 (초)
    pub jump_buffer: f32,
    /// 벽을 타는 중이면 벽 바깥 방향 (x, z), 아니면 0
    pub climb: Vec3,
    pub on_ground: bool,
    /// 생김새 번호 (클라이언트 팔레트에서 색을 고른다)
    /// 외형의 도장과 주민 번호 (avatar::resident_tag). 외형 자체는 WhoIs로 묻는다
    pub look: u32,
    /// 지금 하고 있는 동작
    pub pose: Pose,
    pub stance: Stance,
    pub look_at: Option<Look>,
    pub face_look: bool,
    pub lean: i8,
    pub vault: Option<Vault>,
}

/// 자세 깃발: 0~1 자세, 2 시선 있음, 3 보는 쪽 향하기, 4 왼쪽 기울이기, 5 오른쪽, 6 넘는 중
fn stance_flags(stance: Stance, look: bool, face_look: bool, lean: i8, vault: bool) -> u8 {
    stance.code()
        | (look as u8) << 2
        | (face_look as u8) << 3
        | ((lean < 0) as u8) << 4
        | ((lean > 0) as u8) << 5
        | (vault as u8) << 6
}

/// 깃발에서 기울이기 (둘 다 켜져 있으면 잘못된 값)
fn lean_of(flags: u8) -> Option<i8> {
    match flags >> 4 & 3 {
        0 => Some(0),
        1 => Some(-1),
        2 => Some(1),
        _ => None,
    }
}

fn write_look(w: &mut Writer, look: Option<Look>) {
    if let Some(l) = look {
        let (yaw, pitch) = l.to_wire();
        w.u16(yaw).u8(pitch as u8);
    }
}

fn read_look(r: &mut Reader, flags: u8) -> Option<Option<Look>> {
    if flags & 4 == 0 {
        return Some(None);
    }
    let yaw = r.u16()?;
    Some(Some(Look::from_wire(yaw, r.u8()? as i8)))
}

fn write_action(w: &mut Writer, a: Action) {
    match a {
        Action::None => w.u8(0),
        Action::Wave => w.u8(1),
        Action::Clap => w.u8(2),
        Action::Dance => w.u8(3),
        Action::Sit(seat) => w.u8(4).u16(seat),
        Action::Fish => w.u8(5),
        Action::SitGround => w.u8(6),
        Action::Lie => w.u8(7),
        Action::Emote(e) => w.u8(8 + e as u8),
    };
}

fn read_action(r: &mut Reader) -> Option<Action> {
    Some(match r.u8()? {
        0 => Action::None,
        1 => Action::Wave,
        2 => Action::Clap,
        3 => Action::Dance,
        4 => Action::Sit(r.u16()?),
        5 => Action::Fish,
        6 => Action::SitGround,
        7 => Action::Lie,
        c => Action::Emote(*Emote::ALL.get(c as usize - 8)?),
    })
}

fn header(kind: u8) -> Writer {
    let mut w = Writer::new();
    w.u32(MAGIC).u8(kind);
    w
}

fn open(bytes: &[u8]) -> Option<(u8, Reader<'_>)> {
    let mut r = Reader::new(bytes);
    if r.u32()? != MAGIC {
        return None;
    }
    let kind = r.u8()?;
    Some((kind, r))
}

impl ClientMsg {
    pub fn encode(&self) -> Vec<u8> {
        let w = match self {
            ClientMsg::Hello {
                version,
                name,
                token,
            } => {
                let mut w = header(1);
                w.u32(*version).string(name).bytes(token);
                w
            }
            ClientMsg::Input { frames } => {
                debug_assert!(!frames.is_empty() && frames.len() <= MAX_INPUTS_PER_PACKET);
                let mut w = header(2);
                w.u32(frames.first().map_or(0, |f| f.seq))
                    .u8(frames.len() as u8);
                for f in frames {
                    w.f32(f.dir_x).f32(f.dir_z).u8(f.run as u8
                        | (f.jump as u8) << 1
                        | (f.jump_held as u8) << 2
                        | (f.walk as u8) << 3);
                    w.u8(stance_flags(
                        f.stance,
                        f.look.is_some(),
                        f.face_look,
                        f.lean,
                        false,
                    ));
                    write_look(&mut w, f.look);
                    write_action(&mut w, f.action);
                }
                w
            }
            ClientMsg::Bye => header(3),
            ClientMsg::Chat { seq, text } => {
                let mut w = header(4);
                w.u32(*seq).text(text);
                w
            }
            ClientMsg::Buy {
                request,
                shop,
                item,
                count,
            } => {
                let mut w = header(6);
                w.u32(*request).u16(*shop).u16(*item).u16(*count);
                w
            }
            ClientMsg::UseItem { request, item } => {
                let mut w = header(7);
                w.u32(*request).u16(*item);
                w
            }
            ClientMsg::EnterHome { request, host } => {
                let mut w = header(8);
                w.u32(*request).bool(host.is_some()).u64(host.unwrap_or(0));
                w
            }
            ClientMsg::LeaveHome { request } => {
                let mut w = header(9);
                w.u32(*request);
                w
            }
            ClientMsg::ListHomes => header(10),
            ClientMsg::PickUp { request, piece } => {
                let mut w = header(11);
                w.u32(*request).u32(*piece);
                w
            }
            ClientMsg::Reel { request } => {
                let mut w = header(12);
                w.u32(*request);
                w
            }
            ClientMsg::Tend { request, slot } => {
                let mut w = header(13);
                w.u32(*request).u8(*slot);
                w
            }
            ClientMsg::Race { request } => {
                let mut w = header(14);
                w.u32(*request);
                w
            }
            ClientMsg::Drop {
                request,
                item,
                count,
            } => {
                let mut w = header(15);
                w.u32(*request).u16(*item).u32(*count);
                w
            }
            ClientMsg::SetLook {
                request,
                name,
                avatar,
            } => {
                let mut w = header(17);
                w.u32(*request).string(name);
                write_avatar(&mut w, avatar);
                w
            }
            ClientMsg::Talk { request, entity } => {
                let mut w = header(18);
                w.u32(*request).u64(*entity);
                w
            }
            ClientMsg::Social { request, op, who } => {
                let mut w = header(19);
                w.u32(*request).u8(*op as u8).u64(*who);
                w
            }
            ClientMsg::Whisper { request, to, text } => {
                let mut w = header(20);
                w.u32(*request).u64(*to).text(text);
                w
            }
            ClientMsg::WriteNote { request, text } => {
                let mut w = header(21);
                w.u32(*request).text(text);
                w
            }
            ClientMsg::GiveUp { request, guide } => {
                let mut w = header(22);
                w.u32(*request).bool(*guide);
                w
            }
            ClientMsg::Take { request, id } => {
                let mut w = header(16);
                w.u32(*request).u32(*id);
                w
            }
            ClientMsg::WhoIs { ids } => {
                debug_assert!(ids.len() <= MAX_WHOIS);
                let mut w = header(5);
                w.u8(ids.len() as u8);
                for id in ids {
                    w.u64(*id);
                }
                w
            }
        };
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (kind, mut r) = open(bytes)?;
        let msg = match kind {
            1 => ClientMsg::Hello {
                version: r.u32()?,
                name: r.string()?,
                token: r.array()?,
            },
            2 => {
                let first = r.u32()?;
                let count = r.u8()? as usize;
                if count == 0 || count > MAX_INPUTS_PER_PACKET {
                    return None;
                }
                let mut frames = Vec::with_capacity(count);
                for i in 0..count {
                    let dir_x = r.f32()?;
                    let dir_z = r.f32()?;
                    let flags = r.u8()?;
                    if flags > 15 {
                        return None;
                    }
                    let body = r.u8()?;
                    if body > 63 {
                        return None;
                    }
                    let look = read_look(&mut r, body)?;
                    let action = read_action(&mut r)?;
                    frames.push(InputFrame {
                        seq: first.checked_add(i as u32)?,
                        dir_x,
                        dir_z,
                        run: flags & 1 != 0,
                        walk: flags & 8 != 0,
                        jump: flags & 2 != 0,
                        jump_held: flags & 4 != 0,
                        stance: Stance::from_code(body & 3)?,
                        look,
                        face_look: body & 8 != 0,
                        lean: lean_of(body)?,
                        action,
                    });
                }
                ClientMsg::Input { frames }
            }
            3 => ClientMsg::Bye,
            4 => ClientMsg::Chat {
                seq: r.u32()?,
                text: r.text()?,
            },
            5 => {
                let count = r.u8()? as usize;
                if count > MAX_WHOIS {
                    return None;
                }
                let mut ids = Vec::with_capacity(count);
                for _ in 0..count {
                    ids.push(r.u64()?);
                }
                ClientMsg::WhoIs { ids }
            }
            6 => ClientMsg::Buy {
                request: r.u32()?,
                shop: r.u16()?,
                item: r.u16()?,
                count: r.u16()?,
            },
            7 => ClientMsg::UseItem {
                request: r.u32()?,
                item: r.u16()?,
            },
            8 => {
                let request = r.u32()?;
                let has_host = r.bool()?;
                let host = r.u64()?;
                ClientMsg::EnterHome {
                    request,
                    host: has_host.then_some(host),
                }
            }
            9 => ClientMsg::LeaveHome { request: r.u32()? },
            10 => ClientMsg::ListHomes,
            12 => ClientMsg::Reel { request: r.u32()? },
            14 => ClientMsg::Race { request: r.u32()? },
            15 => ClientMsg::Drop {
                request: r.u32()?,
                item: r.u16()?,
                count: r.u32()?,
            },
            17 => ClientMsg::SetLook {
                request: r.u32()?,
                name: r.string()?,
                avatar: read_avatar(&mut r)?,
            },
            18 => ClientMsg::Talk {
                request: r.u32()?,
                entity: r.u64()?,
            },
            19 => ClientMsg::Social {
                request: r.u32()?,
                op: *SocialOp::ALL.get(r.u8()? as usize)?,
                who: r.u64()?,
            },
            20 => ClientMsg::Whisper {
                request: r.u32()?,
                to: r.u64()?,
                text: r.text()?,
            },
            21 => ClientMsg::WriteNote {
                request: r.u32()?,
                text: r.text()?,
            },
            22 => ClientMsg::GiveUp {
                request: r.u32()?,
                guide: r.bool()?,
            },
            16 => ClientMsg::Take {
                request: r.u32()?,
                id: r.u32()?,
            },
            13 => ClientMsg::Tend {
                request: r.u32()?,
                slot: r.u8()?,
            },
            11 => ClientMsg::PickUp {
                request: r.u32()?,
                piece: r.u32()?,
            },
            _ => return None,
        };
        r.is_empty().then_some(msg)
    }
}

impl ServerMsg {
    pub fn encode(&self) -> Vec<u8> {
        let w = match self {
            ServerMsg::Welcome {
                client_id,
                entity,
                world_seed,
                tick_rate,
            } => {
                let mut w = header(1);
                w.u64(*client_id)
                    .u64(*entity)
                    .u64(*world_seed)
                    .u32(*tick_rate);
                w
            }
            ServerMsg::Reject { reason } => {
                let mut w = header(2);
                w.string(reason);
                w
            }
            ServerMsg::Snapshot(s) => {
                let mut w = header(3);
                w.u32(s.tick)
                    .u64(s.day)
                    .f64(s.time_of_day)
                    .u32(s.ack_input)
                    .u16(s.entities.len() as u16);
                for e in &s.entities {
                    w.u64(e.id)
                        .u16(e.zone)
                        .vec3(e.position)
                        .f32(e.yaw)
                        .f32(e.vertical_speed)
                        .f32(e.ground_speed)
                        .f32(e.velocity.x)
                        .f32(e.velocity.z)
                        .f32(e.jump_buffer)
                        .f32(e.climb.x)
                        .f32(e.climb.z)
                        .bool(e.on_ground)
                        .u16(e.look as u16)
                        .u8((e.look >> 16) as u8)
                        .u8(e.pose.code())
                        .u8(stance_flags(
                            e.stance,
                            e.look_at.is_some(),
                            e.face_look,
                            e.lean,
                            e.vault.is_some(),
                        ));
                    write_look(&mut w, e.look_at);
                    if let Some(v) = &e.vault {
                        w.vec3(v.to).f32(v.over).f32(v.left);
                    }
                }
                w
            }
            ServerMsg::Chat { id, entity, text } => {
                let mut w = header(4);
                w.u32(*id).u64(*entity).text(text);
                w
            }
            ServerMsg::Names { entries } => {
                debug_assert!(entries.len() <= MAX_WHOIS);
                let mut w = header(5);
                w.u8(entries.len() as u8);
                for (id, name, avatar) in entries {
                    w.u64(*id).string(name);
                    write_avatar(&mut w, avatar);
                }
                w
            }
            ServerMsg::Wallet { coins, items } => {
                debug_assert!(items.len() <= MAX_SLOTS);
                let mut w = header(6);
                w.u64(*coins as u64).u8(items.len() as u8);
                for (item, n) in items {
                    w.u16(*item).u32(*n);
                }
                w
            }
            ServerMsg::Notice { text } => {
                let mut w = header(7);
                w.text(text);
                w
            }
            ServerMsg::Work { today, working } => {
                let mut w = header(8);
                w.u64(today.day)
                    .u16(today.clock_in.unwrap_or(NO_TIME))
                    .u16(today.clock_out.unwrap_or(NO_TIME))
                    .u32(today.worked_seconds)
                    .u64(today.earned as u64)
                    .bool(*working);
                w
            }
            ServerMsg::Homes { entries } => {
                debug_assert!(entries.len() <= MAX_WHOIS);
                let mut w = header(9);
                w.u8(entries.len() as u8);
                for (id, name) in entries {
                    w.u64(*id).string(name);
                }
                w
            }
            ServerMsg::Decor {
                zone,
                owner,
                pieces,
            } => {
                debug_assert!(pieces.len() <= MAX_DECOR);
                let mut w = header(10);
                w.u16(*zone).string(owner).u8(pieces.len() as u8);
                for p in pieces {
                    w.u32(p.id).u16(p.item).f32(p.x).f32(p.z).f32(p.yaw);
                }
                w
            }
            ServerMsg::Fishing { state } => {
                let mut w = header(11);
                w.u8(*state as u8);
                w
            }
            ServerMsg::Race { next, elapsed_ms } => {
                let mut w = header(14);
                w.u8(*next).u32(*elapsed_ms);
                w
            }
            ServerMsg::RaceBoard { entries } => {
                debug_assert!(entries.len() <= crate::race::LEADERBOARD);
                let mut w = header(15);
                w.u8(entries.len() as u8);
                for (name, ms) in entries {
                    w.string(name).u32(*ms);
                }
                w
            }
            ServerMsg::Garden { zone, plots } => {
                debug_assert!(plots.len() <= crate::garden::PLOTS);
                let mut w = header(13);
                w.u16(*zone).u8(plots.len() as u8);
                for p in plots {
                    w.u16(p.seed).u8(p.stage.code()).bool(p.wet);
                }
                w
            }
            ServerMsg::Ball {
                tick,
                position,
                velocity,
                score,
            } => {
                let mut w = header(12);
                w.u32(*tick)
                    .vec3(*position)
                    .vec3(*velocity)
                    .u16(score.0)
                    .u16(score.1);
                w
            }
            ServerMsg::Me { name, progress } => {
                let mut w = header(17);
                w.string(name);
                progress.write(&mut w);
                w
            }
            ServerMsg::Friends { friends, asks } => {
                debug_assert!(friends.len() <= MAX_FRIENDS && asks.len() <= MAX_ASKS);
                let mut w = header(18);
                w.u8(friends.len() as u8);
                for f in friends {
                    w.u64(f.account).string(&f.name).u8(f.place as u8);
                }
                w.u8(asks.len() as u8);
                for a in asks {
                    w.bool(a.invite).u64(a.account).string(&a.name);
                }
                w
            }
            ServerMsg::Whisper {
                id,
                name,
                text,
                mine,
            } => {
                let mut w = header(19);
                w.u32(*id).string(name).text(text).bool(*mine);
                w
            }
            ServerMsg::Notes { zone, entries } => {
                debug_assert!(entries.len() <= MAX_NOTES);
                let mut w = header(20);
                w.u16(*zone).u8(entries.len() as u8);
                for (name, text) in entries {
                    w.string(name).text(text);
                }
                w
            }
            ServerMsg::Ground { items } => {
                debug_assert!(items.len() <= MAX_GROUND);
                let mut w = header(16);
                w.u8(items.len() as u8);
                for g in items {
                    w.u32(g.id)
                        .u16(g.item)
                        .u32(g.count)
                        .vec3(g.position)
                        .f32(g.yaw);
                }
                w
            }
        };
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (kind, mut r) = open(bytes)?;
        let msg = match kind {
            1 => ServerMsg::Welcome {
                client_id: r.u64()?,
                entity: r.u64()?,
                world_seed: r.u64()?,
                tick_rate: r.u32()?,
            },
            2 => ServerMsg::Reject {
                reason: r.string()?,
            },
            3 => {
                let tick = r.u32()?;
                let day = r.u64()?;
                let time_of_day = r.f64()?;
                let ack_input = r.u32()?;
                let count = r.u16()? as usize;
                if count > ENTITIES_PER_SNAPSHOT {
                    return None;
                }
                let mut entities = Vec::with_capacity(count);
                for _ in 0..count {
                    let mut e = EntityState {
                        id: r.u64()?,
                        zone: r.u16()?,
                        position: r.vec3()?,
                        yaw: r.f32()?,
                        vertical_speed: r.f32()?,
                        ground_speed: r.f32()?,
                        velocity: Vec3::new(r.f32()?, 0.0, r.f32()?),
                        jump_buffer: r.f32()?,
                        climb: Vec3::new(r.f32()?, 0.0, r.f32()?),
                        on_ground: r.bool()?,
                        look: r.u16()? as u32 | (r.u8()? as u32) << 16,
                        pose: Pose::from_code(r.u8()?)?,
                        stance: Stance::Stand,
                        look_at: None,
                        face_look: false,
                        lean: 0,
                        vault: None,
                    };
                    let body = r.u8()?;
                    if body > 127 {
                        return None;
                    }
                    e.stance = Stance::from_code(body & 3)?;
                    e.look_at = read_look(&mut r, body)?;
                    e.face_look = body & 8 != 0;
                    e.lean = lean_of(body)?;
                    if body & 64 != 0 {
                        e.vault = Some(Vault {
                            to: r.vec3()?,
                            over: r.f32()?,
                            left: r.f32()?,
                        });
                    }
                    entities.push(e);
                }
                ServerMsg::Snapshot(Snapshot {
                    tick,
                    day,
                    time_of_day,
                    ack_input,
                    entities,
                })
            }
            4 => ServerMsg::Chat {
                id: r.u32()?,
                entity: r.u64()?,
                text: r.text()?,
            },
            5 => {
                let count = r.u8()? as usize;
                if count > MAX_WHOIS {
                    return None;
                }
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    entries.push((r.u64()?, r.string()?, read_avatar(&mut r)?));
                }
                ServerMsg::Names { entries }
            }
            6 => {
                let coins = r.u64()? as i64;
                let count = r.u8()? as usize;
                if count > MAX_SLOTS {
                    return None;
                }
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push((r.u16()?, r.u32()?));
                }
                ServerMsg::Wallet { coins, items }
            }
            7 => ServerMsg::Notice { text: r.text()? },
            8 => {
                let time = |t: u16| (t != NO_TIME).then_some(t);
                ServerMsg::Work {
                    today: WorkDay {
                        day: r.u64()?,
                        clock_in: time(r.u16()?),
                        clock_out: time(r.u16()?),
                        worked_seconds: r.u32()?,
                        earned: r.u64()? as i64,
                    },
                    working: r.bool()?,
                }
            }
            9 => {
                let count = r.u8()? as usize;
                if count > MAX_WHOIS {
                    return None;
                }
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    entries.push((r.u64()?, r.string()?));
                }
                ServerMsg::Homes { entries }
            }
            10 => {
                let zone = r.u16()?;
                let owner = r.string()?;
                let count = r.u8()? as usize;
                if count > MAX_DECOR {
                    return None;
                }
                let mut pieces = Vec::with_capacity(count);
                for _ in 0..count {
                    pieces.push(DecorPiece {
                        id: r.u32()?,
                        item: r.u16()?,
                        x: r.f32()?,
                        z: r.f32()?,
                        yaw: r.f32()?,
                    });
                }
                ServerMsg::Decor {
                    zone,
                    owner,
                    pieces,
                }
            }
            11 => ServerMsg::Fishing {
                state: match r.u8()? {
                    0 => FishState::Idle,
                    1 => FishState::Waiting,
                    2 => FishState::Bite,
                    _ => return None,
                },
            },
            14 => ServerMsg::Race {
                next: r.u8()?,
                elapsed_ms: r.u32()?,
            },
            15 => {
                let count = r.u8()? as usize;
                if count > crate::race::LEADERBOARD {
                    return None;
                }
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    entries.push((r.string()?, r.u32()?));
                }
                ServerMsg::RaceBoard { entries }
            }
            13 => {
                let zone = r.u16()?;
                let count = r.u8()? as usize;
                if count > crate::garden::PLOTS {
                    return None;
                }
                let mut plots = Vec::with_capacity(count);
                for _ in 0..count {
                    plots.push(PlotView {
                        seed: r.u16()?,
                        stage: crate::garden::Stage::from_code(r.u8()?)?,
                        wet: r.bool()?,
                    });
                }
                ServerMsg::Garden { zone, plots }
            }
            12 => ServerMsg::Ball {
                tick: r.u32()?,
                position: r.vec3()?,
                velocity: r.vec3()?,
                score: (r.u16()?, r.u16()?),
            },
            16 => {
                let count = r.u8()? as usize;
                if count > MAX_GROUND {
                    return None;
                }
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push(GroundItem {
                        id: r.u32()?,
                        item: r.u16()?,
                        count: r.u32()?,
                        position: r.vec3()?,
                        yaw: r.f32()?,
                    });
                }
                ServerMsg::Ground { items }
            }
            17 => ServerMsg::Me {
                name: r.string()?,
                progress: Progress::read(&mut r)?,
            },
            18 => {
                let mut friends = Vec::new();
                for _ in 0..r.u8()? {
                    friends.push(FriendView {
                        account: r.u64()?,
                        name: r.string()?,
                        place: *Whereabouts::ALL.get(r.u8()? as usize)?,
                    });
                }
                let mut asks = Vec::new();
                for _ in 0..r.u8()? {
                    asks.push(AskView {
                        invite: r.bool()?,
                        account: r.u64()?,
                        name: r.string()?,
                    });
                }
                ServerMsg::Friends { friends, asks }
            }
            19 => ServerMsg::Whisper {
                id: r.u32()?,
                name: r.string()?,
                text: r.text()?,
                mine: r.bool()?,
            },
            20 => {
                let zone = r.u16()?;
                let mut entries = Vec::new();
                for _ in 0..r.u8()? {
                    entries.push((r.string()?, r.text()?));
                }
                ServerMsg::Notes { zone, entries }
            }
            _ => return None,
        };
        r.is_empty().then_some(msg)
    }
}

/// 엔티티가 많으면 스냅샷을 패킷 크기에 맞게 여러 개로 나눈다.
pub fn split_snapshot(
    tick: u32,
    day: u64,
    time_of_day: f64,
    ack_input: u32,
    entities: &[EntityState],
) -> Vec<Vec<u8>> {
    let chunks: Vec<&[EntityState]> = if entities.is_empty() {
        vec![&entities[..0]]
    } else {
        entities.chunks(ENTITIES_PER_SNAPSHOT).collect()
    };
    chunks
        .into_iter()
        .map(|chunk| {
            ServerMsg::Snapshot(Snapshot {
                tick,
                day,
                time_of_day,
                ack_input,
                entities: chunk.to_vec(),
            })
            .encode()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(id: u64) -> EntityState {
        EntityState {
            id,
            zone: 1,
            position: Vec3::new(id as f32, 0.5, -2.0),
            yaw: 1.25,
            vertical_speed: -3.0,
            ground_speed: 5.0,
            velocity: Vec3::new(3.0, 0.0, -4.0),
            jump_buffer: 0.05,
            climb: Vec3::new(0.0, 0.0, -1.0),
            on_ground: false,
            look: 3,
            pose: Pose::Emote(Emote::Laugh),
            stance: Stance::Crouch,
            look_at: Some(Look::from_wire(40000, -90)),
            face_look: true,
            lean: -1,
            vault: Some(Vault {
                to: Vec3::new(1.0, 0.0, 2.0),
                over: 0.95,
                left: 0.2,
            }),
        }
    }

    #[test]
    fn client_messages_roundtrip() {
        for m in [
            ClientMsg::Hello {
                version: 1,
                name: "민트".into(),
                token: [7; TOKEN_LEN],
            },
            ClientMsg::Input {
                frames: vec![
                    InputFrame {
                        seq: 42,
                        dir_x: 0.6,
                        dir_z: -0.8,
                        run: true,
                        walk: false,
                        jump: false,
                        jump_held: true,
                        stance: Stance::Prone,
                        look: Some(Look::from_wire(12345, 60)),
                        face_look: true,
                        lean: 1,
                        action: Action::Sit(513),
                    },
                    InputFrame {
                        seq: 43,
                        dir_x: 0.0,
                        dir_z: 1.0,
                        run: false,
                        walk: true,
                        jump: true,
                        jump_held: false,
                        stance: Stance::Stand,
                        look: None,
                        face_look: false,
                        lean: 0,
                        action: Action::Emote(Emote::SwayDance),
                    },
                ],
            },
            ClientMsg::Bye,
            ClientMsg::Chat {
                seq: 3,
                text: "안녕하세요! 오늘 회의는 몇 시죠?".into(),
            },
            ClientMsg::WhoIs {
                ids: vec![1, 2, 99],
            },
            ClientMsg::Buy {
                request: 9,
                shop: 1,
                item: 4,
                count: 12,
            },
            ClientMsg::UseItem {
                request: 10,
                item: 1,
            },
            ClientMsg::EnterHome {
                request: 11,
                host: Some(77),
            },
            ClientMsg::EnterHome {
                request: 12,
                host: None,
            },
            ClientMsg::LeaveHome { request: 13 },
            ClientMsg::ListHomes,
            ClientMsg::Reel { request: 15 },
            ClientMsg::Tend {
                request: 16,
                slot: 2,
            },
            ClientMsg::Race { request: 17 },
            ClientMsg::Drop {
                request: 18,
                item: 4,
                count: 3,
            },
            ClientMsg::Take { request: 19, id: 7 },
            ClientMsg::SetLook {
                request: 20,
                name: "민트".into(),
                avatar: Avatar::from_seed(5),
            },
            ClientMsg::Talk {
                request: 21,
                entity: 1 << 40,
            },
            ClientMsg::Social {
                request: 22,
                op: SocialOp::Decline,
                who: 9,
            },
            ClientMsg::Whisper {
                request: 23,
                to: 9,
                text: "안녕".into(),
            },
            ClientMsg::WriteNote {
                request: 24,
                text: "집이 예뻐요".into(),
            },
            ClientMsg::GiveUp {
                request: 25,
                guide: true,
            },
            ClientMsg::PickUp {
                request: 14,
                piece: 3,
            },
        ] {
            assert_eq!(ClientMsg::decode(&m.encode()), Some(m));
        }
    }

    #[test]
    fn fullest_friend_list_and_notes_fit_one_packet() {
        let name = "가".repeat(MAX_NAME_CHARS);
        let friends = (0..MAX_FRIENDS as u64)
            .map(|account| FriendView {
                account,
                name: name.clone(),
                place: Whereabouts::OwnHome,
            })
            .collect();
        let asks = (0..MAX_ASKS as u64)
            .map(|account| AskView {
                invite: account == 1,
                account,
                name: name.clone(),
            })
            .collect();
        let entries = vec![(name.clone(), "나".repeat(crate::profile::MAX_NOTE_CHARS)); MAX_NOTES];
        for m in [
            ServerMsg::Friends { friends, asks },
            ServerMsg::Notes { zone: 1, entries },
        ] {
            let bytes = m.encode();
            assert!(bytes.len() <= MAX_PACKET, "{}", bytes.len());
            assert_eq!(ServerMsg::decode(&bytes), Some(m));
        }
    }

    #[test]
    fn server_messages_roundtrip() {
        for m in [
            ServerMsg::Welcome {
                client_id: 7,
                entity: 99,
                world_seed: 5,
                tick_rate: 20,
            },
            ServerMsg::Reject {
                reason: "가득 참".into(),
            },
            ServerMsg::Snapshot(Snapshot {
                tick: 100,
                day: 2,
                time_of_day: 43200.5,
                ack_input: 41,
                entities: vec![state(1), state(2)],
            }),
            ServerMsg::Chat {
                id: 77,
                entity: 5,
                text: "반가워요".into(),
            },
            ServerMsg::Names {
                entries: vec![
                    (5, "민트".into(), Avatar::from_seed(3)),
                    (6, "하늘".into(), Avatar::default()),
                ],
            },
            ServerMsg::Wallet {
                coins: 1850,
                items: vec![(1, 2), (4, 99)],
            },
            ServerMsg::Notice {
                text: "커피를 샀어요".into(),
            },
            ServerMsg::Work {
                today: WorkDay {
                    day: 4,
                    clock_in: Some(545),
                    clock_out: None,
                    worked_seconds: 7200,
                    earned: 120,
                },
                working: true,
            },
            ServerMsg::Homes {
                entries: vec![(9, "모카".into())],
            },
            ServerMsg::Fishing {
                state: FishState::Bite,
            },
            ServerMsg::Race {
                next: 2,
                elapsed_ms: 41_250,
            },
            ServerMsg::RaceBoard {
                entries: vec![("민트".into(), 61_000), ("하늘".into(), 72_500)],
            },
            ServerMsg::Garden {
                zone: 1003,
                plots: vec![
                    PlotView {
                        seed: 31,
                        stage: crate::garden::Stage::Sprout,
                        wet: true,
                    },
                    PlotView {
                        seed: 0,
                        stage: crate::garden::Stage::Empty,
                        wet: false,
                    },
                ],
            },
            ServerMsg::Ball {
                tick: 99,
                position: Vec3::new(1.0, 0.35, -2.0),
                velocity: Vec3::new(3.0, 0.0, 0.5),
                score: (2, 5),
            },
            ServerMsg::Ground {
                items: vec![GroundItem {
                    id: 3,
                    item: 1,
                    count: 2,
                    position: Vec3::new(4.0, 0.0, -1.5),
                    yaw: 0.5,
                }],
            },
            ServerMsg::Me {
                name: "민트".into(),
                progress: crate::profile::sample().me,
            },
            ServerMsg::Whisper {
                id: 3,
                name: "하늘".into(),
                text: "놀러 와요".into(),
                mine: false,
            },
            ServerMsg::Notes {
                zone: 1042,
                entries: vec![("하늘".into(), "예뻐요".into())],
            },
            ServerMsg::Decor {
                zone: 1042,
                owner: "민트".into(),
                pieces: vec![DecorPiece {
                    id: 1,
                    item: 11,
                    x: 1.25,
                    z: -2.0,
                    yaw: 1.5,
                }],
            },
        ] {
            assert_eq!(ServerMsg::decode(&m.encode()), Some(m));
        }
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(ClientMsg::decode(b"hello world"), None);
        assert_eq!(ServerMsg::decode(&[]), None);
        let mut bytes = ClientMsg::Bye.encode();
        bytes.push(0); // 뒤에 쓰레기
        assert_eq!(ClientMsg::decode(&bytes), None);
        // 입력 개수 0개, 너무 많음
        let mut w = Writer::new();
        w.u32(MAGIC).u8(2).u32(1).u8(0);
        assert_eq!(ClientMsg::decode(w.as_bytes()), None);
        let mut w = Writer::new();
        w.u32(MAGIC)
            .u8(2)
            .u32(1)
            .u8(MAX_INPUTS_PER_PACKET as u8 + 1);
        assert_eq!(ClientMsg::decode(w.as_bytes()), None);
        let truncated = &ServerMsg::Snapshot(Snapshot {
            tick: 1,
            day: 0,
            time_of_day: 0.0,
            ack_input: 0,
            entities: vec![state(1)],
        })
        .encode()[..20];
        assert_eq!(ServerMsg::decode(truncated), None);
    }

    #[test]
    fn full_input_packet_fits_and_clamps() {
        let frames: Vec<_> = (0..MAX_INPUTS_PER_PACKET as u32)
            .map(|i| InputFrame {
                seq: 100 + i,
                dir_x: 100.0,
                dir_z: 0.0,
                run: false,
                walk: false,
                jump: false,
                jump_held: true,
                stance: Stance::Crouch,
                look: Some(Look::default()),
                face_look: true,
                lean: 1,
                action: Action::Sit(1),
            })
            .collect();
        let bytes = ClientMsg::Input { frames }.encode();
        assert!(bytes.len() <= MAX_PACKET);
        let Some(ClientMsg::Input { frames }) = ClientMsg::decode(&bytes) else {
            panic!("디코드 실패");
        };
        assert_eq!(frames.last().unwrap().seq, 107);
        assert!((frames[0].to_input().direction.length() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn longest_chat_and_names_fit() {
        let long = "가".repeat(MAX_CHAT_CHARS);
        let bytes = ServerMsg::Chat {
            id: 1,
            entity: 1,
            text: long.clone(),
        }
        .encode();
        assert!(bytes.len() <= MAX_PACKET);
        assert_eq!(
            ServerMsg::decode(&bytes),
            Some(ServerMsg::Chat {
                id: 1,
                entity: 1,
                text: long
            })
        );
        let entries = (0..MAX_WHOIS as u64)
            .map(|i| (i, "가".repeat(MAX_NAME_CHARS), Avatar::default()))
            .collect();
        assert!(ServerMsg::Names { entries }.encode().len() <= MAX_PACKET);
    }

    #[test]
    fn full_home_fits() {
        let pieces = (0..MAX_DECOR as u32)
            .map(|id| DecorPiece {
                id,
                item: 1,
                x: 0.0,
                z: 0.0,
                yaw: 0.0,
            })
            .collect();
        let bytes = ServerMsg::Decor {
            zone: 1000,
            owner: "가".repeat(MAX_NAME_CHARS),
            pieces,
        }
        .encode();
        assert!(bytes.len() <= MAX_PACKET, "{}", bytes.len());
    }

    #[test]
    fn text_is_cleaned() {
        assert_eq!(clean_text("  안녕\n하세요\t ", 100), "안녕 하세요");
        assert_eq!(clean_text("가나다라마", 3), "가나다");
        assert_eq!(clean_text("\u{7}\u{1b}", 10), "");
    }

    #[test]
    fn snapshots_fit_in_packets() {
        let many: Vec<_> = (0..(ENTITIES_PER_SNAPSHOT as u64 * 2 + 5))
            .map(state)
            .collect();
        let packets = split_snapshot(1, 0, 0.0, 0, &many);
        assert_eq!(packets.len(), 3);
        let mut total = 0;
        for p in &packets {
            assert!(p.len() <= MAX_PACKET);
            match ServerMsg::decode(p) {
                Some(ServerMsg::Snapshot(s)) => total += s.entities.len(),
                _ => panic!("디코드 실패"),
            }
        }
        assert_eq!(total, many.len());
        assert_eq!(
            split_snapshot(1, 0, 0.0, 0, &[]).len(),
            1,
            "빈 스냅샷도 시각 동기화용으로 보냄"
        );
    }
}
