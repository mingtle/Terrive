//! PostgreSQL 저장소.
//!
//! 접속 주소 예: postgres://terrive:비밀번호@localhost/terrive
//! 처음 연결할 때 필요한 표를 만든다(마이그레이션). 이미 적용된 단계는 건너뛴다.

use postgres::{Client, NoTls};
use terrive_math::Vec3;

use crate::{
    Account, CharacterRecord, DecorRecord, GardenRecord, RaceRecord, Result, Store, TokenHash,
    WalletRecord, WorkDayRecord, WorldRecord,
};

/// 순서대로 한 번씩 적용되는 스키마 변경. 이미 배포된 항목은 고치지 말고 뒤에 추가한다.
const MIGRATIONS: &[&str] = &[
    // 1: 계정, 캐릭터, 월드 상태
    "CREATE TABLE accounts (
        id          BIGSERIAL PRIMARY KEY,
        token_hash  BYTEA NOT NULL UNIQUE,
        name        TEXT NOT NULL DEFAULT '',
        created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
        last_login  TIMESTAMPTZ NOT NULL DEFAULT now()
    );
    CREATE TABLE characters (
        account_id  BIGINT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
        x           REAL NOT NULL,
        y           REAL NOT NULL,
        z           REAL NOT NULL,
        yaw         REAL NOT NULL,
        look        SMALLINT NOT NULL,
        updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
    );
    CREATE TABLE world_state (
        id           INT PRIMARY KEY CHECK (id = 1),
        day          BIGINT NOT NULL,
        time_of_day  DOUBLE PRECISION NOT NULL
    );",
    // 2: 캐릭터가 있던 구역 (건물 실내 등)
    "ALTER TABLE characters ADD COLUMN zone INT NOT NULL DEFAULT 0;",
    // 3: 지갑과 가방
    "CREATE TABLE wallets (
        account_id  BIGINT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
        coins       BIGINT NOT NULL CHECK (coins >= 0),
        updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
    );
    CREATE TABLE inventory_items (
        account_id  BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
        item        INT NOT NULL,
        count       INT NOT NULL CHECK (count > 0),
        PRIMARY KEY (account_id, item)
    );",
    // 4: 하루 근무 기록 (출근·퇴근 시각은 자정부터 분)
    "CREATE TABLE work_days (
        account_id      BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
        day             BIGINT NOT NULL,
        clock_in        INT,
        clock_out       INT,
        worked_seconds  INT NOT NULL DEFAULT 0,
        earned          BIGINT NOT NULL DEFAULT 0,
        PRIMARY KEY (account_id, day)
    );",
    // 5: 집에 놓인 가구 (집 안 좌표)
    "CREATE TABLE home_decor (
        account_id  BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
        piece_id    INT NOT NULL,
        item        INT NOT NULL,
        x           REAL NOT NULL,
        z           REAL NOT NULL,
        yaw         REAL NOT NULL,
        PRIMARY KEY (account_id, piece_id)
    );",
    // 6: 집 화분 (빈 화분은 줄이 없다)
    "CREATE TABLE garden_plots (
        account_id  BIGINT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
        slot        SMALLINT NOT NULL,
        seed        INT NOT NULL,
        grown       BIGINT NOT NULL,
        wet_until   BIGINT NOT NULL,
        updated     BIGINT NOT NULL,
        PRIMARY KEY (account_id, slot)
    );",
    // 7: 달리기 가장 빠른 기록
    "ALTER TABLE accounts ADD COLUMN race_best_ms INT;
     CREATE INDEX accounts_race_best ON accounts (race_best_ms) WHERE race_best_ms IS NOT NULL;",
    // 8: 진행 기록 (외형, 안내, 친구, 부탁, 할 일, 도감, 방명록을 판 번호 붙은 묶음 하나로)
    "ALTER TABLE accounts ADD COLUMN profile BYTEA;",
];

pub struct PostgresStore {
    client: Client,
    url_for_log: String,
}

impl PostgresStore {
    pub fn connect(url: &str) -> Result<Self> {
        let mut client = Client::connect(url, NoTls)?;
        migrate(&mut client)?;
        Ok(Self {
            client,
            url_for_log: hide_password(url),
        })
    }
}

