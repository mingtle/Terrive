//! 한 사람의 진행 기록: 외형, 안내 단계, 친구, 부탁, 친한 정도, 오늘의 할 일, 도감, 방명록.
//!
//! 저장소에는 판 번호가 붙은 바이트 묶음 하나로 넣는다. 항목을 더할 때는 판 번호를 올리고
//! 옛 판을 읽는 길을 남긴다. 네트워크로는 나에게만 필요한 앞부분(`write_me`)을 보낸다.

use terrive_net::{Reader, Writer};

use crate::avatar::Avatar;
use crate::daily::{COLLECTION, Collection, Daily, TASKS_PER_DAY};
use crate::guide::Guide;
use crate::people::{Favour, RESIDENTS};
use crate::protocol::{MAX_NAME_CHARS, clean_text};

pub const MAX_FRIENDS: usize = 20;
/// 방명록에 남겨 두는 글 수와 한 줄 길이
pub const MAX_NOTES: usize = 7;
pub const MAX_NOTE_CHARS: usize = 40;
/// 4: 외형을 길이가 붙은 바이트로 적는다 (앞 판들은 공개된 적이 없어 읽지 않는다)
const VERSION: u8 = 4;

/// 방명록 한 줄
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Note {
    pub account: u64,
    pub name: String,
    pub text: String,
}

/// 나에게 보이는 진행 (서버가 보내고 클라이언트가 그대로 보여 준다)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub avatar: Avatar,
    pub guide: Guide,
    pub favour: Option<Favour>,
    pub affinity: [u8; RESIDENTS],
    pub daily: Daily,
    pub collection: Collection,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Profile {
    pub me: Progress,
    /// 주민마다 마지막으로 이야기한 게임 날 + 1, 부탁을 들어준 게임 날 + 1 (0이면 아직)
    pub talked: [u32; RESIDENTS],
    pub helped: [u32; RESIDENTS],
    /// 친구 (계정, 마지막으로 알던 이름)
    pub friends: Vec<(u64, String)>,
    pub notes: Vec<Note>,
}

/// 외형: 항목 수와 항목마다 1바이트 (항목이 늘어도 서로 읽을 수 있다)
pub fn write_avatar(w: &mut Writer, a: &Avatar) {
    w.u8(a.bytes().len() as u8).bytes(a.bytes());
}

pub fn read_avatar(r: &mut Reader) -> Option<Avatar> {
    let n = r.u8()? as usize;
    let bytes = (0..n).map(|_| r.u8()).collect::<Option<Vec<_>>>()?;
    Some(Avatar::from_bytes(&bytes))
}

impl Progress {
    pub fn write(&self, w: &mut Writer) {
        write_avatar(w, &self.avatar);
        w.u8(self.guide as u8);
        w.bool(self.favour.is_some());
        if let Some(f) = self.favour {
            w.u8(f.from)
                .u16(f.item)
                .u32(f.count)
                .u8(f.to)
                .u32(f.reward.clamp(0, u32::MAX as i64) as u32);
        }
        w.bytes(&self.affinity);
        w.u32(self.daily.day);
        for p in self.daily.progress {
            w.u16(p);
        }
        w.u16(self.daily.streak).u32(self.daily.last_full);
        w.u8(COLLECTION.len() as u8);
        for n in self.collection {
            w.u16(n);
        }
    }

    pub fn read(r: &mut Reader) -> Option<Self> {
        let avatar = read_avatar(r)?;
        let guide = Guide::from_u8(r.u8()?)?;
        let favour = if r.bool()? {
            let f = Favour {
                from: r.u8()?,
                item: r.u16()?,
                count: r.u32()?,
                to: r.u8()?,
                reward: r.u32()? as i64,
            };
            if f.from as usize >= RESIDENTS || f.to as usize >= RESIDENTS {
                return None;
            }
            Some(f)
        } else {
            None
        };
        let affinity = r.array()?;
        let day = r.u32()?;
        let mut progress = [0; TASKS_PER_DAY];
        for p in &mut progress {
            *p = r.u16()?;
        }
        let daily = Daily {
            day,
            progress,
            streak: r.u16()?,
            last_full: r.u32()?,
        };
        // 도감은 뒤에 늘어날 수 있다: 적힌 수만큼 읽고 모르는 것은 버린다
        let mut collection = Collection::default();
        for i in 0..r.u8()? as usize {
            let n = r.u16()?;
            if let Some(c) = collection.get_mut(i) {
                *c = n;
            }
        }
        Some(Self {
            avatar,
            guide,
            favour,
            affinity,
            daily,
            collection,
        })
    }
}

