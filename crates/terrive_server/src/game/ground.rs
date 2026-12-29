//! 바닥에 놓인 물건: 가방에서 꺼내 발밑에 내려놓고, 누구든 가까이 가서 주울 수 있다.
//!
//! 바닥 물건은 저장하지 않는다 (서버를 다시 켜면 사라진다). 오래 두면 저절로 사라지고,
//! 한 구역에 놓을 수 있는 수에도 한도가 있다 (마을이 물건으로 뒤덮이지 않게).

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use terrive_math::Vec3;
use terrive_shared::items::{self, ItemId, TAKE_REACH, object_particle};
use terrive_shared::map::{OUTDOOR, ZoneId, horizontal_distance};
use terrive_shared::protocol::{GroundItem, MAX_GROUND, ServerMsg};

use super::{INTEREST_RADIUS, Server};

/// 바닥 물건이 저절로 사라지기까지
pub(super) const GROUND_LIFETIME: Duration = Duration::from_secs(10 * 60);
/// 한 구역에 놓일 수 있는 물건 수
pub(super) const MAX_PER_ZONE: usize = 200;
/// 발 앞 이만큼에 내려놓는다
const DROP_AHEAD: f32 = 0.9;

pub(super) struct Dropped {
    pub view: GroundItem,
    pub zone: ZoneId,
    pub expires: Instant,
}

impl Server {
    pub(super) fn on_drop(&mut self, from: SocketAddr, request: u32, item: ItemId, count: u32) {
        if !self.fresh_request(from, request) {
            return;
        }
        let Some(def) = items::item(item) else {
            return;
        };
        let Some((zone, t)) = self.place_of(from) else {
            return;
        };
        if count == 0 {
            return;
        }
        if item == items::PARCEL {
            self.notice(
                from,
                "전해 주기로 한 꾸러미예요. 수첩에서 부탁을 그만둘 수 있어요",
            );
            return;
        }
        if self.ground.iter().filter(|g| g.zone == zone).count() >= MAX_PER_ZONE {
            self.notice(from, "여기에는 더 내려놓을 자리가 없어요");
            return;
        }
        let c = self.clients.get_mut(&from).expect("place_of가 확인함");
        if !c.wallet.remove(item, count) {
            self.notice(
                from,
                format!(
                    "{}{} 그만큼 갖고 있지 않아요",
                    def.name,
                    object_particle(def.name)
                ),
            );
            return;
        }
        // 바라보는 쪽 발 앞 (조금씩 흩어 겹치지 않게)
        let jitter = Vec3::new(
            self.rng.range(-0.25, 0.25),
            0.0,
            self.rng.range(-0.25, 0.25),
        );
        let ahead = Vec3::new(t.yaw.sin(), 0.0, t.yaw.cos()) * DROP_AHEAD;
        let at = t.position + ahead + jitter;
        let id = self.next_ground_id;
        self.next_ground_id = self.next_ground_id.wrapping_add(1).max(1);
        self.ground.push(Dropped {
            view: GroundItem {
                id,
                item,
                count,
                position: Vec3::new(at.x, t.position.y, at.z),
                yaw: self.rng.range(0.0, std::f32::consts::TAU),
            },
            zone,
            expires: Instant::now() + GROUND_LIFETIME,
        });
        self.wallet_changed(from);
        let amount = if count > 1 {
            format!(" {count}개")
        } else {
            String::new()
        };
        self.notice(
            from,
            format!(
                "{}{amount}{} 바닥에 내려놓았어요",
                def.name,
                if count > 1 {
                    "를"
                } else {
                    object_particle(def.name)
                }
            ),
        );
        self.send_ground_to_zone(zone);
    }

    pub(super) fn on_take(&mut self, from: SocketAddr, request: u32, id: u32) {
        if !self.fresh_request(from, request) {
            return;
        }
        let Some((zone, t)) = self.place_of(from) else {
            return;
        };
        let Some(found) = self.ground.iter().position(|g| g.view.id == id) else {
            self.notice(from, "이미 누가 주워 갔어요");
            return;
        };
        let g = &self.ground[found];
        if g.zone != zone || horizontal_distance(g.view.position, t.position) > TAKE_REACH + 0.5 {
            self.notice(from, "너무 멀어요");
            return;
        }
        let (item, count) = (g.view.item, g.view.count);
        let c = self.clients.get_mut(&from).expect("place_of가 확인함");
        if !c.wallet.add(item, count) {
            self.notice(from, "가방이 가득 찼어요");
            return;
        }
        self.ground.remove(found);
        self.wallet_changed(from);
        let name = items::item(item).map_or("물건", |d| d.name);
        let text = if count > 1 {
            format!("{name} {count}개를 주웠어요")
        } else {
            format!("{name}{} 주웠어요", object_particle(name))
        };
        self.notice(from, text);
        self.send_ground_to_zone(zone);
    }

    /// 한 사람에게 보낼 바닥 물건: 같은 구역에서 (바깥이면 가까운 것만) 가까운 순
    fn ground_for(&self, addr: SocketAddr) -> Option<ServerMsg> {
        let (zone, t) = self.place_of(addr)?;
        let mut near: Vec<(f32, GroundItem)> = self
            .ground
            .iter()
            .filter(|g| g.zone == zone)
            .map(|g| (horizontal_distance(g.view.position, t.position), g.view))
            .filter(|(d, _)| zone != OUTDOOR || *d <= INTEREST_RADIUS)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(MAX_GROUND);
        Some(ServerMsg::Ground {
            items: near.into_iter().map(|(_, g)| g).collect(),
        })
    }

    pub(super) fn send_ground(&self, addr: SocketAddr) {
        if let Some(msg) = self.ground_for(addr) {
            self.send(addr, &msg);
        }
    }

    fn send_ground_to_zone(&self, zone: ZoneId) {
        for (addr, c) in &self.clients {
            let here = self
                .world
                .get::<terrive_shared::components::InZone>(c.entity)
                .is_some_and(|z| z.0 == zone);
            if here {
                self.send_ground(*addr);
            }
        }
    }

    /// 오래된 물건을 치운다
    pub(super) fn expire_ground(&mut self) {
        let now = Instant::now();
        let gone: Vec<ZoneId> = self
            .ground
            .iter()
            .filter(|g| g.expires <= now)
            .map(|g| g.zone)
            .collect();
        if gone.is_empty() {
            return;
        }
        self.ground.retain(|g| g.expires > now);
        let mut zones = gone;
        zones.sort_unstable();
        zones.dedup();
        for z in zones {
            self.send_ground_to_zone(z);
        }
    }
}
