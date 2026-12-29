//! 진행 기록: 외형, 첫 안내, 오늘의 할 일, 도감.

use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};

use terrive_shared::avatar::Avatar;
use terrive_shared::city::{District, district_at};
use terrive_shared::daily::{self, Task};
use terrive_shared::guide::{self, Guide};
use terrive_shared::items::{self, ItemId, format_coins};
use terrive_shared::map::OUTDOOR;
use terrive_shared::people;
use terrive_shared::profile::Profile;
use terrive_shared::protocol::{MAX_NAME_CHARS, ServerMsg, clean_text};
use terrive_store::Job;

use super::{PlayerLook, Server};

pub(super) fn today() -> u32 {
    // 시험은 늘 같은 날: 그날의 할 일 보상이 지갑 계산에 끼어들지 않게
    if cfg!(test) {
        return 20_814;
    }
    daily::real_day(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    )
}

impl Server {
    /// 저장소에서 읽은 진행 기록을 기억한다 (서버가 켜진 뒤 처음 접속했을 때만)
    pub(super) fn load_profile(&mut self, account: u64, bytes: Option<&[u8]>) {
        self.profiles.entry(account).or_insert_with(|| {
            let saved = bytes.and_then(|b| {
                let p = Profile::from_bytes(b);
                if p.is_none() {
                    eprintln!("[server] 계정 {account}의 진행 기록을 읽지 못해 새로 시작합니다");
                }
                p
            });
            saved.unwrap_or_default()
        });
        self.profiles
            .get_mut(&account)
            .expect("방금 넣음")
            .me
            .daily
            .roll(today());
    }

    pub(super) fn save_profile(&self, account: u64) {
        if let Some(p) = self.profiles.get(&account) {
            self.store.submit(Job::SaveProfile {
                account,
                name: self
                    .home_owner_names
                    .get(&account)
                    .cloned()
                    .unwrap_or_default(),
                profile: p.to_bytes(),
            });
        }
    }

    pub(super) fn send_me(&self, addr: SocketAddr) {
        let Some(c) = self.clients.get(&addr) else {
            return;
        };
        if let Some(p) = self.profiles.get(&c.id) {
            let msg = ServerMsg::Me {
                name: c.name.clone(),
                progress: p.me,
            };
            self.send(addr, &msg);
        }
    }

    /// 내 진행 기록을 고치고, 저장하고, 알려준다
    pub(super) fn edit_profile<R>(
        &mut self,
        addr: SocketAddr,
        f: impl FnOnce(&mut Profile) -> R,
    ) -> Option<R> {
        let account = self.clients.get(&addr)?.id;
        let out = f(self.profiles.entry(account).or_default());
        self.save_profile(account);
        self.send_me(addr);
        Some(out)
    }

    pub(super) fn profile_of(&self, addr: SocketAddr) -> Option<&Profile> {
        self.profiles.get(&self.clients.get(&addr)?.id)
    }

    fn reward(&mut self, addr: SocketAddr, coins: i64) {
        if let Some(c) = self.clients.get_mut(&addr) {
            c.wallet.earn(coins);
            self.wallet_changed(addr);
        }
    }

    // ───────── 외형 ─────────

    pub(super) fn on_set_look(
        &mut self,
        from: SocketAddr,
        request: u32,
        name: &str,
        avatar: Avatar,
    ) {
        if !self.fresh_request(from, request) {
            return;
        }
        let name = clean_text(name, MAX_NAME_CHARS);
        let mut text = "모습을 바꿨어요".to_string();
        if people::ALL.iter().any(|r| r.name == name) {
            text = format!("{name}은(는) 마을 주민의 이름이에요. 다른 이름을 골라 주세요");
        } else if !name.is_empty() {
            let c = self.clients.get_mut(&from).expect("fresh_request가 확인함");
            if c.name != name {
                c.name = name.clone();
                self.home_owner_names.insert(c.id, name.clone());
                for row in self.race_board.iter_mut().filter(|r| r.0 == c.id) {
                    row.1 = name.clone();
                }
                self.names_changed = true;
                text = format!("이제부터 {name}님이에요");
            }
        }
        self.notice(from, text);
        self.set_avatar(from, avatar);
        self.guide_event(from, Guide::Look);
    }

    /// 외형을 바꾼다. 갖고 있지 않은 옷은 기본으로 되돌린다
    pub(super) fn set_avatar(&mut self, addr: SocketAddr, avatar: Avatar) {
        let Some(c) = self.clients.get(&addr) else {
            return;
        };
        let avatar = avatar.allowed(|i| c.wallet.count(i) > 0);
        self.world
            .insert(c.entity, PlayerLook(avatar, avatar.tag() as u32));
        self.edit_profile(addr, |p| p.me.avatar = avatar);
    }

    /// 입는 물건을 썼다: 입거나 벗는다. 다루었으면 true
    pub(super) fn try_wear(&mut self, from: SocketAddr, item: ItemId) -> bool {
        let owned = self
            .clients
            .get(&from)
            .is_some_and(|c| c.wallet.count(item) > 0);
        let Some(now) = self.profile_of(from).map(|p| p.me.avatar) else {
            return false;
        };
        let name = items::item(item).map_or("옷", |d| d.name);
        match now.wear(item) {
            Some((next, put_on)) if owned => {
                self.set_avatar(from, next);
                let verb = if put_on {
                    "입었어요"
                } else {
                    "벗었어요"
                };
                self.notice(from, format!("{name} · {verb}"));
                true
            }
            _ => false,
        }
    }