impl Profile {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION);
        self.me.write(&mut w);
        for v in self.talked.iter().chain(&self.helped) {
            w.u32(*v);
        }
        w.u8(self.friends.len().min(MAX_FRIENDS) as u8);
        for (id, name) in self.friends.iter().take(MAX_FRIENDS) {
            w.u64(*id).string(name);
        }
        w.u8(self.notes.len().min(MAX_NOTES) as u8);
        for n in self.notes.iter().take(MAX_NOTES) {
            w.u64(n.account).string(&n.name).text(&n.text);
        }
        w.into_bytes()
    }

    /// 망가졌거나 모르는 판이면 None (새 기록으로 시작한다)
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        if r.u8()? != VERSION {
            return None;
        }
        let me = Progress::read(&mut r)?;
        let mut days = [[0u32; RESIDENTS]; 2];
        for v in days.iter_mut().flatten() {
            *v = r.u32()?;
        }
        let mut friends = Vec::new();
        for _ in 0..r.u8()? {
            friends.push((r.u64()?, clean_text(&r.string()?, MAX_NAME_CHARS)));
        }
        let mut notes = Vec::new();
        for _ in 0..r.u8()? {
            notes.push(Note {
                account: r.u64()?,
                name: clean_text(&r.string()?, MAX_NAME_CHARS),
                text: clean_text(&r.text()?, MAX_NOTE_CHARS),
            });
        }
        friends.truncate(MAX_FRIENDS);
        notes.truncate(MAX_NOTES);
        Some(Self {
            me,
            talked: days[0],
            helped: days[1],
            friends,
            notes,
        })
    }

    pub fn is_friend(&self, account: u64) -> bool {
        self.friends.iter().any(|(a, _)| *a == account)
    }

    /// 방명록에 남긴다 (한 사람이 다시 쓰면 고쳐 쓴다). 새 글이 맨 앞
    pub fn add_note(&mut self, note: Note) {
        self.notes.retain(|n| n.account != note.account);
        self.notes.insert(0, note);
        self.notes.truncate(MAX_NOTES);
    }
}

#[cfg(test)]
pub(crate) fn sample() -> Profile {
    let mut p = Profile {
        me: Progress {
            avatar: Avatar::from_seed(9),
            guide: Guide::Buy,
            favour: Some(Favour::offer(2, 4, 10)),
            affinity: [1, 2, 3, 4, 5, 60],
            ..Default::default()
        },
        talked: [7; RESIDENTS],
        helped: [3; RESIDENTS],
        friends: (0..MAX_FRIENDS as u64)
            .map(|i| (i, "가나다라마바사아자차카타".to_string()))
            .collect(),
        notes: Vec::new(),
    };
    p.me.daily.streak = 3;
    p.me.collection[2] = 11;
    for i in 0..12 {
        p.add_note(Note {
            account: i % 10,
            name: "손님".into(),
            text: format!("집이 예뻐요 {i}"),
        });
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_profile_round_trips() {
        let p = sample();
        assert_eq!(p.notes.len(), MAX_NOTES);
        assert_eq!(p.notes[0].text, "집이 예뻐요 11");
        assert_eq!(p.notes.iter().filter(|n| n.account == 1).count(), 1);
        assert_eq!(Profile::from_bytes(&p.to_bytes()), Some(p));
        assert_eq!(
            Profile::from_bytes(&Profile::default().to_bytes()),
            Some(Profile::default())
        );
    }

    #[test]
    fn broken_bytes_are_refused() {
        let good = sample().to_bytes();
        assert_eq!(Profile::from_bytes(&[]), None);
        assert_eq!(Profile::from_bytes(&good[..good.len() / 2]), None);
        let mut future = good.clone();
        future[0] = 200;
        assert_eq!(Profile::from_bytes(&future), None);
    }
}
