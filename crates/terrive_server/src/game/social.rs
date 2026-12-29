//! 함께 하기: 친구, 귓속말, 집 초대, 방명록.

use std::net::SocketAddr;

use terrive_shared::TICK_RATE;
use terrive_shared::map::{OFFICE, OUTDOOR, SharedMap, ZoneId, home_zone_of, is_home};
use terrive_shared::profile::{MAX_FRIENDS, MAX_NOTE_CHARS, Note};
use terrive_shared::protocol::{
    AskView, FriendView, MAX_ASKS, MAX_CHAT_CHARS, ServerMsg, SocialOp, Whereabouts, clean_text,
};

use super::Server;

/// 신청과 초대는 이만큼 지나면 사라진다
const ASK_TICKS: u32 = TICK_RATE * 90;

pub(super) struct Ask {
    from: u64,
    to: u64,
    invite: bool,
    until: u32,
}

impl Server {
    pub(super) fn addr_of(&self, account: u64) -> Option<SocketAddr> {
        self.clients
            .iter()
            .find(|(_, c)| c.id == account)
            .map(|(a, _)| *a)
    }

    fn name_of(&self, account: u64) -> String {
        self.home_owner_names
            .get(&account)
            .cloned()
            .unwrap_or_default()
    }

    fn whereabouts(&self, account: u64) -> Whereabouts {
        let Some((zone, _)) = self.addr_of(account).and_then(|a| self.place_of(a)) else {
            return Whereabouts::Offline;
        };
        match zone {
            OUTDOOR => Whereabouts::Outside,
            z if terrive_shared::shops::is_shop(z) => Whereabouts::Outside,
            OFFICE => Whereabouts::Office,
            z if z == home_zone_of(account) => Whereabouts::OwnHome,
            _ => Whereabouts::OtherHome,
        }
    }

    pub(super) fn send_friends(&self, addr: SocketAddr) {
        let (Some(c), Some(p)) = (self.clients.get(&addr), self.profile_of(addr)) else {
            return;
        };
        let msg = ServerMsg::Friends {
            friends: p
                .friends
                .iter()
                .map(|(account, saved)| {
                    let now = self.name_of(*account);
                    FriendView {
                        account: *account,
                        name: if now.is_empty() { saved.clone() } else { now },
                        place: self.whereabouts(*account),
                    }
                })
                .collect(),
            asks: self
                .asks
                .iter()
                .filter(|a| a.to == c.id)
                .take(MAX_ASKS)
                .map(|a| AskView {
                    invite: a.invite,
                    account: a.from,
                    name: self.name_of(a.from),
                })
                .collect(),
        };
        self.send(addr, &msg);
    }

    pub(super) fn expire_asks(&mut self) {
        let tick = self.tick;
        self.asks.retain(|a| a.until > tick);
    }

    fn ask(&mut self, from: SocketAddr, to: u64, invite: bool) {
        let me = self.clients[&from].id;
        let Some(addr) = self.addr_of(to) else {
            self.notice(from, "지금 접속해 있지 않아요");
            return;
        };
        self.asks
            .retain(|a| !(a.from == me && a.to == to && a.invite == invite));
        if self.asks.iter().filter(|a| a.to == to).count() >= MAX_ASKS {
            self.notice(from, "지금은 대답할 것이 많은가 봐요. 잠시 뒤에 해 주세요");
            return;
        }
        self.asks.push(Ask {
            from: me,
            to,
            invite,
            until: self.tick + ASK_TICKS,
        });
        let (mine, theirs) = (self.name_of(me), self.name_of(to));
        let (told, asked) = if invite {
            (
                format!("{theirs}님을 집에 초대했어요"),
                format!("{mine}님이 집에 초대했어요 · 사람들 창에서 대답해요"),
            )
        } else {
            (
                format!("{theirs}님에게 친구 신청을 보냈어요"),
                format!("{mine}님이 친구가 되고 싶대요 · 사람들 창에서 대답해요"),
            )
        };
        self.notice(from, told);
        self.notice(addr, asked);
        self.send_friends(addr);
    }

    /// 나에게 온 신청·초대를 꺼낸다
    fn take_ask(&mut self, me: u64, who: u64, invite: Option<bool>) -> bool {
        let found = self
            .asks
            .iter()
            .position(|a| a.to == me && a.from == who && invite.is_none_or(|i| i == a.invite));
        found.map(|i| self.asks.remove(i)).is_some()
    }

    pub(super) fn on_social(&mut self, from: SocketAddr, request: u32, op: SocialOp, who: u64) {
        if !self.fresh_request(from, request) {
            return;
        }
        let me = self.clients[&from].id;
        match op {
            SocialOp::AskFriend => {
                let Some(to) = self
                    .clients
                    .values()
                    .find(|c| c.entity.to_bits() == who && c.id != me)
                    .map(|c| c.id)
                else {
                    return;
                };
                let p = &self.profiles[&me];
                if p.is_friend(to) {
                    self.notice(from, "이미 친구예요");
                } else if p.friends.len() >= MAX_FRIENDS {
                    self.notice(from, format!("친구는 {MAX_FRIENDS}명까지예요"));
                } else if self.take_ask(me, to, Some(false)) {
                    // 서로 신청했다: 바로 친구
                    self.befriend(me, to);
                } else {
                    self.ask(from, to, false);
                }
            }
            SocialOp::AcceptFriend => {
                if self.take_ask(me, who, Some(false)) {
                    self.befriend(me, who);
                }
            }
            SocialOp::Unfriend => {
                for (a, b) in [(me, who), (who, me)] {
                    if let Some(p) = self.profiles.get_mut(&a) {
                        p.friends.retain(|(id, _)| *id != b);
                        self.save_profile(a);
                    }
                }
                self.notice(from, "친구 목록에서 지웠어요");
            }
            SocialOp::Invite => {
                if !self.profiles[&me].is_friend(who) {
                    return;
                }
                if self.whereabouts(me) != Whereabouts::OwnHome {
                    self.notice(from, "내 집에 있을 때 초대할 수 있어요");
                } else {
                    self.ask(from, who, true);
                }
            }
            SocialOp::AcceptInvite => {
                if self.take_ask(me, who, Some(true)) {
                    self.accept_invite(from, who);
                }
            }
            SocialOp::Decline => {
                if self.take_ask(me, who, None)
                    && let Some(addr) = self.addr_of(who)
                {
                    self.notice(addr, format!("{}님이 다음에 하자고 해요", self.name_of(me)));
                }
            }
        }
        self.send_friends(from);
        if let Some(addr) = self.addr_of(who) {
            self.send_friends(addr);
        }
    }

