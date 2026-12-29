//! 놀이: 낚시, 운동장 공차기, 저녁 광장 축제.

use std::net::SocketAddr;

use terrive_math::Vec3;
use terrive_shared::components::{Action, InZone, Motion, Transform};
use terrive_shared::daily::Task;
use terrive_shared::items::{self, FISHING_ROD, format_coins, object_particle};
use terrive_shared::map::{OUTDOOR, ZoneId};
use terrive_shared::play::{
    BITE_MAX_SECS, BITE_MIN_SECS, BITE_WINDOW_SECS, DANCE_TOGETHER, FESTIVAL_MAX_PER_DAY,
    FESTIVAL_PAY, FESTIVAL_PAY_STEP_MINUTES, FIELD, GOAL_MAX_PER_DAY, GOAL_PAY, Goal, ball_step,
    festival_on, in_plaza, near_pond, roll_fish,
};
use terrive_shared::protocol::{FishState, ServerMsg};
use terrive_shared::season::Season;
use terrive_shared::{TICK_RATE, TIME_SCALE};

use super::{Server, WALLET_RESEND_TICKS};

/// 물고기가 문 동안 이 틱마다 다시 알린다 (패킷이 사라져도 놓치지 않게)
const BITE_RESEND_TICKS: u32 = 6;
/// 운동장 근처에 아무도 없이 이만큼 지나면 점수를 0:0으로 돌린다
const SCORE_RESET_TICKS: u32 = TICK_RATE * 60;

/// 낚싯대를 드리운 상태
#[derive(Debug, Clone, Copy)]
pub(super) struct Cast {
    pub state: FishState,
    /// 물고기가 무는 틱 (Bite가 되면 놓치는 틱 계산의 기준)
    pub bite_tick: u32,
}

impl Server {
    fn random_bite_tick(&mut self) -> u32 {
        let secs = self.rng.range(BITE_MIN_SECS, BITE_MAX_SECS);
        self.tick.wrapping_add((secs * TICK_RATE as f32) as u32)
    }

    fn zone_and_motion(&self, addr: SocketAddr) -> Option<(ZoneId, Transform, Motion)> {
        let c = self.clients.get(&addr)?;
        Some((
            self.world
                .get::<InZone>(c.entity)
                .copied()
                .unwrap_or_default()
                .0,
            *self.world.get::<Transform>(c.entity)?,
            self.world
                .get::<Motion>(c.entity)
                .copied()
                .unwrap_or_default(),
        ))
    }

    pub(super) fn update_play(&mut self, dt: f32) {
        self.update_fishing();
        self.update_ball(dt);
        self.update_festival(dt);
    }

    fn set_cast(&mut self, addr: SocketAddr, cast: Option<Cast>) {
        let Some(c) = self.clients.get_mut(&addr) else {
            return;
        };
        c.cast = cast;
        let state = cast.map_or(FishState::Idle, |c| c.state);
        self.send(addr, &ServerMsg::Fishing { state });
    }

    fn update_fishing(&mut self) {
        let tick = self.tick;
        let addrs: Vec<SocketAddr> = self.clients.keys().copied().collect();
        for addr in addrs {
            let Some((zone, t, motion)) = self.zone_and_motion(addr) else {
                continue;
            };
            let c = &self.clients[&addr];
            let fishing = motion.action == Action::Fish
                && near_pond(zone, t.position)
                && c.wallet.count(FISHING_ROD) > 0;
            match (fishing, c.cast) {
                (false, None) => {}
                (false, Some(_)) => self.set_cast(addr, None),
                (true, None) => {
                    let bite_tick = self.random_bite_tick();
                    self.set_cast(
                        addr,
                        Some(Cast {
                            state: FishState::Waiting,
                            bite_tick,
                        }),
                    );
                }
                (true, Some(cast)) => match cast.state {
                    FishState::Waiting if tick.wrapping_sub(cast.bite_tick) < u32::MAX / 2 => {
                        self.set_cast(
                            addr,
                            Some(Cast {
                                state: FishState::Bite,
                                bite_tick: tick,
                            }),
                        );
                    }
                    FishState::Bite => {
                        let window = (BITE_WINDOW_SECS * TICK_RATE as f32) as u32;
                        if tick.wrapping_sub(cast.bite_tick) > window {
                            self.notice(addr, "물고기가 도망갔어요. 다시 기다려 봐요");
                            let bite_tick = self.random_bite_tick();
                            self.set_cast(
                                addr,
                                Some(Cast {
                                    state: FishState::Waiting,
                                    bite_tick,
                                }),
                            );
                        } else if tick.is_multiple_of(BITE_RESEND_TICKS) {
                            self.send(addr, &ServerMsg::Fishing { state: cast.state });
                        }
                    }
                    _ if tick.is_multiple_of(WALLET_RESEND_TICKS) => {
                        self.send(addr, &ServerMsg::Fishing { state: cast.state });
                    }
                    _ => {}
                },
            }
        }
    }

