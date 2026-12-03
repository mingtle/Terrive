//! Terrive 서버: 월드의 최종 판정자. 지금은 월드 시간만 진행한다.

use std::thread;
use std::time::{Duration, Instant};

use terrive_core::FixedTimestep;
use terrive_shared::{PROTOCOL_VERSION, TICK_RATE};

fn main() {
    let mut clock = terrive_shared::new_world_clock();
    let mut timestep = FixedTimestep::from_rate(TICK_RATE);
    let tick_interval = Duration::from_secs_f64(timestep.step());
    let mut tick: u64 = 0;
    let mut shown_hour = u32::MAX;

    println!("[server] Terrive 서버 시작 (protocol v{PROTOCOL_VERSION}, {TICK_RATE} tick/s)");

    let mut last = Instant::now();
    loop {
        let now = Instant::now();
        let ticks = timestep.accumulate(now.duration_since(last).as_secs_f64());
        last = now;

        for _ in 0..ticks {
            tick += 1;
            clock.advance(timestep.step());
            // 이후 여기에 이동, 경제, NPC 등 월드 시뮬레이션이 들어간다.
        }

        let hour = clock.hour() as u32;
        if hour != shown_hour {
            shown_hour = hour;
            println!(
                "[server] tick {tick:>8} | {}일차 {hour:02}:00",
                clock.day() + 1
            );
        }

        let elapsed = now.elapsed();
        if elapsed < tick_interval {
            thread::sleep(tick_interval - elapsed);
        }
    }
}
