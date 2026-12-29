//! 채팅: 입력창 상태, 대화 기록, 서버로 보낼 말.
//!
//! Enter로 입력창을 열고, 다시 Enter로 보낸다 (Esc는 취소). 한글은 운영체제 입력기(IME)로 조합한다.
//! 보낼 말은 패킷 손실에 대비해 같은 순번으로 몇 프레임에 걸쳐 겹쳐 보낸다.

use std::collections::VecDeque;

use terrive_core::ecs::World;
use terrive_shared::profile::MAX_NOTE_CHARS;
use terrive_shared::protocol::{ClientMsg, MAX_CHAT_CHARS, MAX_NAME_CHARS, clean_text};

use crate::net::{NetClient, NetState};

/// 화면에 남겨 두는 대화 줄 수
const LOG_LINES: usize = 8;
/// 대화 줄이 화면에서 흐려지기 시작하는 시간 (초)
pub const LINE_FADE_SECS: f32 = 20.0;
/// 같은 말을 겹쳐 보내는 횟수
const SEND_COPIES: u8 = 3;
/// 받은 말 번호를 기억하는 개수 (중복 걸러내기)
const SEEN_IDS: usize = 64;

pub struct ChatLine {
    pub name: String,
    pub text: String,
    pub age: f32,
    pub mine: bool,
}

/// 지금 쓰는 글이 갈 곳
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Target {
    #[default]
    Chat,
    /// 친구에게 귓속말 (계정, 이름)
    Whisper(u64, String),
    /// 방명록
    Note,
    /// 내 이름 (꾸미기 창)
    Name,
}

impl Target {
    fn max_chars(&self) -> usize {
        match self {
            Target::Chat | Target::Whisper(..) => MAX_CHAT_CHARS,
            Target::Note => MAX_NOTE_CHARS,
            Target::Name => MAX_NAME_CHARS,
        }
    }

    /// 입력창 앞에 보여 줄 말
    pub fn label(&self) -> String {
        match self {
            Target::Chat => String::new(),
            Target::Whisper(_, name) => format!("{name}에게  "),
            Target::Note => "방명록  ".into(),
            Target::Name => "내 이름  ".into(),
        }
    }
}

#[derive(Default)]
pub struct ChatState {
    pub typing: bool,
    pub target: Target,
    pub buffer: String,
    /// 입력기에서 조합 중인 글자
    pub preedit: String,
    pub log: VecDeque<ChatLine>,
    /// 지금까지 쌓인 말 수 (새 말 소리)
    lines: usize,
    next_seq: u32,
    /// (순번, 말, 남은 전송 횟수)
    outbox: Vec<(u32, String, u8)>,
    seen: VecDeque<u32>,
}

impl ChatState {
    /// 귓속말·방명록·이름 쓰기를 시작한다
    pub fn open_for(&mut self, target: Target) {
        self.open();
        self.target = target;
    }

    pub fn open(&mut self) {
        self.target = Target::Chat;
        self.typing = true;
        self.buffer.clear();
        self.preedit.clear();
    }

    pub fn received(&self) -> usize {
        self.lines
    }

    pub fn cancel(&mut self) {
        self.typing = false;
        self.buffer.clear();
        self.preedit.clear();
    }

    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            if self.buffer.chars().count() >= self.target.max_chars() {
                break;
            }
            self.buffer.push(c);
        }
    }

    pub fn backspace(&mut self) {
        // 조합 중이면 입력기가 지운다
        if self.preedit.is_empty() {
            self.buffer.pop();
        }
    }

    /// 입력창을 닫고 보낼 말을 돌려준다 (빈 말이면 None)
    pub fn submit(&mut self) -> Option<String> {
        let mut raw = std::mem::take(&mut self.buffer);
        raw.push_str(&self.preedit);
        self.cancel();
        let text = clean_text(&raw, self.target.max_chars());
        (!text.is_empty()).then_some(text)
    }

    /// 서버로 보낼 말을 대기열에 넣는다
    pub fn queue_send(&mut self, text: String) {
        self.next_seq += 1;
        self.outbox.push((self.next_seq, text, SEND_COPIES));
    }

    pub fn add_line(&mut self, name: &str, text: &str, mine: bool) {
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.lines += 1;
        self.log.push_back(ChatLine {
            name: name.to_string(),
            text: text.to_string(),
            age: 0.0,
            mine,
        });
    }

    /// 처음 받는 말 번호인지 (서버는 같은 말을 두 번 보낸다)
    pub fn first_time(&mut self, id: u32) -> bool {
        if self.seen.contains(&id) {
            return false;
        }
        if self.seen.len() == SEEN_IDS {
            self.seen.pop_front();
        }
        self.seen.push_back(id);
        true
    }
}

/// 대화 줄 나이 먹이기, 보낼 말 전송
pub fn chat_system(world: &mut World, dt: f32) {
    world.resource_scope(|world, chat: &mut ChatState| {
        for line in &mut chat.log {
            line.age += dt;
        }
        let net = world
            .try_resource::<NetClient>()
            .filter(|n| matches!(n.state, NetState::Connected { .. }));
        let Some(net) = net else {
            chat.outbox.clear();
            return;
        };
        for (seq, text, left) in &mut chat.outbox {
            net.send(&ClientMsg::Chat {
                seq: *seq,
                text: text.clone(),
            });
            *left -= 1;
        }
        chat.outbox.retain(|(_, _, left)| *left > 0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_with_preedit_and_limits() {
        let mut c = ChatState::default();
        c.open();
        c.type_text("안녕");
        c.preedit = "하".into();
        c.backspace(); // 조합 중에는 지우지 않는다
        assert_eq!(c.buffer, "안녕");
        assert_eq!(c.submit().as_deref(), Some("안녕하"));
        assert!(!c.typing);

        c.open();
        c.type_text(&"가".repeat(MAX_CHAT_CHARS + 10));
        assert_eq!(c.buffer.chars().count(), MAX_CHAT_CHARS);
        c.open();
        c.type_text("   ");
        assert_eq!(c.submit(), None, "빈 말은 보내지 않는다");
    }

    #[test]
    fn duplicate_ids_are_ignored() {
        let mut c = ChatState::default();
        assert!(c.first_time(5));
        assert!(!c.first_time(5));
        assert!(c.first_time(6));
    }
}
