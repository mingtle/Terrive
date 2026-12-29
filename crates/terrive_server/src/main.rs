//! Terrive 서버: 월드의 최종 판정자.
//!
//! 사용법: terrive_server [--port 7777] [--db postgres://사용자:비밀번호@주소/DB이름] [--save 파일] [--key 파일]
//! --db 대신 환경 변수 TERRIVE_DATABASE_URL을 써도 된다. --save를 주면 데이터베이스 없이
//! 그 파일에 저장한다. 모두 없으면 메모리에만 저장한다.
//!
//! 서버 신원 키: 통신 암호화 손잡기에서 서버임을 증명하는 열쇠. --key(기본 terrive_server.key) 파일에
//! 보관하며 없으면 새로 만든다. 이 파일을 잃거나 바꾸면 클라이언트가 "서버 키가 바뀌었다"며 접속을 거부한다.

mod game;

use std::thread;
use std::time::{Duration, Instant};

use terrive_core::FixedTimestep;
use terrive_core::sha256::{from_hex, to_hex};
use terrive_net::Endpoint;
use terrive_net::secure::{SecureServer, ServerIdentity, fingerprint};
use terrive_shared::protocol::DEFAULT_PORT;
use terrive_shared::{PROTOCOL_VERSION, TICK_RATE};
use terrive_store::{FileStore, MemoryStore, Store};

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
    let identity = match load_identity() {
        Ok(i) => i,
        Err(e) => {
            eprintln!("[server] 서버 신원 키를 준비할 수 없습니다: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "[server] 통신 암호화 켜짐 · 서버 키 지문 {}",
        fingerprint(&identity.public_key())
    );
    let mut server = game::Server::new(SecureServer::new(endpoint, identity), store);
    server.spawn_residents();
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

/// 서버 신원 키를 파일에서 읽거나, 없으면 만들어 저장한다
fn load_identity() -> std::io::Result<ServerIdentity> {
    let path = arg("--key").unwrap_or_else(|| "terrive_server.key".into());
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let seed = from_hex(text.trim())
                .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
                .ok_or_else(|| std::io::Error::other(format!("{path} 파일이 손상되었습니다")))?;
            println!("[server] 서버 신원 키: {path}");
            Ok(ServerIdentity::from_seed(seed))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let identity = ServerIdentity::generate()?;
            write_secret(&path, &to_hex(&identity.seed()))?;
            println!("[server] 새 서버 신원 키를 만들었습니다: {path} (잃어버리지 마세요)");
            Ok(identity)
        }
        Err(e) => Err(e),
    }
}

/// 비밀 파일 쓰기: macOS·리눅스에서는 주인만 읽을 수 있게 (0600) 만든다
fn write_secret(path: &str, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}

fn open_store() -> Result<Box<dyn Store>, String> {
    let url = arg("--db").or_else(|| std::env::var("TERRIVE_DATABASE_URL").ok());
    match url {
        None => match arg("--save") {
            Some(path) => FileStore::open(path)
                .map(|s| Box::new(s) as Box<dyn Store>)
                .map_err(|e| e.to_string()),
            None => {
                println!("[server] 저장 설정 없음: 메모리에만 저장합니다 (--save 또는 --db)");
                Ok(Box::new(MemoryStore::new()))
            }
        },
        #[cfg(feature = "postgres")]
        Some(url) => terrive_store::PostgresStore::connect(&url)
            .map(|s| Box::new(s) as Box<dyn Store>)
            .map_err(|e| e.to_string()),
        #[cfg(not(feature = "postgres"))]
        Some(_) => Err("이 서버는 PostgreSQL 기능 없이 빌드되었습니다".into()),
    }
}