/// 마이그레이션 잠금 번호 (아무 고정값). 서버 여러 대가 동시에 켜져도 한 대씩 차례로 적용한다.
const MIGRATION_LOCK: i64 = 0x5452_5631;

fn migrate(client: &mut Client) -> Result<()> {
    client.execute("SELECT pg_advisory_lock($1)", &[&MIGRATION_LOCK])?;
    let result = apply_migrations(client);
    let unlock = client.execute("SELECT pg_advisory_unlock($1)", &[&MIGRATION_LOCK]);
    result?;
    unlock?;
    Ok(())
}

fn apply_migrations(client: &mut Client) -> Result<()> {
    client.batch_execute(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version     INT PRIMARY KEY,
            applied_at  TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )?;
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let version = i as i32 + 1;
        let done = client
            .query_opt(
                "SELECT 1 FROM schema_migrations WHERE version = $1",
                &[&version],
            )?
            .is_some();
        if done {
            continue;
        }
        let mut tx = client.transaction()?;
        tx.batch_execute(sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version) VALUES ($1)",
            &[&version],
        )?;
        tx.commit()?;
        println!("[store] 마이그레이션 {version} 적용");
    }
    Ok(())
}

/// 로그에 비밀번호가 찍히지 않게 가린다
fn hide_password(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return "postgres".into();
    };
    match rest.rsplit_once('@') {
        Some((user_info, host)) => {
            let user = user_info.split(':').next().unwrap_or("");
            format!("{scheme}://{user}:***@{host}")
        }
        None => format!("{scheme}://{rest}"),
    }
}

impl Store for PostgresStore {
    fn login(&mut self, token: &TokenHash, name: &str) -> Result<Account> {
        let row = self.client.query_one(
            "INSERT INTO accounts (token_hash, name) VALUES ($1, $2)
             ON CONFLICT (token_hash) DO UPDATE
               SET last_login = now(),
                   name = CASE WHEN $2 = '' OR accounts.profile IS NOT NULL
                               THEN accounts.name ELSE $2 END
             RETURNING id, name, race_best_ms, profile",
            &[&token.as_slice(), &name],
        )?;
        let id: i64 = row.get(0);
        let name: String = row.get(1);
        let race_best = row.get::<_, Option<i32>>(2).map(|ms| ms.max(0) as u32);
        let profile: Option<Vec<u8>> = row.get(3);
        let character = self
            .client
            .query_opt(
                "SELECT x, y, z, yaw, look, zone FROM characters WHERE account_id = $1",
                &[&id],
            )?
            .map(|r| CharacterRecord {
                position: Vec3::new(r.get(0), r.get(1), r.get(2)),
                yaw: r.get(3),
                look: r.get::<_, i16>(4).clamp(0, 255) as u8,
                zone: r.get::<_, i32>(5).clamp(0, u16::MAX as i32) as u16,
            });
        let wallet = match self
            .client
            .query_opt("SELECT coins FROM wallets WHERE account_id = $1", &[&id])?
        {
            None => None,
            Some(row) => {
                let items = self
                    .client
                    .query(
                        "SELECT item, count FROM inventory_items
                         WHERE account_id = $1 ORDER BY item",
                        &[&id],
                    )?
                    .iter()
                    .map(|r| {
                        (
                            r.get::<_, i32>(0).clamp(0, u16::MAX as i32) as u16,
                            r.get::<_, i32>(1).max(0) as u32,
                        )
                    })
                    .collect();
                Some(WalletRecord {
                    coins: row.get(0),
                    items,
                })
            }
        };
        let minute = |v: Option<i32>| v.map(|m| m.clamp(0, 24 * 60) as u16);
        let last_work_day = self
            .client
            .query_opt(
                "SELECT day, clock_in, clock_out, worked_seconds, earned FROM work_days
                 WHERE account_id = $1 ORDER BY day DESC LIMIT 1",
                &[&id],
            )?
            .map(|r| WorkDayRecord {
                day: r.get::<_, i64>(0).max(0) as u64,
                clock_in: minute(r.get(1)),
                clock_out: minute(r.get(2)),
                worked_seconds: r.get::<_, i32>(3).max(0) as u32,
                earned: r.get(4),
            });
        let home = self
            .client
            .query(
                "SELECT piece_id, item, x, z, yaw FROM home_decor
                 WHERE account_id = $1 ORDER BY piece_id",
                &[&id],
            )?
            .iter()
            .map(|r| DecorRecord {
                id: r.get::<_, i32>(0).max(0) as u32,
                item: r.get::<_, i32>(1).clamp(0, u16::MAX as i32) as u16,
                x: r.get(2),
                z: r.get(3),
                yaw: r.get(4),
            })
            .collect();
        let garden = self
            .client
            .query(
                "SELECT slot, seed, grown, wet_until, updated FROM garden_plots
                 WHERE account_id = $1 ORDER BY slot",
                &[&id],
            )?
            .iter()
            .map(|r| GardenRecord {
                slot: r.get::<_, i16>(0).clamp(0, u8::MAX as i16) as u8,
                seed: r.get::<_, i32>(1).clamp(0, u16::MAX as i32) as u16,
                grown: r.get::<_, i64>(2).max(0) as u64,
                wet_until: r.get::<_, i64>(3).max(0) as u64,
                updated: r.get::<_, i64>(4).max(0) as u64,
            })
            .collect();
        Ok(Account {
            id: id as u64,
            name,
            character,
            wallet,
            last_work_day,
            home,
            garden,
            race_best,
            profile,
        })
    }

