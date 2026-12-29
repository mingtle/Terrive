//! 영구 저장소: 계정, 캐릭터, 지갑·가방, 월드 상태.
//!
//! 게임 서버는 `Store` 트레이트만 알고, 실제 저장 방식(메모리, 파일, PostgreSQL)은 바꿔 끼울 수 있다.
//! 데이터베이스는 느릴 수 있으므로 `StoreWorker`가 별도 스레드에서 처리하고,
//! 게임 루프는 결과를 기다리지 않는다.

mod file_store;
mod memory;
#[cfg(feature = "postgres")]
mod postgres_store;
mod worker;

use terrive_math::Vec3;

pub use file_store::FileStore;
pub use memory::MemoryStore;
#[cfg(feature = "postgres")]
pub use postgres_store::PostgresStore;
pub use worker::{Job, LoginResult, StoreWorker};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// 계정 토큰의 SHA-256 해시. 토큰 원문은 저장하지 않는다.
pub type TokenHash = [u8; 32];

#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub id: u64,
    /// 표시 이름 (비어 있을 수 있다)
    pub name: String,
    /// 저장된 캐릭터. 새 계정이면 None.
    pub character: Option<CharacterRecord>,
    /// 저장된 지갑과 가방. 새 계정이면 None.
    pub wallet: Option<WalletRecord>,
    /// 가장 최근 근무 기록 (없으면 None)
    pub last_work_day: Option<WorkDayRecord>,
    /// 집에 놓은 가구
    pub home: Vec<DecorRecord>,
    /// 집 화분
    pub garden: Vec<GardenRecord>,
    /// 달리기 경주 가장 빠른 기록 (밀리초)
    pub race_best: Option<u32>,
    /// 진행 기록 (내용의 뜻은 terrive_shared::profile). 새 계정이면 None
    pub profile: Option<Vec<u8>>,
}

/// 순위표 한 줄
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceRecord {
    pub account: u64,
    pub name: String,
    pub ms: u32,
}

/// 화분 하나 (빈 화분은 저장하지 않는다)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GardenRecord {
    pub slot: u8,
    pub seed: u16,
    /// 자란 시간 (게임 분)
    pub grown: u64,
    /// 이 절대 게임 분까지 촉촉하다
    pub wet_until: u64,
    /// 마지막으로 자람을 계산한 절대 게임 분
    pub updated: u64,
}

/// 집에 놓인 가구 하나 (집 안 좌표)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecorRecord {
    pub id: u32,
    pub item: u16,
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
}

/// 하루 근무 기록
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorkDayRecord {
    pub day: u64,
    /// 출근·퇴근 시각 (자정부터 분)
    pub clock_in: Option<u16>,
    pub clock_out: Option<u16>,
    /// 일한 게임 시간 (초)
    pub worked_seconds: u32,
    pub earned: i64,
}

