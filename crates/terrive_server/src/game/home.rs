//! 집: 들어가기·나가기, 이웃 방문, 가구 놓기·집어넣기.
//!
//! 집은 사람마다 따로 있는 구역이다 (home_zone_of). 모두 같은 HOME 틀(방 모양)을 쓰고,
//! 놓인 가구만 다르다. 드나들기는 문 트리거가 아니라 서버가 옮겨 주는 방식이다
//! (누구 집으로 갈지 서버가 정해야 하므로). 이웃 집은 그 사람이 집에 있을 때만 갈 수 있다.

use std::net::SocketAddr;

use terrive_math::Vec3;
use terrive_shared::components::{InZone, Motion, Transform};
use terrive_shared::daily::Task;
use terrive_shared::guide::Guide;
use terrive_shared::home::{self, DecorPiece, MAX_DECOR, PICKUP_REACH};
use terrive_shared::items::{self, ItemId, object_particle};
use terrive_shared::map::{
    HOME_DOOR_REACH, OUTDOOR, SharedMap, ZoneId, home_zone_of, horizontal_distance, is_home,
};
use terrive_shared::movement::ZoneObstacles;
use terrive_shared::protocol::{MAX_WHOIS, ServerMsg};
use terrive_store::{DecorRecord, Job};

use super::Server;

/// 거리 판정 여유 (클라이언트 예측과 서버 위치가 살짝 다를 수 있다)
const SLACK: f32 = 0.5;

impl Server {
    pub(super) fn notice(&self, to: SocketAddr, text: impl Into<String>) {
        self.send(to, &ServerMsg::Notice { text: text.into() });
    }

    pub(super) fn place_of(&self, addr: SocketAddr) -> Option<(ZoneId, Transform)> {
        let c = self.clients.get(&addr)?;
        let t = *self.world.get::<Transform>(c.entity)?;
        let zone = self
            .world
            .get::<InZone>(c.entity)
            .copied()
            .unwrap_or_default()
            .0;
        Some((zone, t))
    }

    /// 서버가 캐릭터를 다른 곳으로 옮긴다. 밀린 입력은 처리한 것으로 친다.
    fn teleport(&mut self, addr: SocketAddr, zone: ZoneId, position: Vec3, yaw: f32) {
        let Some(c) = self.clients.get_mut(&addr) else {
            return;
        };
        if let Some(last) = c.inputs.back() {
            c.ack = last.seq;
        }
        c.inputs.clear();
        c.last_action = Default::default();
        let e = c.entity;
        self.world.insert(e, Transform::at(position).with_yaw(yaw));
        self.world.insert(e, InZone(zone));
        self.world.insert(
            e,
            Motion {
                on_ground: true,
                ..Default::default()
            },
        );
    }

    /// 이 집 구역의 주인 계정
    pub(super) fn owner_of(&self, zone: ZoneId) -> Option<u64> {
        self.homes
            .keys()
            .copied()
            .find(|account| home_zone_of(*account) == zone)
    }

    fn decor_msg(&self, zone: ZoneId) -> ServerMsg {
        let owner = self.owner_of(zone);
        ServerMsg::Decor {
            zone,
            owner: owner
                .and_then(|a| self.home_owner_names.get(&a).cloned())
                .unwrap_or_default(),
            pieces: owner
                .and_then(|a| self.homes.get(&a).cloned())
                .unwrap_or_default(),
        }
    }