    pub(super) fn on_reel(&mut self, from: SocketAddr, request: u32) {
        if !self.fresh_request(from, request) {
            return;
        }
        let Some(cast) = self.clients.get(&from).and_then(|c| c.cast) else {
            return;
        };
        if cast.state == FishState::Bite {
            let (kind, size) = (self.rng.next_f32(), self.rng.next_f32());
            let season = Season::of(self.clock().day());
            let (fish, cm) = roll_fish(season, kind, size);
            let name = items::item(fish.item).map_or("물고기", |d| d.name);
            let c = self.clients.get_mut(&from).expect("위에서 확인함");
            if c.wallet.add(fish.item, 1) {
                self.wallet_changed(from);
                self.notice(
                    from,
                    format!("{name}{} 낚았어요! ({cm}cm)", object_particle(name)),
                );
                self.collected(from, fish.item, 1);
                self.did(from, Task::Fish, 1);
            } else {
                self.notice(from, format!("{name}! 그런데 가방이 가득 차서 놓아 줬어요"));
            }
        } else {
            self.notice(from, "너무 일찍 당겼어요. 물고기가 놀라 달아났어요");
        }
        let bite_tick = self.random_bite_tick();
        self.set_cast(
            from,
            Some(Cast {
                state: FishState::Waiting,
                bite_tick,
            }),
        );
    }

    fn update_ball(&mut self, dt: f32) {
        let near_field = FIELD.grow(2.0);
        let mut kickers = Vec::new();
        let mut anyone_near = false;
        for c in self.clients.values() {
            let zone = self
                .world
                .get::<InZone>(c.entity)
                .copied()
                .unwrap_or_default()
                .0;
            let (Some(t), Some(m)) = (
                self.world.get::<Transform>(c.entity),
                self.world.get::<Motion>(c.entity),
            ) else {
                continue;
            };
            if zone != OUTDOOR || !near_field.contains(t.position.x, t.position.z) {
                continue;
            }
            anyone_near = true;
            if m.on_ground || t.position.y < 0.8 {
                kickers.push((t.position, m.ground_speed, t.yaw));
            }
        }
        if anyone_near {
            self.field_idle_ticks = 0;
        } else {
            self.field_idle_ticks = self.field_idle_ticks.saturating_add(1);
            if self.field_idle_ticks == SCORE_RESET_TICKS {
                self.score = (0, 0);
            }
        }
        if let Some(goal) = ball_step(&mut self.ball, &kickers, dt) {
            let team = match goal {
                Goal::West => {
                    self.score.1 += 1;
                    "동쪽"
                }
                Goal::East => {
                    self.score.0 += 1;
                    "서쪽"
                }
            };
            let text = format!(
                "골! {team} 팀 득점 — 서쪽 {} : {} 동쪽",
                self.score.0, self.score.1
            );
            let watchers = FIELD.grow(15.0);
            let to: Vec<SocketAddr> = self
                .clients
                .iter()
                .filter(|(_, c)| {
                    self.world
                        .get::<InZone>(c.entity)
                        .copied()
                        .unwrap_or_default()
                        .0
                        == OUTDOOR
                        && self
                            .world
                            .get::<Transform>(c.entity)
                            .is_some_and(|t| watchers.contains(t.position.x, t.position.z))
                })
                .map(|(a, _)| *a)
                .collect();
            for addr in to {
                self.notice(addr, text.clone());
            }
            self.pay_goal();
        }
    }