    fn save_character(&mut self, account: u64, c: &CharacterRecord) -> Result<()> {
        self.client.execute(
            "INSERT INTO characters (account_id, x, y, z, yaw, look, zone)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (account_id) DO UPDATE
               SET x = $2, y = $3, z = $4, yaw = $5, look = $6, zone = $7, updated_at = now()",
            &[
                &(account as i64),
                &c.position.x,
                &c.position.y,
                &c.position.z,
                &c.yaw,
                &(c.look as i16),
                &(c.zone as i32),
            ],
        )?;
        Ok(())
    }

    fn save_wallet(&mut self, account: u64, w: &WalletRecord) -> Result<()> {
        let id = account as i64;
        let mut tx = self.client.transaction()?;
        tx.execute(
            "INSERT INTO wallets (account_id, coins) VALUES ($1, $2)
             ON CONFLICT (account_id) DO UPDATE SET coins = $2, updated_at = now()",
            &[&id, &w.coins.max(0)],
        )?;
        tx.execute("DELETE FROM inventory_items WHERE account_id = $1", &[&id])?;
        for (item, count) in w.items.iter().filter(|(_, n)| *n > 0) {
            tx.execute(
                "INSERT INTO inventory_items (account_id, item, count) VALUES ($1, $2, $3)",
                &[
                    &id,
                    &(*item as i32),
                    &(*count).min(i32::MAX as u32).cast_signed(),
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn save_race_best(&mut self, account: u64, ms: u32) -> Result<()> {
        let ms = ms.min(i32::MAX as u32) as i32;
        self.client.execute(
            "UPDATE accounts SET race_best_ms = LEAST(COALESCE(race_best_ms, $2), $2)
             WHERE id = $1",
            &[&(account as i64), &ms],
        )?;
        Ok(())
    }

    fn save_profile(&mut self, account: u64, name: &str, profile: &[u8]) -> Result<()> {
        self.client.execute(
            "UPDATE accounts SET name = $2, profile = $3 WHERE id = $1",
            &[&(account as i64), &name, &profile],
        )?;
        Ok(())
    }

    fn race_leaders(&mut self, limit: usize) -> Result<Vec<RaceRecord>> {
        Ok(self
            .client
            .query(
                "SELECT id, name, race_best_ms FROM accounts
                 WHERE race_best_ms IS NOT NULL ORDER BY race_best_ms, id LIMIT $1",
                &[&(limit.min(i64::MAX as usize) as i64)],
            )?
            .iter()
            .map(|r| RaceRecord {
                account: r.get::<_, i64>(0) as u64,
                name: r.get(1),
                ms: r.get::<_, i32>(2).max(0) as u32,
            })
            .collect())
    }

    fn save_garden(&mut self, account: u64, plots: &[GardenRecord]) -> Result<()> {
        let id = account as i64;
        let mut tx = self.client.transaction()?;
        tx.execute("DELETE FROM garden_plots WHERE account_id = $1", &[&id])?;
        for p in plots {
            tx.execute(
                "INSERT INTO garden_plots (account_id, slot, seed, grown, wet_until, updated)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                &[
                    &id,
                    &(p.slot as i16),
                    &(p.seed as i32),
                    &(p.grown.min(i64::MAX as u64) as i64),
                    &(p.wet_until.min(i64::MAX as u64) as i64),
                    &(p.updated.min(i64::MAX as u64) as i64),
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn save_home(&mut self, account: u64, pieces: &[DecorRecord]) -> Result<()> {
        let id = account as i64;
        let mut tx = self.client.transaction()?;
        tx.execute("DELETE FROM home_decor WHERE account_id = $1", &[&id])?;
        for p in pieces {
            tx.execute(
                "INSERT INTO home_decor (account_id, piece_id, item, x, z, yaw)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                &[
                    &id,
                    &(p.id.min(i32::MAX as u32) as i32),
                    &(p.item as i32),
                    &p.x,
                    &p.z,
                    &p.yaw,
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn save_work_day(&mut self, account: u64, w: &WorkDayRecord) -> Result<()> {
        self.client.execute(
            "INSERT INTO work_days (account_id, day, clock_in, clock_out, worked_seconds, earned)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (account_id, day) DO UPDATE
               SET clock_in = $3, clock_out = $4, worked_seconds = $5, earned = $6",
            &[
                &(account as i64),
                &(w.day as i64),
                &w.clock_in.map(i32::from),
                &w.clock_out.map(i32::from),
                &(w.worked_seconds.min(i32::MAX as u32) as i32),
                &w.earned,
            ],
        )?;
        Ok(())
    }

    fn load_world(&mut self) -> Result<Option<WorldRecord>> {
        Ok(self
            .client
            .query_opt("SELECT day, time_of_day FROM world_state WHERE id = 1", &[])?
            .map(|r| WorldRecord {
                day: r.get::<_, i64>(0).max(0) as u64,
                time_of_day: r.get(1),
            }))
    }

    fn save_world(&mut self, w: &WorldRecord) -> Result<()> {
        self.client.execute(
            "INSERT INTO world_state (id, day, time_of_day) VALUES (1, $1, $2)
             ON CONFLICT (id) DO UPDATE SET day = $1, time_of_day = $2",
            &[&(w.day as i64), &w.time_of_day],
        )?;
        Ok(())
    }

    fn describe(&self) -> String {
        format!("PostgreSQL ({})", self.url_for_log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TERRIVE_TEST_DATABASE_URL이 있을 때만 실제 데이터베이스로 검사한다 (CI의 PostgreSQL 작업).
    fn test_url() -> Option<String> {
        let url = std::env::var("TERRIVE_TEST_DATABASE_URL").ok();
        if url.is_none() {
            eprintln!("TERRIVE_TEST_DATABASE_URL 없음: PostgreSQL 검사를 건너뜀");
        }
        url
    }

    #[test]
    fn contract() {
        let Some(url) = test_url() else { return };
        let mut store = PostgresStore::connect(&url).unwrap();
        crate::check_store_contract(&mut store);
    }

    #[test]
    fn migrations_are_idempotent_and_safe_in_parallel() {
        let Some(url) = test_url() else { return };
        // 서버 여러 대가 동시에 켜지는 상황
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let url = url.clone();
                std::thread::spawn(move || {
                    PostgresStore::connect(&url)
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap().unwrap();
        }
        PostgresStore::connect(&url).unwrap();
    }

    #[test]
    fn password_is_hidden() {
        assert_eq!(
            hide_password("postgres://terrive:secret@db:5432/terrive"),
            "postgres://terrive:***@db:5432/terrive"
        );
        assert_eq!(hide_password("nonsense"), "postgres");
    }
}
