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

use terrive_math::Vec3;
use terrive_net::{MAX_PACKET, Reader, Writer};

use crate::components::MoveInput;

pub const MAGIC: u32 = 0x5452_5631; // "TRV1"
pub const DEFAULT_PORT: u16 = 7777;
/// 이 시간 동안 아무 패킷도 없으면 연결이 끊긴 것으로 본다
pub const TIMEOUT_SECS: f32 = 5.0;
pub const MAX_PLAYERS: usize = 64;
/// Input 패킷 하나에 겹쳐 담는 최근 입력 수
pub const MAX_INPUTS_PER_PACKET: usize = 8;
/// 계정 토큰 길이 (바이트)
pub const TOKEN_LEN: usize = 32;

const HEADER: usize = 5;
const SNAPSHOT_HEADER: usize = 4 + 8 + 8 + 4 + 2;
const ENTITY_STATE_SIZE: usize = 8 + 2 + 12 + 4 + 4 + 4 + 1 + 1;
/// 스냅샷 패킷 하나에 담을 수 있는 엔티티 수
pub const ENTITIES_PER_SNAPSHOT: usize =
    (MAX_PACKET - HEADER - SNAPSHOT_HEADER) / ENTITY_STATE_SIZE;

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
}

/// 한 틱의 입력
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputFrame {
    pub seq: u32,
    /// 월드 기준 수평 이동 방향 (x, z), 길이 0~1
    pub dir_x: f32,
    pub dir_z: f32,
    pub run: bool,
    pub jump: bool,
}

impl InputFrame {
    pub fn from_input(seq: u32, input: &MoveInput) -> Self {
        Self {
            seq,
            dir_x: input.direction.x,
            dir_z: input.direction.z,
            run: input.run,
            jump: input.jump,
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
            jump: self.jump,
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
}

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
    pub on_ground: bool,
    /// 생김새 번호 (클라이언트 팔레트에서 색을 고른다)
    pub look: u8,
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
                    w.f32(f.dir_x)
                        .f32(f.dir_z)
                        .u8(f.run as u8 | (f.jump as u8) << 1);
                }
                w
            }
            ClientMsg::Bye => header(3),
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
                    if flags > 3 {
                        return None;
                    }
                    frames.push(InputFrame {
                        seq: first.checked_add(i as u32)?,
                        dir_x,
                        dir_z,
                        run: flags & 1 != 0,
                        jump: flags & 2 != 0,
                    });
                }
                ClientMsg::Input { frames }
            }
            3 => ClientMsg::Bye,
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
                        .bool(e.on_ground)
                        .u8(e.look);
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
                    entities.push(EntityState {
                        id: r.u64()?,
                        zone: r.u16()?,
                        position: r.vec3()?,
                        yaw: r.f32()?,
                        vertical_speed: r.f32()?,
                        ground_speed: r.f32()?,
                        on_ground: r.bool()?,
                        look: r.u8()?,
                    });
                }
                ServerMsg::Snapshot(Snapshot {
                    tick,
                    day,
                    time_of_day,
                    ack_input,
                    entities,
                })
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
            on_ground: false,
            look: 3,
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
                        jump: false,
                    },
                    InputFrame {
                        seq: 43,
                        dir_x: 0.0,
                        dir_z: 1.0,
                        run: false,
                        jump: true,
                    },
                ],
            },
            ClientMsg::Bye,
        ] {
            assert_eq!(ClientMsg::decode(&m.encode()), Some(m));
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
                jump: false,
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
