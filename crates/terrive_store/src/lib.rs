//! 영구 저장소: 계정, 캐릭터, 월드 상태.
//!
//! 게임 서버는 `Store` 트레이트만 알고, 실제 저장 방식(메모리, PostgreSQL)은 바꿔 끼울 수 있다.
//! 데이터베이스는 느릴 수 있으므로 `StoreWorker`가 별도 스레드에서 처리하고,
//! 게임 루프는 결과를 기다리지 않는다.

mod memory;
#[cfg(feature = "postgres")]
mod postgres_store;
mod worker;

use terrive_math::Vec3;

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
    /// `name`이 비어 있지 않으면 표시 이름을 바꾼다.
    fn login(&mut self, token: &TokenHash, name: &str) -> Result<Account>;
    fn save_character(&mut self, account: u64, character: &CharacterRecord) -> Result<()>;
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

    let w = WorldRecord {
        day: 3,
        time_of_day: 12345.5,
    };
    store.save_world(&w).unwrap();
    assert_eq!(store.load_world().unwrap(), Some(w));
}
