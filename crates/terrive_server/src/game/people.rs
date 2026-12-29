//! 주민: 일과에 따라 걸어 다니고, 말을 걸면 이야기하고, 부탁을 한다.

use std::collections::VecDeque;
use std::net::SocketAddr;

use terrive_core::ecs::Entity;
use terrive_math::Vec3;
use terrive_shared::TICK_RATE;
use terrive_shared::avatar::resident_tag;
use terrive_shared::components::{Action, InZone, Motion, MoveInput, Mover, Transform};
use terrive_shared::daily::Task;
use terrive_shared::guide::Guide;
use terrive_shared::items::{self, PARCEL, format_coins};
use terrive_shared::map::{OFFICE, OUTDOOR, SharedMap, ZoneId, horizontal_distance};
use terrive_shared::people::{self, Favour, Spot, TALK_REACH};
use terrive_shared::protocol::ServerMsg;

use super::{PlayerLook, Server};

/// 집 안에 있는 주민의 구역 (아무도 갈 수 없는 번호라 보이지 않는다)
const AWAY: ZoneId = 999;
/// 이만큼 가까워지면 다음 길목으로
const ARRIVE: f32 = 0.5;
/// 이 시간(틱) 동안 제자리면 막힌 것으로 보고 다음 길목으로 옮긴다
const STUCK_TICKS: u32 = TICK_RATE * 2;
/// 말을 건 뒤 이만큼은 멈춰 서서 바라본다
const LISTEN_TICKS: u32 = TICK_RATE * 5;

pub(super) struct Walker {
    pub entity: Entity,
    /// 지금 길을 정한 (구역, 갈 곳)
    planned: Option<(ZoneId, Spot)>,
    path: VecDeque<Vec3>,
    /// 마지막으로 나아간 틱과 그때 자리
    moved: (u32, Vec3),
    listen_until: u32,
}

impl Server {
    /// 주민들을 지금 시각에 있을 곳에 세운다
    pub fn spawn_residents(&mut self) {
        let map: SharedMap = self.world.resource::<SharedMap>().clone();
        let hour = self.clock().hour();
        for (i, r) in people::ALL.iter().enumerate() {
            let (spot, _) = people::plan(i, hour);
            let (zone, at) = people::spot_position(spot, &map).unwrap_or((OUTDOOR, Vec3::ZERO));
            let zone = if matches!(spot, Spot::Home(_)) {
                AWAY
            } else {
                zone
            };
            let entity = self.world.spawn_with((
                Transform::at(at),
                Mover::default(),
                Motion {
                    on_ground: true,
                    ..Default::default()
                },
                PlayerLook(r.avatar, resident_tag(r.avatar, i as u8)),
                InZone(zone),
            ));
            self.residents.push(Walker {
                entity,
                planned: None,
                path: VecDeque::new(),
                moved: (self.tick, at),
                listen_until: 0,
            });
        }
        println!("[server] 주민 {}명", self.residents.len());
    }

