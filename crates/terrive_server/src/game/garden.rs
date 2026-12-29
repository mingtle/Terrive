//! 텃밭: 집 화분에 씨앗 심기, 물 주기, 거두기.

use std::net::SocketAddr;

use terrive_shared::components::{InZone, Transform};
use terrive_shared::daily::Task;
use terrive_shared::garden::{self, PLOTS, Plot, Stage};
use terrive_shared::items::{self, ItemId, object_particle};
use terrive_shared::map::{ZoneId, home_zone_of};
use terrive_shared::protocol::{PlotView, ServerMsg};
use terrive_store::{GardenRecord, Job};

use super::Server;

/// 거리 판정 여유
const SLACK: f32 = 0.5;

impl Server {
    /// 지금 절대 게임 분
    fn now_minute(&self) -> u64 {
        let clock = self.clock();
        garden::game_minute(clock.day(), clock.time_of_day())
    }

    /// 저장소에서 읽은 화분을 기억한다 (처음 접속했을 때만)
    pub(super) fn load_garden(&mut self, account: u64, records: &[GardenRecord]) {
        if self.gardens.contains_key(&account) {
            return;
        }
        let mut plots = [Plot::default(); PLOTS];
        for r in records {
            let Some(p) = plots.get_mut(r.slot as usize) else {
                continue;
            };
            if garden::crop_of_seed(r.seed).is_none() {
                continue;
            }
            *p = Plot {
                seed: Some(r.seed),
                grown: r.grown,
                wet_until: r.wet_until,
                updated: r.updated,
            };
        }
        self.gardens.insert(account, plots);
    }

    fn save_garden(&self, account: u64) {
        let Some(plots) = self.gardens.get(&account) else {
            return;
        };
        let plots = plots
            .iter()
            .enumerate()
            .filter_map(|(slot, p)| {
                Some(GardenRecord {
                    slot: slot as u8,
                    seed: p.seed?,
                    grown: p.grown,
                    wet_until: p.wet_until,
                    updated: p.updated,
                })
            })
            .collect();
        self.store.submit(Job::SaveGarden { account, plots });
    }

    fn garden_msg(&self, zone: ZoneId, account: u64) -> ServerMsg {
        let now = self.now_minute();
        let plots = self
            .gardens
            .get(&account)
            .copied()
            .unwrap_or_default()
            .iter()
            .map(|p| {
                let mut p = *p;
                p.advance(now);
                PlotView {
                    seed: p.seed.unwrap_or(0),
                    stage: p.stage(),
                    wet: p.wet(now),
                }
            })
            .collect();
        ServerMsg::Garden { zone, plots }
    }

    /// 이 집 구역에 있는 사람들에게 화분 상태를 보낸다
    pub(super) fn send_garden_to_zone(&self, zone: ZoneId) {
        let Some(account) = self.owner_of(zone) else {
            return;
        };
        let msg = self.garden_msg(zone, account);
        for (addr, c) in &self.clients {
            if self
                .world
                .get::<InZone>(c.entity)
                .copied()
                .unwrap_or_default()
                .0
                == zone
            {
                self.send(*addr, &msg);
            }
        }
    }

    /// 내 집 화분 앞에서 가까운 화분 번호 (아니면 None)
    fn my_plot_here(&self, from: SocketAddr) -> Option<(u64, ZoneId, usize)> {
        let me = self.clients.get(&from)?.id;
        self.plot_here(from).filter(|(owner, _, _)| *owner == me)
    }

    /// 지금 있는 집(남의 집이라도)의 가까운 화분: (집주인, 구역, 화분 번호)
    fn plot_here(&self, from: SocketAddr) -> Option<(u64, ZoneId, usize)> {
        let c = self.clients.get(&from)?;
        let zone = self
            .world
            .get::<InZone>(c.entity)
            .copied()
            .unwrap_or_default()
            .0;
        let owner = if zone == home_zone_of(c.id) {
            c.id
        } else {
            self.owner_of(zone)?
        };
        let t = self.world.get::<Transform>(c.entity)?;
        let slot = (0..PLOTS)
            .map(|i| {
                (
                    i,
                    terrive_shared::map::horizontal_distance(garden::planter(i), t.position),
                )
            })
            .filter(|(_, d)| *d <= garden::TEND_REACH + SLACK)
            .min_by(|a, b| a.1.total_cmp(&b.1))?
            .0;
        Some((owner, zone, slot))
    }

