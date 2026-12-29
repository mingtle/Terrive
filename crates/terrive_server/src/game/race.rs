//! 달리기 경주: 출발 깃발에서 F로 시작, 깃발 네 개를 순서대로 지나 돌아오면 기록.

use std::net::SocketAddr;

use terrive_shared::TICK_RATE;
use terrive_shared::components::{InZone, Transform};
use terrive_shared::map::OUTDOOR;
use terrive_shared::protocol::{NOT_RACING, ServerMsg};
use terrive_shared::race::{
    self, CHECKPOINTS, LEADERBOARD, TIME_LIMIT_SECS, format_time, insert_record,
};
use terrive_store::Job;

use super::{Server, WALLET_RESEND_TICKS};

/// 달리는 중인 경주
#[derive(Debug, Clone, Copy)]
pub(super) struct RaceRun {
    pub start_tick: u32,
    /// 다음에 지날 깃발 (CHECKPOINTS.len()이면 출발 깃발로 돌아오기)
    pub next: usize,
}

fn ticks_to_ms(ticks: u32) -> u32 {
    (ticks as u64 * 1000 / TICK_RATE as u64).min(u32::MAX as u64) as u32
}

impl Server {
    pub(super) fn race_board_msg(&self) -> ServerMsg {
        ServerMsg::RaceBoard {
            entries: self
                .race_board
                .iter()
                .take(LEADERBOARD)
                .map(|(_, name, ms)| (name.clone(), *ms))
                .collect(),
        }
    }

    fn race_msg(&self, run: Option<RaceRun>) -> ServerMsg {
        match run {
            Some(r) => ServerMsg::Race {
                next: r.next as u8,
                elapsed_ms: ticks_to_ms(self.tick.wrapping_sub(r.start_tick)),
            },
            None => ServerMsg::Race {
                next: NOT_RACING,
                elapsed_ms: 0,
            },
        }
    }

    fn set_race(&mut self, addr: SocketAddr, run: Option<RaceRun>) {
        if let Some(c) = self.clients.get_mut(&addr) {
            c.race = run;
        }
        self.send(addr, &self.race_msg(run));
    }

    pub(super) fn on_race(&mut self, from: SocketAddr, request: u32) {
        if !self.fresh_request(from, request) {
            return;
        }
        let Some(c) = self.clients.get(&from) else {
            return;
        };
        if c.race.is_some() {
            self.set_race(from, None);
            self.notice(from, "경주를 그만뒀어요");
            return;
        }
        let zone = self
            .world
            .get::<InZone>(c.entity)
            .copied()
            .unwrap_or_default()
            .0;
        let Some(t) = self.world.get::<Transform>(c.entity) else {
            return;
        };
        // 손이 닿는 거리 판정에 조금 여유를 준다 (클라이언트와 위치가 살짝 다를 수 있다)
        let close = terrive_shared::map::horizontal_distance(t.position, race::START)
            <= race::START_REACH + 0.5;
        if zone != OUTDOOR || !close {
            self.notice(from, "출발 깃발 앞에서 시작할 수 있어요");
            return;
        }
        let run = RaceRun {
            start_tick: self.tick,
            next: 0,
        };
        self.set_race(from, Some(run));
        self.notice(from, "출발! 깃발을 순서대로 지나 다시 여기로 돌아와요");
    }

    pub(super) fn update_race(&mut self) {
        let limit = TIME_LIMIT_SECS * TICK_RATE;
        let addrs: Vec<SocketAddr> = self
            .clients
            .iter()
            .filter(|(_, c)| c.race.is_some())
            .map(|(a, _)| *a)
            .collect();
        for addr in addrs {
            let c = &self.clients[&addr];
            let Some(mut run) = c.race else { continue };
            let zone = self
                .world
                .get::<InZone>(c.entity)
                .copied()
                .unwrap_or_default()
                .0;
            let position = self
                .world
                .get::<Transform>(c.entity)
                .map_or(race::START, |t| t.position);
            let elapsed = self.tick.wrapping_sub(run.start_tick);
            if zone != OUTDOOR {
                self.set_race(addr, None);
                self.notice(addr, "건물에 들어가서 경주가 끝났어요");
                continue;
            }
            if elapsed > limit {
                self.set_race(addr, None);
                self.notice(addr, "시간이 너무 지나 경주가 끝났어요");
                continue;
            }
            if !race::reached(run.next, position) {
                if self.tick.is_multiple_of(WALLET_RESEND_TICKS) {
                    self.send(addr, &self.race_msg(Some(run)));
                }
                continue;
            }
            run.next += 1;
            if run.next <= CHECKPOINTS.len() {
                let text = if run.next == CHECKPOINTS.len() {
                    "마지막 깃발! 출발 깃발로 돌아가요".to_string()
                } else {
                    format!("깃발 {}/{} 통과!", run.next, CHECKPOINTS.len())
                };
                self.set_race(addr, Some(run));
                self.notice(addr, text);
                continue;
            }
            self.finish_race(addr, ticks_to_ms(elapsed));
        }
    }

    fn finish_race(&mut self, addr: SocketAddr, ms: u32) {
        self.set_race(addr, None);
        let Some(c) = self.clients.get_mut(&addr) else {
            return;
        };
        let (account, name) = (c.id, c.name.clone());
        let best = c.race_best.is_none_or(|b| ms < b);
        if best {
            c.race_best = Some(ms);
            self.store.submit(Job::SaveRaceBest { account, ms });
        }
        let before = self.race_board.clone();
        insert_record(&mut self.race_board, account, &name, ms);
        self.race_board.truncate(LEADERBOARD);
        let text = if best {
            format!("도착! {} · 내 가장 빠른 기록이에요", format_time(ms))
        } else {
            format!("도착! {}", format_time(ms))
        };
        self.notice(addr, text);
        self.did(addr, terrive_shared::daily::Task::Race, 1);
        if self.race_board != before {
            let msg = self.race_board_msg();
            for a in self.clients.keys() {
                self.send(*a, &msg);
            }
        }
    }
}