    /// 한 틱: 갈 곳을 정하고 걷기 입력을 만든다 (움직이는 것은 movement_system)
    pub(super) fn update_residents(&mut self) {
        if self.residents.is_empty() {
            return;
        }
        let map: SharedMap = self.world.resource::<SharedMap>().clone();
        let hour = self.clock().hour();
        let tick = self.tick;
        let taken: Vec<(u16, Entity)> = self
            .world
            .query::<Motion>()
            .filter_map(|(e, m)| match m.action {
                Action::Sit(s) => Some((s, e)),
                _ => None,
            })
            .collect();
        for (i, w) in self.residents.iter_mut().enumerate() {
            let e = w.entity;
            let mut zone = self.world.get::<InZone>(e).copied().unwrap_or_default().0;
            let Some(t) = self.world.get::<Transform>(e).copied() else {
                continue;
            };
            let (spot, _) = people::plan(i, hour);
            if zone == AWAY && matches!(spot, Spot::Home(_)) {
                // 집에서 쉬는 중: 움직이지 않는다
                self.world.remove::<MoveInput>(e);
                continue;
            }
            if w.planned != Some((zone, spot)) {
                let Some((goal_zone, goal)) = people::spot_position(spot, &map) else {
                    continue;
                };
                let mut at = t.position;
                if zone == AWAY {
                    zone = OUTDOOR;
                    self.world.insert(e, InZone(zone));
                    at = t.position;
                }
                // 다른 구역이면 먼저 그리로 가는 문까지
                let door = |from: ZoneId, to: ZoneId| {
                    map.zone(from)
                        .and_then(|z| z.doors.iter().find(|d| d.to_zone == to))
                        .map(|d| d.trigger.center())
                };
                w.path = match (zone, goal_zone) {
                    (OUTDOOR, OFFICE) => door(OUTDOOR, OFFICE)
                        .map(|d| people::route(at, d).into())
                        .unwrap_or_default(),
                    (OFFICE, OUTDOOR) => door(OFFICE, OUTDOOR).into_iter().collect(),
                    (OUTDOOR, _) => people::route(at, goal).into(),
                    _ => VecDeque::from([goal]),
                };
                w.planned = Some((zone, spot));
                w.moved = (tick, at);
            }
            if tick < w.listen_until {
                self.world.insert(e, MoveInput::default());
                w.moved = (tick, t.position);
                continue;
            }
            // 문은 트리거를 밟아야 넘어가므로 끝까지 다가간다
            let at_seat = zone == OFFICE && matches!(spot, Spot::Desk(_));
            // 문으로 가는 길의 마지막 길목은 닿을 때까지 걷는다 (구역이 바뀌면 길을 새로 정한다)
            let through_door = people::spot_position(spot, &map).is_some_and(|(z, _)| z != zone);
            while let Some(next) = w.path.front() {
                if through_door && w.path.len() == 1 {
                    break;
                }
                let reach = if at_seat { 1.6 } else { ARRIVE };
                if horizontal_distance(*next, t.position) > reach {
                    break;
                }
                w.path.pop_front();
            }
            let Some(&next) = w.path.front() else {
                let action = match spot {
                    Spot::Home(_) if zone == OUTDOOR => {
                        self.world.insert(e, InZone(AWAY));
                        self.world.remove::<MoveInput>(e);
                        w.planned = Some((AWAY, spot));
                        continue;
                    }
                    Spot::At { yaw, action, .. } if zone == OUTDOOR => {
                        if let Some(t) = self.world.get_mut::<Transform>(e) {
                            t.yaw = yaw;
                        }
                        action
                    }
                    Spot::Desk(n) => people::desk_seat(&map, n)
                        .filter(|s| !taken.iter().any(|(t, who)| t == s && *who != e))
                        .map_or(Action::None, Action::Sit),
                    _ => Action::None,
                };
                self.world.insert(
                    e,
                    MoveInput {
                        action,
                        ..Default::default()
                    },
                );
                w.moved = (tick, t.position);
                continue;
            };
            if horizontal_distance(w.moved.1, t.position) > 0.3 {
                w.moved = (tick, t.position);
            } else if tick.wrapping_sub(w.moved.0) > STUCK_TICKS {
                self.world.insert(e, Transform::at(next).with_yaw(t.yaw));
                w.moved = (tick, next);
                continue;
            }
            let d = next - t.position;
            self.world.insert(
                e,
                MoveInput {
                    direction: Vec3::new(d.x, 0.0, d.z).normalize(),
                    walk: true,
                    ..Default::default()
                },
            );
        }
    }

    /// 주민이 이 사람에게만 하는 말 (말풍선과 대화창)
    fn resident_says(&mut self, to: SocketAddr, entity: Entity, text: impl Into<String>) {
        let msg = ServerMsg::Chat {
            id: self.next_chat_id,
            entity: entity.to_bits(),
            text: text.into(),
        };
        self.next_chat_id = self.next_chat_id.wrapping_add(1).max(1);
        // 하나가 사라져도 들리게 두 번 (받는 쪽이 번호로 거른다)
        self.send(to, &msg);
        self.send(to, &msg);
    }