    /// 둘 이상이 운동장에서 뛰고 있었으면 골의 기쁨을 나눈다
    fn pay_goal(&mut self) {
        let day = self.clock().day();
        let players: Vec<SocketAddr> = self
            .clients
            .keys()
            .copied()
            .filter(|a| {
                self.place_of(*a).is_some_and(|(z, t)| {
                    z == OUTDOOR && FIELD.contains(t.position.x, t.position.z)
                })
            })
            .collect();
        if players.len() < 2 {
            return;
        }
        for addr in players {
            let c = self.clients.get_mut(&addr).expect("목록에서 꺼냄");
            let earned = self.goal_earned.entry(c.id).or_insert((day, 0));
            if earned.0 != day {
                *earned = (day, 0);
            }
            if earned.1 >= GOAL_MAX_PER_DAY {
                continue;
            }
            earned.1 += GOAL_PAY;
            c.wallet.earn(GOAL_PAY);
            self.wallet_changed(addr);
            self.notice(addr, format!("함께 뛴 골 +{GOAL_PAY}코인"));
        }
    }

    pub(super) fn ball_msg(&self) -> ServerMsg {
        ServerMsg::Ball {
            tick: self.tick,
            position: self.ball.position,
            velocity: self.ball.velocity,
            score: self.score,
        }
    }

    fn update_festival(&mut self, dt: f32) {
        let (day, hour) = {
            let clock = self.clock();
            (clock.day(), clock.hour())
        };
        let on = festival_on(hour);
        if on != self.festival_was_on {
            self.festival_was_on = on;
            let name = Season::of(day).festival();
            let text = if on {
                format!("{name}가 시작됐어요! 광장에서 춤추면(3) 코인을 받아요. 함께 추면 두 배!")
            } else {
                format!("오늘의 {name}가 끝났어요. 내일 저녁 7시에 또 만나요")
            };
            let outdoors: Vec<SocketAddr> = self
                .clients
                .iter()
                .filter(|(_, c)| {
                    self.world
                        .get::<InZone>(c.entity)
                        .copied()
                        .unwrap_or_default()
                        .0
                        == OUTDOOR
                })
                .map(|(a, _)| *a)
                .collect();
            for addr in outdoors {
                self.notice(addr, text.clone());
            }
        }
        if !on {
            return;
        }
        let step = FESTIVAL_PAY_STEP_MINUTES as f64 * 60.0;
        let game_seconds = dt as f64 * TIME_SCALE;
        let addrs: Vec<SocketAddr> = self.clients.keys().copied().collect();
        let dancers: Vec<(SocketAddr, Vec3)> = addrs
            .iter()
            .filter_map(|a| {
                let (zone, t, m) = self.zone_and_motion(*a)?;
                (m.action == Action::Dance && in_plaza(zone, t.position))
                    .then_some((*a, t.position))
            })
            .collect();
        for addr in addrs {
            let Some((zone, t, motion)) = self.zone_and_motion(addr) else {
                continue;
            };
            let together = dancers
                .iter()
                .any(|(a, p)| *a != addr && (*p - t.position).length() <= DANCE_TOGETHER);
            let (pay, most) = if together {
                (FESTIVAL_PAY * 2, FESTIVAL_MAX_PER_DAY * 2)
            } else {
                (FESTIVAL_PAY, FESTIVAL_MAX_PER_DAY)
            };
            if motion.action != Action::Dance || !in_plaza(zone, t.position) {
                continue;
            }
            let c = self.clients.get_mut(&addr).expect("목록에서 꺼냄");
            c.festival_seconds += game_seconds;
            if c.festival_seconds < step {
                continue;
            }
            c.festival_seconds -= step;
            let account = c.id;
            self.did(addr, Task::Dance, 1);
            let earned = self.festival_earned.entry(account).or_insert((day, 0));
            if earned.0 != day {
                *earned = (day, 0);
            }
            if earned.1 >= most {
                continue;
            }
            earned.1 += pay;
            let total = earned.1;
            let c = self.clients.get_mut(&addr).expect("목록에서 꺼냄");
            c.wallet.earn(pay);
            self.wallet_changed(addr);
            self.notice(
                addr,
                format!(
                    "{} +{}코인 (오늘 {} / {})",
                    if together {
                        "함께 춤춰서 두 배!"
                    } else {
                        "축제 참여"
                    },
                    format_coins(pay),
                    format_coins(total),
                    format_coins(most)
                ),
            );
        }
    }
}