    fn befriend(&mut self, a: u64, b: u64) {
        let full = |id: u64| {
            self.profiles
                .get(&id)
                .is_none_or(|p| p.friends.len() >= MAX_FRIENDS)
        };
        if full(a) || full(b) {
            if let Some(addr) = self.addr_of(a) {
                self.notice(addr, "친구 목록이 가득 찼어요");
            }
            return;
        }
        for (me, other) in [(a, b), (b, a)] {
            let name = self.name_of(other);
            if let Some(p) = self.profiles.get_mut(&me)
                && !p.is_friend(other)
            {
                p.friends.push((other, name.clone()));
                self.save_profile(me);
            }
            if let Some(addr) = self.addr_of(me) {
                self.notice(addr, format!("{name}님과 친구가 됐어요!"));
                self.send_friends(addr);
            }
        }
    }

    fn accept_invite(&mut self, from: SocketAddr, host: u64) {
        if self.whereabouts(host) != Whereabouts::OwnHome {
            self.notice(from, format!("{}님이 집을 비웠어요", self.name_of(host)));
            return;
        }
        // 돌아갈 곳: 바깥에 있었으면 그 자리, 아니면 집 입구
        if let Some((OUTDOOR, t)) = self.place_of(from) {
            let c = self.clients.get_mut(&from).expect("place_of가 확인함");
            c.return_to = terrive_math::Vec3::new(t.position.x, 0.0, t.position.z);
        } else {
            let map: SharedMap = self.world.resource::<SharedMap>().clone();
            if let (Some(c), Some(p)) = (self.clients.get_mut(&from), map.house_entrances.first()) {
                c.return_to = *p;
            }
        }
        self.arrive_home(from, home_zone_of(host));
        self.notice(from, format!("{}님 집에 놀러 왔어요", self.name_of(host)));
        if let Some(addr) = self.addr_of(host) {
            let name = self.clients[&from].name.clone();
            self.notice(addr, format!("{name}님이 놀러 왔어요!"));
        }
    }

    pub(super) fn on_whisper(&mut self, from: SocketAddr, request: u32, to: u64, text: &str) {
        if !self.fresh_request(from, request) {
            return;
        }
        let text = clean_text(text, MAX_CHAT_CHARS);
        let me = &self.clients[&from];
        if text.is_empty() || !self.profiles[&me.id].is_friend(to) {
            return;
        }
        let Some(addr) = self.addr_of(to) else {
            self.notice(from, "지금 접속해 있지 않아요");
            return;
        };
        let (mine, theirs) = (me.name.clone(), self.name_of(to));
        for (target, name, own) in [(addr, mine, false), (from, theirs, true)] {
            let msg = ServerMsg::Whisper {
                id: self.next_chat_id,
                name,
                text: text.clone(),
                mine: own,
            };
            self.next_chat_id = self.next_chat_id.wrapping_add(1).max(1);
            self.send(target, &msg);
            self.send(target, &msg);
        }
    }

    // ───────── 방명록 ─────────

    fn notes_msg(&self, zone: ZoneId) -> ServerMsg {
        let entries = self
            .owner_of(zone)
            .and_then(|a| self.profiles.get(&a))
            .map(|p| {
                p.notes
                    .iter()
                    .map(|n| (n.name.clone(), n.text.clone()))
                    .collect()
            })
            .unwrap_or_default();
        ServerMsg::Notes { zone, entries }
    }

    pub(super) fn send_notes_to_zone(&self, zone: ZoneId) {
        let msg = self.notes_msg(zone);
        for addr in self.clients.keys() {
            if self.place_of(*addr).is_some_and(|(z, _)| z == zone) {
                self.send(*addr, &msg);
            }
        }
    }

    pub(super) fn on_write_note(&mut self, from: SocketAddr, request: u32, text: &str) {
        if !self.fresh_request(from, request) {
            return;
        }
        let text = clean_text(text, MAX_NOTE_CHARS);
        let Some((zone, _)) = self.place_of(from).filter(|(z, _)| is_home(*z)) else {
            self.notice(from, "놀러 간 집에서 남길 수 있어요");
            return;
        };
        let me = &self.clients[&from];
        let (account, name) = (me.id, me.name.clone());
        let Some(owner) = self.owner_of(zone).filter(|o| *o != account) else {
            self.notice(from, "내 집 방명록은 손님이 남겨 줘요");
            return;
        };
        if text.is_empty() {
            return;
        }
        if let Some(p) = self.profiles.get_mut(&owner) {
            p.add_note(Note {
                account,
                name: name.clone(),
                text,
            });
        }
        self.save_profile(owner);
        self.send_notes_to_zone(zone);
        self.notice(from, "방명록에 남겼어요");
        if let Some(addr) = self.addr_of(owner) {
            self.notice(addr, format!("{name}님이 방명록에 글을 남겼어요"));
        }
    }
}