    /// 씨앗을 썼다: 내 집 빈 화분 앞이면 심는다. 씨앗이었으면 true.
    pub(super) fn try_plant(&mut self, from: SocketAddr, item: ItemId) -> bool {
        if garden::crop_of_seed(item).is_none() {
            return false;
        }
        let name = items::item(item).map_or("씨앗", |d| d.name);
        let Some((account, zone, slot)) = self.my_plot_here(from) else {
            let text = items::item(item).map_or("", |d| d.use_text);
            self.notice(from, text);
            return true;
        };
        let now = self.now_minute();
        let plot = &mut self.gardens.entry(account).or_default()[slot];
        if plot.seed.is_some() {
            self.notice(from, "이 화분에는 이미 무언가 자라고 있어요");
            return true;
        }
        let c = self.clients.get_mut(&from).expect("위에서 확인함");
        if !c.wallet.remove(item, 1) {
            self.notice(
                from,
                format!("{name}{} 갖고 있지 않아요", object_particle(name)),
            );
            return true;
        }
        self.gardens.entry(account).or_default()[slot].plant(item, now);
        self.save_garden(account);
        self.wallet_changed(from);
        self.send_garden_to_zone(zone);
        self.notice(
            from,
            format!("{name}{} 심었어요. F로 물을 주세요", object_particle(name)),
        );
        true
    }

    pub(super) fn on_tend(&mut self, from: SocketAddr, request: u32, slot: u8) {
        if !self.fresh_request(from, request) {
            return;
        }
        let Some((account, zone, near)) = self.plot_here(from) else {
            self.notice(from, "화분 앞에서 돌볼 수 있어요");
            return;
        };
        if near != slot as usize {
            return;
        }
        let now = self.now_minute();
        let mut plot = self.gardens.get(&account).copied().unwrap_or_default()[near];
        plot.advance(now);
        let mine = self.clients.get(&from).is_some_and(|c| c.id == account);
        if !mine {
            self.water_for_neighbor(from, account, zone, near, plot);
            return;
        }
        let mut harvested = None;
        let text = match plot.stage() {
            Stage::Empty => {
                self.notice(from, "빈 화분이에요. 가방(I)에서 씨앗을 쓰면 심어요");
                return;
            }
            Stage::Ripe => {
                let (produce, count) = plot
                    .crop()
                    .map(|c| (c.produce, c.yield_count))
                    .unwrap_or((0, 0));
                let c = self.clients.get_mut(&from).expect("위에서 확인함");
                if !c.wallet.can_add(produce, count) {
                    self.notice(from, "가방이 가득 찼어요");
                    return;
                }
                plot.harvest(now);
                c.wallet.add(produce, count);
                self.wallet_changed(from);
                harvested = Some((produce, count));
                let name = items::item(produce).map_or("열매", |d| d.name);
                format!("{name} {count}개를 거뒀어요!")
            }
            _ => {
                plot.water(now);
                format!("물을 줬어요. {}시간 동안 촉촉해요", garden::WATER_HOURS)
            }
        };
        if let Some(plots) = self.gardens.get_mut(&account) {
            plots[near] = plot;
        }
        self.save_garden(account);
        self.send_garden_to_zone(zone);
        self.notice(from, text);
        match harvested {
            Some((item, n)) => {
                self.collected(from, item, n as u16);
                self.did(from, Task::Harvest, 1);
            }
            None => self.did(from, Task::Water, 1),
        }
    }

    /// 이웃 화분에 물 주기: 마른 화분이면 주인의 작물이 자라고, 도운 사람은 사례를 받는다
    fn water_for_neighbor(
        &mut self,
        from: SocketAddr,
        owner: u64,
        zone: ZoneId,
        slot: usize,
        mut plot: Plot,
    ) {
        let now = self.now_minute();
        match plot.stage() {
            Stage::Empty => return self.notice(from, "빈 화분이에요"),
            Stage::Ripe => return self.notice(from, "다 자랐어요. 거두는 건 집주인의 몫이에요"),
            _ if plot.wet(now) => return self.notice(from, "아직 촉촉해요"),
            _ => {}
        }
        plot.water(now);
        if let Some(plots) = self.gardens.get_mut(&owner) {
            plots[slot] = plot;
        }
        self.save_garden(owner);
        self.send_garden_to_zone(zone);
        let c = self.clients.get_mut(&from).expect("plot_here가 확인함");
        c.wallet.earn(garden::NEIGHBOR_PAY);
        let name = c.name.clone();
        self.wallet_changed(from);
        self.notice(
            from,
            format!("이웃 화분에 물을 줬어요 +{}코인", garden::NEIGHBOR_PAY),
        );
        if let Some(addr) = self.addr_of(owner) {
            self.notice(addr, format!("{name}님이 화분에 물을 줬어요"));
        }
        self.did(from, Task::Water, 1);
    }
}
