//! Terrive 서버: 월드의 최종 판정자.
//!
//! 사용법: terrive_server [--port 7777] [--db postgres://사용자:비밀번호@주소/DB이름]
//! --db 대신 환경 변수 TERRIVE_DATABASE_URL을 써도 된다. 둘 다 없으면 메모리에만 저장한다.

mod game;

use std::thread;
use std::time::{Duration, Instant};

use terrive_core::FixedTimestep;
use terrive_net::Endpoint;
use terrive_shared::protocol::DEFAULT_PORT;
use terrive_shared::{PROTOCOL_VERSION, TICK_RATE};
use terrive_store::{MemoryStore, Store};

fn main() {
    let port = parse_port().unwrap_or(DEFAULT_PORT);
    let endpoint = match Endpoint::bind(("0.0.0.0", port)) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("[server] 포트 {port}를 열 수 없습니다: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "[server] Terrive 서버 시작: UDP {port} (protocol v{PROTOCOL_VERSION}, {TICK_RATE} tick/s)"
    );

    let store = match open_store() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[server] 저장소를 열 수 없습니다: {e}");
            std::process::exit(1);
        }
    };
    let mut server = game::Server::new(endpoint, store);
    let mut timestep = FixedTimestep::from_rate(TICK_RATE);
    let step = timestep.step();
    let tick_interval = Duration::from_secs_f64(step);
    let mut shown_hour = u32::MAX;

    let mut last = Instant::now();
    loop {
        let now = Instant::now();
        let ticks = timestep.accumulate(now.duration_since(last).as_secs_f64());
        last = now;

        server.receive();
        for _ in 0..ticks.min(10) {
            server.tick(step as f32);
            if server.snapshot_due() {
                server.broadcast();
            }
        }

        let hour = server.clock().hour() as u32;
        if hour != shown_hour {
            shown_hour = hour;
            println!(
                "[server] {}일차 {hour:02}:00 | 접속 {}명",
                server.clock().day() + 1,
                server.player_count()
            );
        }

        // 다음 틱까지 쉬되, 입력에 빨리 반응하도록 짧게 나눠 잔다
        let elapsed = now.elapsed();
        if elapsed < tick_interval {
            thread::sleep((tick_interval - elapsed).min(Duration::from_millis(5)));
        }
    }
}

fn arg(flag: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).cloned()
}

fn parse_port() -> Option<u16> {
    arg("--port")?.parse().ok()
}

fn open_store() -> Result<Box<dyn Store>, String> {
    let url = arg("--db").or_else(|| std::env::var("TERRIVE_DATABASE_URL").ok());
    match url {
        None => {
            println!("[server] 데이터베이스 설정 없음: 메모리에만 저장합니다 (--db 참고)");
            Ok(Box::new(MemoryStore::new()))
        }
        #[cfg(feature = "postgres")]
        Some(url) => terrive_store::PostgresStore::connect(&url)
            .map(|s| Box::new(s) as Box<dyn Store>)
            .map_err(|e| e.to_string()),
        #[cfg(not(feature = "postgres"))]
        Some(_) => Err("이 서버는 PostgreSQL 기능 없이 빌드되었습니다".into()),
    }
}