/// 돈과 물건. 물건 번호의 뜻은 게임(terrive_shared::items)이 정한다.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WalletRecord {
    pub coins: i64,
    /// (물건 번호, 개수)
    pub items: Vec<(u16, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterRecord {
    /// 있던 구역 (바깥 0, 건물 실내 등)
    pub zone: u16,
    pub position: Vec3,
    pub yaw: f32,
    pub look: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldRecord {
    pub day: u64,
    pub time_of_day: f64,
}

pub trait Store: Send {
    /// 토큰 해시에 해당하는 계정을 불러오고, 없으면 새로 만든다.
    /// `name`이 비어 있지 않으면 표시 이름을 바꾼다. 진행 기록이 생긴 뒤에는
    /// 게임 안에서 정한 이름(`save_profile`)만 쓰고 여기서 받은 이름은 무시한다.
    fn login(&mut self, token: &TokenHash, name: &str) -> Result<Account>;
    fn save_character(&mut self, account: u64, character: &CharacterRecord) -> Result<()>;
    /// 지갑과 가방 전체를 한 번에 (원자적으로) 바꾼다
    fn save_wallet(&mut self, account: u64, wallet: &WalletRecord) -> Result<()>;
    /// 집 화분 전체를 한 번에 (원자적으로) 바꾼다
    fn save_garden(&mut self, account: u64, plots: &[GardenRecord]) -> Result<()>;
    /// 집에 놓인 가구 전체를 한 번에 (원자적으로) 바꾼다
    fn save_home(&mut self, account: u64, pieces: &[DecorRecord]) -> Result<()>;
    /// 그날의 근무 기록을 저장한다 (같은 날이면 덮어쓴다)
    fn save_work_day(&mut self, account: u64, work: &WorkDayRecord) -> Result<()>;
    /// 달리기 가장 빠른 기록을 바꾼다 (더 빠를 때만)
    fn save_race_best(&mut self, account: u64, ms: u32) -> Result<()>;
    /// 이름과 진행 기록을 함께 바꾼다
    fn save_profile(&mut self, account: u64, name: &str, profile: &[u8]) -> Result<()>;
    /// 달리기 기록이 빠른 순으로 `limit`명
    fn race_leaders(&mut self, limit: usize) -> Result<Vec<RaceRecord>>;
    fn load_world(&mut self) -> Result<Option<WorldRecord>>;
    fn save_world(&mut self, world: &WorldRecord) -> Result<()>;
    /// 로그에 보여줄 이름
    fn describe(&self) -> String;
}

/// 어느 저장소 구현에도 똑같이 통해야 하는 검사. 구현마다 테스트에서 부른다.
#[cfg(test)]
pub(crate) fn check_store_contract(store: &mut dyn Store) {
    // 테스트끼리 겹치지 않도록 매번 다른 토큰
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let mut token = [0u8; 32];
    token[..16].copy_from_slice(&seed.to_le_bytes());
    token[16] = 0xAB;

    let a = store.login(&token, "").unwrap();
    assert!(a.character.is_none(), "새 계정은 캐릭터가 없다");
    assert_eq!(a.name, "");

    let again = store.login(&token, "민트").unwrap();
    assert_eq!(again.id, a.id, "같은 토큰이면 같은 계정");
    assert_eq!(again.name, "민트");
    assert_eq!(
        store.login(&token, "").unwrap().name,
        "민트",
        "빈 이름은 무시"
    );

    let mut other = token;
    other[31] = 1;
    assert_ne!(store.login(&other, "").unwrap().id, a.id);

    let c = CharacterRecord {
        zone: 1,
        position: Vec3::new(1.5, 0.0, -3.25),
        yaw: 0.75,
        look: 5,
    };
    store.save_character(a.id, &c).unwrap();
    assert_eq!(store.login(&token, "").unwrap().character, Some(c));
    let moved = CharacterRecord {
        position: Vec3::new(9.0, 0.0, 9.0),
        ..c
    };
    store.save_character(a.id, &moved).unwrap();
    assert_eq!(store.login(&token, "").unwrap().character, Some(moved));

    assert_eq!(
        store.login(&token, "").unwrap().wallet,
        None,
        "새 계정은 지갑이 없다"
    );
    let wallet = WalletRecord {
        coins: 1234,
        items: vec![(1, 3), (4, 1)],
    };
    store.save_wallet(a.id, &wallet).unwrap();
    let mut loaded = store.login(&token, "").unwrap().wallet.unwrap();
    loaded.items.sort();
    assert_eq!(loaded, wallet);
    let spent = WalletRecord {
        coins: 0,
        items: vec![(4, 2)],
    };
    store.save_wallet(a.id, &spent).unwrap();
    assert_eq!(
        store.login(&token, "").unwrap().wallet,
        Some(spent),
        "없어진 물건은 지워진다"
    );
    assert_eq!(
        store.login(&other, "").unwrap().wallet,
        None,
        "다른 계정과 섞이지 않는다"
    );

    assert_eq!(store.login(&token, "").unwrap().last_work_day, None);
    let monday = WorkDayRecord {
        day: 7,
        clock_in: Some(530),
        clock_out: None,
        worked_seconds: 600,
        earned: 10,
    };
    store.save_work_day(a.id, &monday).unwrap();
    let later = WorkDayRecord {
        clock_out: Some(1090),
        worked_seconds: 3600,
        earned: 60,
        ..monday
    };
    store.save_work_day(a.id, &later).unwrap();
    assert_eq!(store.login(&token, "").unwrap().last_work_day, Some(later));
    let tuesday = WorkDayRecord {
        day: 8,
        ..Default::default()
    };
    store.save_work_day(a.id, &tuesday).unwrap();
    assert_eq!(
        store.login(&token, "").unwrap().last_work_day,
        Some(tuesday),
        "가장 최근 날"
    );

    assert!(store.login(&token, "").unwrap().home.is_empty());
    let sofa = DecorRecord {
        id: 1,
        item: 11,
        x: 1.25,
        z: -2.5,
        yaw: 1.5,
    };
    let lamp = DecorRecord {
        id: 2,
        item: 9,
        x: -3.0,
        z: 0.5,
        yaw: 0.0,
    };
    store.save_home(a.id, &[sofa, lamp]).unwrap();
    let mut home = store.login(&token, "").unwrap().home;
    home.sort_by_key(|d| d.id);
    assert_eq!(home, vec![sofa, lamp]);
    store.save_home(a.id, &[lamp]).unwrap();
    assert_eq!(
        store.login(&token, "").unwrap().home,
        vec![lamp],
        "치운 가구는 지워진다"
    );
    assert!(store.login(&other, "").unwrap().home.is_empty());

    assert!(store.login(&token, "").unwrap().garden.is_empty());
    let tomato = GardenRecord {
        slot: 1,
        seed: 31,
        grown: 90,
        wet_until: 5000,
        updated: 4800,
    };
    store.save_garden(a.id, &[tomato]).unwrap();
    assert_eq!(store.login(&token, "").unwrap().garden, vec![tomato]);
    store.save_garden(a.id, &[]).unwrap();
    assert!(
        store.login(&token, "").unwrap().garden.is_empty(),
        "거둔 화분은 비워진다"
    );

    assert_eq!(store.login(&token, "").unwrap().race_best, None);
    store.save_race_best(a.id, 70_000).unwrap();
    store.save_race_best(a.id, 90_000).unwrap();
    assert_eq!(
        store.login(&token, "").unwrap().race_best,
        Some(70_000),
        "느린 기록은 무시"
    );
    let leaders = store.race_leaders(100).unwrap();
    assert!(leaders.windows(2).all(|w| w[0].ms <= w[1].ms), "빠른 순");
    assert!(
        leaders
            .iter()
            .any(|r| r.account == a.id && r.ms == 70_000 && r.name == "민트")
    );

    assert_eq!(store.login(&token, "").unwrap().profile, None);
    store.save_profile(a.id, "새 이름", &[1, 0, 255]).unwrap();
    // 진행 기록이 생긴 뒤에는 접속할 때 받은 이름이 덮지 않는다
    let named = store.login(&token, "다른 이름").unwrap();
    assert_eq!(named.name, "새 이름");
    assert_eq!(named.profile, Some(vec![1, 0, 255]));
    assert_eq!(store.login(&other, "").unwrap().profile, None);

    let w = WorldRecord {
        day: 3,
        time_of_day: 12345.5,
    };
    store.save_world(&w).unwrap();
    assert_eq!(store.load_world().unwrap(), Some(w));
}