    // ───────── 첫 안내 ─────────

    /// 안내의 이 단계를 해냈다 (지금 단계가 아니면 아무 일도 없다)
    pub(super) fn guide_event(&mut self, addr: SocketAddr, step: Guide) {
        if step == Guide::Done || self.profile_of(addr).is_none_or(|p| p.me.guide != step) {
            return;
        }
        let mut next = step.next();
        // 이미 가구가 있으면 사러 갈 필요가 없다
        let has_furniture = self.clients.get(&addr).is_some_and(|c| {
            c.wallet
                .items
                .iter()
                .any(|(i, _)| items::item(*i).is_some_and(|d| d.furniture.is_some()))
        });
        if next == Guide::Buy && has_furniture {
            next = Guide::Place;
        }
        self.edit_profile(addr, |p| p.me.guide = next);
        if step == Guide::Work {
            self.reward(addr, guide::FIRST_PAY);
            self.notice(
                addr,
                format!("첫 월급이에요! +{}코인", format_coins(guide::FIRST_PAY)),
            );
        }
        if next == Guide::Done {
            self.reward(addr, guide::DONE_REWARD);
            self.notice(
                addr,
                format!(
                    "마을 생활 준비 끝! +{}코인 · 수첩에서 오늘의 할 일을 볼 수 있어요",
                    format_coins(guide::DONE_REWARD)
                ),
            );
        } else {
            self.notice(addr, format!("다음: {}", next.text().0));
        }
    }

    pub(super) fn on_give_up(&mut self, from: SocketAddr, request: u32, guide: bool) {
        if !self.fresh_request(from, request) {
            return;
        }
        if guide {
            // 외형은 정하고 나서 건너뛸 수 있다
            if self
                .profile_of(from)
                .is_some_and(|p| p.me.guide != Guide::Done)
            {
                self.edit_profile(from, |p| p.me.guide = Guide::Done);
                self.notice(from, "안내를 건너뛰었어요. 수첩에서 할 일을 볼 수 있어요");
            }
            return;
        }
        if let Some(Some(f)) = self.edit_profile(from, |p| p.me.favour.take()) {
            if f.item == items::PARCEL
                && let Some(c) = self.clients.get_mut(&from)
            {
                c.wallet.remove(items::PARCEL, 1);
                self.wallet_changed(from);
            }
            self.notice(from, "부탁을 그만뒀어요");
        }
    }

    // ───────── 오늘의 할 일과 도감 ─────────

    pub(super) fn did(&mut self, addr: SocketAddr, task: Task, by: u16) {
        let day = today();
        // 오늘 할 일이 아니거나 이미 채웠으면 저장하지 않는다
        let Some(mut d) = self.profile_of(addr).map(|p| p.me.daily) else {
            return;
        };
        let gained = d.advance(day, task, by);
        if !gained.changed {
            return;
        }
        self.edit_profile(addr, |p| p.me.daily = d);
        if gained.finished.is_none() {
            return;
        }
        self.reward(addr, gained.coins);
        let text = if gained.all {
            format!(
                "오늘의 할 일을 다 했어요! +{}코인 · {}일 연속",
                format_coins(gained.coins),
                d.streak
            )
        } else {
            format!(
                "할 일 완료: {} +{}코인",
                task.text(),
                format_coins(gained.coins)
            )
        };
        self.notice(addr, text);
    }

    pub(super) fn collected(&mut self, addr: SocketAddr, item: ItemId, n: u16) {
        let Some((first, prize)) =
            self.edit_profile(addr, |p| daily::collect(&mut p.me.collection, item, n))
        else {
            return;
        };
        if first {
            let name = items::item(item).map_or("새것", |d| d.name);
            if prize > 0 {
                self.reward(addr, prize);
                self.notice(
                    addr,
                    format!("도감에 {name} 등록! 모은 상금 +{}코인", format_coins(prize)),
                );
            } else {
                self.notice(addr, format!("도감에 {name} 등록!"));
            }
        }
    }

    /// 1초에 한 번: 산책 확인, 날짜 바뀜, 벗어 버린 옷 정리
    pub(super) fn update_profiles(&mut self) {
        let day = today();
        let addrs: Vec<SocketAddr> = self.clients.keys().copied().collect();
        for addr in addrs {
            let Some((zone, t)) = self.place_of(addr) else {
                continue;
            };
            let Some(p) = self.profile_of(addr) else {
                continue;
            };
            let me = p.me;
            if me.daily.day != day {
                self.edit_profile(addr, |p| p.me.daily.roll(day));
            }
            let c = &self.clients[&addr];
            if me.avatar.allowed(|i| c.wallet.count(i) > 0) != me.avatar {
                self.set_avatar(addr, me.avatar);
            }
            if zone == OUTDOOR {
                match district_at(t.position.x, t.position.z) {
                    District::Beach => self.did(addr, Task::Beach, 1),
                    District::Park => self.did(addr, Task::Lake, 1),
                    _ => {}
                }
            }
        }
    }
}