    pub(super) fn on_talk(&mut self, from: SocketAddr, request: u32, entity: u64) {
        if !self.fresh_request(from, request) {
            return;
        }
        let Some(i) = self
            .residents
            .iter()
            .position(|w| w.entity.to_bits() == entity)
        else {
            return;
        };
        let e = self.residents[i].entity;
        let Some((zone, me)) = self.place_of(from) else {
            return;
        };
        let near = self.world.get::<InZone>(e).copied().unwrap_or_default().0 == zone
            && self
                .world
                .get::<Transform>(e)
                .is_some_and(|t| horizontal_distance(t.position, me.position) <= TALK_REACH + 0.5);
        if !near {
            self.notice(from, "조금 더 가까이 가서 말을 걸어 보세요");
            return;
        }
        // 앉아 있지 않으면 말 건 사람을 바라본다
        self.residents[i].listen_until = self.tick + LISTEN_TICKS;
        let sitting = self
            .world
            .get::<Motion>(e)
            .is_some_and(|m| matches!(m.action, Action::Sit(_)));
        if sitting {
            self.residents[i].listen_until = 0;
        } else if let Some(t) = self.world.get_mut::<Transform>(e) {
            let d = me.position - t.position;
            t.yaw = d.x.atan2(d.z);
        }
        self.converse(from, i, e);
    }

    fn converse(&mut self, from: SocketAddr, i: usize, e: Entity) {
        let who = &people::ALL[i];
        let day = self.clock().day() as u32 + 1;
        let Some(p) = self.profile_of(from) else {
            return;
        };
        let (guide, favour) = (p.me.guide, p.me.favour);
        let (first_today, helped) = (p.talked[i] != day, p.helped[i] == day);
        let affinity = p.me.affinity[i];

        if first_today {
            self.edit_profile(from, |p| {
                p.talked[i] = day;
                p.me.affinity[i] = p.me.affinity[i].saturating_add(1);
            });
            self.did(from, Task::Talk, 1);
        }
        if guide == Guide::Meet && i as u8 == people::GREETER {
            self.resident_says(
                from,
                e,
                "반가워요! 이 마을에서는 일하고, 꾸미고, 놀 수 있어요. 먼저 북쪽 회사에 가 볼까요?",
            );
            self.guide_event(from, Guide::Meet);
            return;
        }
        // 부탁받은 것을 가져왔다
        if let Some(f) = favour.filter(|f| f.to as usize == i) {
            let c = self.clients.get_mut(&from).expect("말 건 사람");
            if c.wallet.remove(f.item, f.count) {
                c.wallet.earn(f.reward);
                self.wallet_changed(from);
                self.edit_profile(from, |p| {
                    p.me.favour = None;
                    for n in [f.from as usize, f.to as usize] {
                        p.me.affinity[n] = p.me.affinity[n].saturating_add(4);
                    }
                    p.helped[f.from as usize] = day;
                });
                let thanks = if f.item == PARCEL {
                    "꾸러미를 전해 줘서 고마워요! 기다리고 있었어요."
                } else {
                    "와, 정말 가져다줬네요! 고마워요."
                };
                self.resident_says(from, e, thanks);
                self.notice(
                    from,
                    format!(
                        "{}의 부탁을 들어줬어요 +{}코인",
                        people::ALL[f.from as usize].name,
                        format_coins(f.reward)
                    ),
                );
                self.did(from, Task::Favour, 1);
                return;
            }
            let name = items::item(f.item).map_or("물건", |d| d.name);
            self.resident_says(
                from,
                e,
                format!("{name} {}개, 천천히 가져다주세요. 기다릴게요!", f.count),
            );
            return;
        }
        // 새 부탁: 안내가 끝났고, 다른 부탁이 없고, 오늘 이 사람을 돕지 않았을 때
        if guide == Guide::Done && favour.is_none() && !helped {
            let f = Favour::offer(i as u8, self.rng.next_u64(), affinity);
            if f.item == PARCEL {
                let c = self.clients.get_mut(&from).expect("말 건 사람");
                if !c.wallet.add(PARCEL, 1) {
                    self.resident_says(from, e, "부탁이 있는데… 가방이 가득 찼네요. 다음에요!");
                    return;
                }
                self.wallet_changed(from);
            }
            self.edit_profile(from, |p| p.me.favour = Some(f));
            let ask = if f.item == PARCEL {
                format!(
                    "이 꾸러미를 {}에게 전해 줄래요?",
                    people::ALL[f.to as usize].name
                )
            } else {
                let name = items::item(f.item).map_or("물건", |d| d.name);
                format!("혹시 {name} {}개를 구해다 줄 수 있어요?", f.count)
            };
            self.resident_says(from, e, ask);
            self.notice(from, format!("새 부탁: {}", f.text()));
            return;
        }
        let line = who.talk[self.rng.index(who.talk.len())];
        self.resident_says(from, e, line);
    }
}