    /// 이 집 구역에 있는 모든 사람에게 가구 목록을 보낸다
    pub(super) fn send_decor_to_zone(&self, zone: ZoneId) {
        let msg = self.decor_msg(zone);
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

    /// 집에 있는 사람들에게 가구 목록을 다시 보낸다 (사라진 패킷 대비)
    pub(super) fn resend_decor(&self) {
        let mut zones: Vec<ZoneId> = self
            .clients
            .values()
            .map(|c| {
                self.world
                    .get::<InZone>(c.entity)
                    .copied()
                    .unwrap_or_default()
                    .0
            })
            .filter(|z| is_home(*z))
            .collect();
        zones.sort_unstable();
        zones.dedup();
        for zone in zones {
            self.send_decor_to_zone(zone);
            self.send_garden_to_zone(zone);
            self.send_notes_to_zone(zone);
        }
    }

    /// 이 사람 집의 가구를 몸이 부딪히는 장애물로 반영한다
    pub(super) fn refresh_obstacles(&mut self, account: u64) {
        let boxes = self
            .homes
            .get(&account)
            .map(|p| home::decor_boxes(p))
            .unwrap_or_default();
        self.world
            .resource_mut::<ZoneObstacles>()
            .0
            .insert(home_zone_of(account), boxes);
    }

    fn save_home(&self, account: u64) {
        let pieces = self
            .homes
            .get(&account)
            .map(|p| {
                p.iter()
                    .map(|d| DecorRecord {
                        id: d.id,
                        item: d.item,
                        x: d.x,
                        z: d.z,
                        yaw: d.yaw,
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.store.submit(Job::SaveHome { account, pieces });
    }

    pub(super) fn on_enter_home(&mut self, from: SocketAddr, request: u32, host: Option<u64>) {
        if !self.fresh_request(from, request) {
            return;
        }
        let map: SharedMap = self.world.resource::<SharedMap>().clone();
        let Some((zone, t)) = self.place_of(from) else {
            return;
        };
        let entrance = (zone == OUTDOOR)
            .then(|| {
                map.house_entrances
                    .iter()
                    .copied()
                    .find(|p| horizontal_distance(*p, t.position) <= HOME_DOOR_REACH + SLACK)
            })
            .flatten();
        let Some(entrance) = entrance else {
            self.notice(from, "집 입구에서 들어갈 수 있어요");
            return;
        };
        let me = &self.clients[&from];
        let (target, owner_name) = match host {
            None => (home_zone_of(me.id), None),
            Some(entity) => {
                let Some(host) = self.clients.values().find(|c| c.entity.to_bits() == entity)
                else {
                    self.notice(from, "그 이웃을 찾을 수 없어요");
                    return;
                };
                let home = home_zone_of(host.id);
                let at_home = self
                    .world
                    .get::<InZone>(host.entity)
                    .copied()
                    .unwrap_or_default()
                    .0
                    == home;
                if !at_home {
                    let text = format!("{}님은 지금 집에 없어요", host.name);
                    self.notice(from, text);
                    return;
                }
                (home, Some(host.name.clone()))
            }
        };
        if let Some(c) = self.clients.get_mut(&from) {
            c.return_to = entrance;
        }
        self.arrive_home(from, target);
        match owner_name {
            None => self.notice(from, "집에 왔어요. 가방(I)에서 가구를 쓰면 놓을 수 있어요"),
            Some(name) => self.notice(from, format!("{name}님 집에 놀러 왔어요")),
        }
    }

    /// 집 안으로 옮기고 그 집의 모습을 알려준다
    pub(super) fn arrive_home(&mut self, from: SocketAddr, target: ZoneId) {
        let arrival = self.world.resource::<SharedMap>().home_arrival;
        self.teleport(from, target, arrival, std::f32::consts::PI);
        self.send(from, &self.decor_msg(target));
        self.send_garden_to_zone(target);
        self.send_notes_to_zone(target);
    }

    pub(super) fn on_leave_home(&mut self, from: SocketAddr, request: u32) {
        if !self.fresh_request(from, request) {
            return;
        }
        let map: SharedMap = self.world.resource::<SharedMap>().clone();
        let Some((zone, t)) = self.place_of(from) else {
            return;
        };
        if !is_home(zone) {
            return;
        }
        if horizontal_distance(map.home_exit, t.position) > HOME_DOOR_REACH + SLACK {
            self.notice(from, "문 앞에서 나갈 수 있어요");
            return;
        }
        let back = self.clients[&from].return_to;
        // 집을 등지고 선다: 입구에서 가장 가까운 집 문 반대쪽
        let yaw = map
            .buildings
            .iter()
            .min_by(|a, b| {
                horizontal_distance(a.footprint.center(), back)
                    .total_cmp(&horizontal_distance(b.footprint.center(), back))
            })
            .map_or(0.0, |b| {
                if b.door_side > 0.0 {
                    0.0
                } else {
                    std::f32::consts::PI
                }
            });
        self.teleport(from, OUTDOOR, back, yaw);
    }

    pub(super) fn on_list_homes(&self, from: SocketAddr) {
        let Some(me) = self.clients.get(&from) else {
            return;
        };
        let entries: Vec<(u64, String)> = self
            .clients
            .values()
            .filter(|c| c.id != me.id)
            .filter(|c| {
                self.world
                    .get::<InZone>(c.entity)
                    .copied()
                    .unwrap_or_default()
                    .0
                    == home_zone_of(c.id)
            })
            .take(MAX_WHOIS)
            .map(|c| (c.entity.to_bits(), c.name.clone()))
            .collect();
        self.send(from, &ServerMsg::Homes { entries });
    }

    /// 가구를 썼다: 내 집이면 앞에 놓는다. 다루었으면 true.
    pub(super) fn try_place(&mut self, from: SocketAddr, item: ItemId) -> bool {
        let Some(def) = items::item(item) else {
            return false;
        };
        let Some(shape) = def.furniture else {
            return false;
        };
        let Some((zone, t)) = self.place_of(from) else {
            return true;
        };
        let account = self.clients[&from].id;
        if zone != home_zone_of(account) {
            self.notice(from, def.use_text);
            return true;
        }
        let pieces = self.homes.entry(account).or_default();
        if pieces.len() >= MAX_DECOR {
            self.notice(from, "집이 가득 찼어요. 가구를 몇 개 집어넣어 주세요");
            return true;
        }
        let c = self.clients.get_mut(&from).expect("위에서 확인함");
        if !c.wallet.remove(item, 1) {
            let text = format!("{}{} 갖고 있지 않아요", def.name, object_particle(def.name));
            self.notice(from, text);
            return true;
        }
        let (x, z, yaw) = home::placement(t.position, t.yaw, &shape);
        let map: SharedMap = self.world.resource::<SharedMap>().clone();
        // 문 앞과 화분 앞은 비워 둔다
        let mut keep_clear = vec![map.home_exit, map.home_arrival];
        for i in 0..terrive_shared::garden::PLOTS {
            let p = terrive_shared::garden::planter(i);
            keep_clear.push(p);
            keep_clear.push(p + terrive_math::Vec3::X * 1.0);
        }
        if home::blocks_doorway(x, z, yaw, &shape, &keep_clear) {
            self.notice(
                from,
                "문 앞과 화분 앞은 비워 둬야 해요. 다른 곳을 보고 놓아 주세요",
            );
            return true;
        }
        let pieces = self.homes.entry(account).or_default();
        pieces.push(DecorPiece {
            id: home::next_id(pieces),
            item,
            x,
            z,
            yaw,
        });
        self.save_home(account);
        self.refresh_obstacles(account);
        self.wallet_changed(from);
        self.send_decor_to_zone(zone);
        self.notice(
            from,
            format!(
                "{}{} 놓았어요 (가까이에서 F: 집어넣기)",
                def.name,
                object_particle(def.name)
            ),
        );
        self.guide_event(from, Guide::Place);
        self.did(from, Task::Decorate, 1);
        true
    }

    pub(super) fn on_pickup(&mut self, from: SocketAddr, request: u32, piece: u32) {
        if !self.fresh_request(from, request) {
            return;
        }
        let Some((zone, t)) = self.place_of(from) else {
            return;
        };
        let account = self.clients[&from].id;
        if zone != home_zone_of(account) {
            self.notice(from, "내 집의 가구만 집어넣을 수 있어요");
            return;
        }
        let Some(found) = self.homes.get(&account).and_then(|p| {
            p.iter().position(|d| {
                d.id == piece
                    && horizontal_distance(d.position(), t.position) <= PICKUP_REACH + SLACK
            })
        }) else {
            return;
        };
        let item = self.homes[&account][found].item;
        let c = self.clients.get_mut(&from).expect("위에서 확인함");
        if !c.wallet.add(item, 1) {
            self.notice(from, "가방이 가득 찼어요");
            return;
        }
        if let Some(p) = self.homes.get_mut(&account) {
            p.remove(found);
        }
        self.save_home(account);
        self.refresh_obstacles(account);
        self.wallet_changed(from);
        self.send_decor_to_zone(zone);
        let name = items::item(item).map_or("가구", |d| d.name);
        self.notice(
            from,
            format!("{name}{} 가방에 넣었어요", object_particle(name)),
        );
    }
}
