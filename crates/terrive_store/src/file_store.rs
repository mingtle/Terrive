//! 파일 저장소: 설치할 것 없이 파일 하나에 저장한다. 혼자나 친구끼리 여는 작은 서버용.
//!
//! 내용은 메모리에 들고, 바뀔 때마다 그 변화를 파일 끝에 덧붙인다. 다시 켜면 처음부터 되풀이해
//! 읽는다. 기록마다 길이와 검사합이 있어, 쓰다가 꺼져 끝이 잘려도 그 앞까지는 온전하다.
//! 열 때와 파일이 많이 커졌을 때 지금 상태만 남겨 새로 쓴다 (이전 파일은 `.bak`).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use terrive_math::Vec3;

use crate::memory::Inner;
use crate::{
    Account, CharacterRecord, DecorRecord, GardenRecord, MemoryStore, RaceRecord, Result, Store,
    TokenHash, WalletRecord, WorkDayRecord, WorldRecord,
};

const MAGIC: &[u8; 8] = b"TRVSAVE1";
/// 정리한 뒤로 이만큼 더 쌓이면 다시 정리한다
const COMPACT_AFTER: u64 = 8 * 1024 * 1024;

/// 저장된 변화 하나
#[derive(Debug, Clone, PartialEq)]
enum Change {
    Login(TokenHash, String),
    Character(u64, CharacterRecord),
    Wallet(u64, WalletRecord),
    Garden(u64, Vec<GardenRecord>),
    Home(u64, Vec<DecorRecord>),
    WorkDay(u64, WorkDayRecord),
    RaceBest(u64, u32),
    Profile(u64, String, Vec<u8>),
    World(WorldRecord),
}

pub struct FileStore {
    state: MemoryStore,
    path: PathBuf,
    file: File,
    /// 정리한 뒤로 덧붙인 바이트
    grown: u64,
    /// 덧붙이다 실패해 파일 끝을 믿을 수 없다: 다음에는 통째로 새로 쓴다
    torn: bool,
    /// 같은 파일을 두 서버가 열지 못하게 쥐고 있는다
    _lock: File,
}

impl FileStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(beside(&path, "lock"))?;
        if lock.try_lock().is_err() {
            return Err(format!("{} 파일을 다른 서버가 쓰고 있습니다", path.display()).into());
        }
        let mut state = MemoryStore::new();
        // 정리하다 꺼졌으면 본래 파일이 없고 이전 파일만 있을 수 있다
        let from = if !path.exists() && beside(&path, "bak").exists() {
            beside(&path, "bak")
        } else {
            path.clone()
        };
        match std::fs::read(&from) {
            Ok(bytes) => {
                let (changes, lost) = read_all(&bytes)
                    .ok_or_else(|| format!("{} 파일은 저장 파일이 아닙니다", from.display()))?;
                for c in &changes {
                    apply(&mut state, c)?;
                }
                if lost > 0 {
                    // 읽지 못한 부분을 잃지 않게 그대로 남겨 둔다
                    let kept = beside(&path, "damaged");
                    std::fs::copy(&from, &kept)?;
                    eprintln!(
                        "[store] 저장 파일 끝 {lost}바이트를 읽지 못해 그 앞까지만 불러왔습니다 (원본: {})",
                        kept.display()
                    );
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let file = rewrite(&path, &state)?;
        Ok(Self {
            state,
            path,
            file,
            grown: 0,
            torn: false,
            _lock: lock,
        })
    }

    /// 메모리에 반영하고 파일 끝에 덧붙인다
    fn record(&mut self, change: Change) -> Result<()> {
        apply(&mut self.state, &change)?;
        self.append(&change)
    }

    fn append(&mut self, change: &Change) -> Result<()> {
        if self.torn || self.grown > COMPACT_AFTER {
            self.file = rewrite(&self.path, &self.state)?;
            self.grown = 0;
            self.torn = false;
            return Ok(()); // 새로 쓴 내용에 이번 변화가 들어 있다
        }
        let bytes = framed(change);
        let done = self
            .file
            .write_all(&bytes)
            .and_then(|()| self.file.sync_data());
        self.torn = done.is_err();
        done?;
        self.grown += bytes.len() as u64;
        Ok(())
    }
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(ending);
    name.into()
}

/// 지금 상태만 담은 파일로 바꾸고, 이어 쓸 수 있게 연다
fn rewrite(path: &Path, state: &MemoryStore) -> Result<File> {
    let mut bytes = MAGIC.to_vec();
    for c in snapshot(&state.inner()) {
        bytes.extend(framed(&c));
    }
    let fresh = beside(path, "tmp");
    let mut f = File::create(&fresh)?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    drop(f);
    if path.exists() {
        std::fs::rename(path, beside(path, "bak"))?;
    }
    std::fs::rename(&fresh, path)?;
    Ok(OpenOptions::new().append(true).open(path)?)
}

/// 이 상태를 처음부터 만드는 변화들. 계정 번호는 만든 차례이므로 그 차례로 적는다
fn snapshot(s: &Inner) -> Vec<Change> {
    let mut accounts: Vec<_> = s.accounts.iter().collect();
    accounts.sort_by_key(|(_, (id, _))| *id);
    let mut out = Vec::new();
    for (token, (id, name)) in accounts {
        let id = *id;
        out.push(Change::Login(*token, name.clone()));
        out.extend(s.characters.get(&id).map(|c| Change::Character(id, *c)));
        out.extend(s.wallets.get(&id).map(|w| Change::Wallet(id, w.clone())));
        out.extend(s.gardens.get(&id).map(|g| Change::Garden(id, g.clone())));
        out.extend(s.homes.get(&id).map(|h| Change::Home(id, h.clone())));
        out.extend(s.race_best.get(&id).map(|ms| Change::RaceBest(id, *ms)));
        out.extend(
            s.profiles
                .get(&id)
                .map(|p| Change::Profile(id, name.clone(), p.clone())),
        );
    }
    let mut days: Vec<_> = s.work_days.iter().collect();
    days.sort_by_key(|(k, _)| **k);
    out.extend(days.iter().map(|((id, _), w)| Change::WorkDay(*id, **w)));
    out.extend(s.world.map(Change::World));
    out
}

fn apply(s: &mut MemoryStore, c: &Change) -> Result<()> {
    match c {
        Change::Login(token, name) => s.login(token, name).map(|_| ()),
        Change::Character(id, c) => s.save_character(*id, c),
        Change::Wallet(id, w) => s.save_wallet(*id, w),
        Change::Garden(id, g) => s.save_garden(*id, g),
        Change::Home(id, h) => s.save_home(*id, h),
        Change::WorkDay(id, w) => s.save_work_day(*id, w),
        Change::RaceBest(id, ms) => s.save_race_best(*id, *ms),
        Change::Profile(id, name, p) => s.save_profile(*id, name, p),
        Change::World(w) => s.save_world(w),
    }
}

/// 길이, 검사합, 내용
fn framed(c: &Change) -> Vec<u8> {
    let body = encode(c);
    let mut out = (body.len() as u32).to_le_bytes().to_vec();
    out.extend(checksum(&body).to_le_bytes());
    out.extend(body);
    out
}

/// FNV-1a
fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811C_9DC5, |h, b| {
        (h ^ *b as u32).wrapping_mul(0x0100_0193)
    })
}

/// (읽은 변화들, 끝에서 읽지 못한 바이트 수). 저장 파일이 아니면 None
fn read_all(bytes: &[u8]) -> Option<(Vec<Change>, usize)> {
    let mut rest = bytes.strip_prefix(MAGIC)?;
    let mut out = Vec::new();
    while !rest.is_empty() {
        let one = || {
            let mut r = Reader(rest);
            let (len, sum) = (r.u32()? as usize, r.u32()?);
            let body = r.take(len)?;
            (checksum(body) == sum).then(|| Some((decode(body)?, 8 + len)))?
        };
        let Some((change, used)) = one() else {
            return Some((out, rest.len()));
        };
        out.push(change);
        rest = &rest[used..];
    }
    Some((out, 0))
}

fn encode(c: &Change) -> Vec<u8> {
    let mut w = Writer(Vec::new());
    match c {
        Change::Login(token, name) => {
            w.u8(1);
            w.0.extend(token);
            w.bytes(name.as_bytes());
        }
        Change::Character(id, c) => {
            w.u8(2);
            w.u64(*id);
            w.u16(c.zone);
            for v in [c.position.x, c.position.y, c.position.z, c.yaw] {
                w.f32(v);
            }
            w.u8(c.look);
        }
        Change::Wallet(id, wallet) => {
            w.u8(3);
            w.u64(*id);
            w.u64(wallet.coins as u64);
            w.u32(wallet.items.len() as u32);
            for (item, n) in &wallet.items {
                w.u16(*item);
                w.u32(*n);
            }
        }
        Change::Garden(id, plots) => {
            w.u8(4);
            w.u64(*id);
            w.u32(plots.len() as u32);
            for g in plots {
                w.u8(g.slot);
                w.u16(g.seed);
                for v in [g.grown, g.wet_until, g.updated] {
                    w.u64(v);
                }
            }
        }
        Change::Home(id, pieces) => {
            w.u8(5);
            w.u64(*id);
            w.u32(pieces.len() as u32);
            for d in pieces {
                w.u32(d.id);
                w.u16(d.item);
                for v in [d.x, d.z, d.yaw] {
                    w.f32(v);
                }
            }
        }
        Change::WorkDay(id, d) => {
            w.u8(6);
            w.u64(*id);
            w.u64(d.day);
            // 시각은 자정부터 분이라 이 값이 나올 수 없다
            for t in [d.clock_in, d.clock_out] {
                w.u16(t.unwrap_or(u16::MAX));
            }
            w.u32(d.worked_seconds);
            w.u64(d.earned as u64);
        }
        Change::RaceBest(id, ms) => {
            w.u8(7);
            w.u64(*id);
            w.u32(*ms);
        }
        Change::Profile(id, name, profile) => {
            w.u8(8);
            w.u64(*id);
            w.bytes(name.as_bytes());
            w.bytes(profile);
        }
        Change::World(v) => {
            w.u8(9);
            w.u64(v.day);
            w.u64(v.time_of_day.to_bits());
        }
    }
    w.0
}

fn decode(body: &[u8]) -> Option<Change> {
    let mut r = Reader(body);
    let change = match r.u8()? {
        1 => Change::Login(r.take(32)?.try_into().ok()?, r.text()?),
        2 => Change::Character(
            r.u64()?,
            CharacterRecord {
                zone: r.u16()?,
                position: Vec3::new(r.f32()?, r.f32()?, r.f32()?),
                yaw: r.f32()?,
                look: r.u8()?,
            },
        ),
        3 => Change::Wallet(
            r.u64()?,
            WalletRecord {
                coins: r.u64()? as i64,
                items: r.list(|r| Some((r.u16()?, r.u32()?)))?,
            },
        ),
        4 => {
            let plot = |r: &mut Reader| {
                Some(GardenRecord {
                    slot: r.u8()?,
                    seed: r.u16()?,
                    grown: r.u64()?,
                    wet_until: r.u64()?,
                    updated: r.u64()?,
                })
            };
            Change::Garden(r.u64()?, r.list(plot)?)
        }
        5 => {
            let piece = |r: &mut Reader| {
                Some(DecorRecord {
                    id: r.u32()?,
                    item: r.u16()?,
                    x: r.f32()?,
                    z: r.f32()?,
                    yaw: r.f32()?,
                })
            };
            Change::Home(r.u64()?, r.list(piece)?)
        }
        6 => {
            let id = r.u64()?;
            let day = r.u64()?;
            let mut time = || r.u16().map(|t| (t != u16::MAX).then_some(t));
            Change::WorkDay(
                id,
                WorkDayRecord {
                    day,
                    clock_in: time()?,
                    clock_out: time()?,
                    worked_seconds: r.u32()?,
                    earned: r.u64()? as i64,
                },
            )
        }
        7 => Change::RaceBest(r.u64()?, r.u32()?),
        8 => {
            let (id, name, n) = (r.u64()?, r.text()?, r.u32()?);
            Change::Profile(id, name, r.take(n as usize)?.to_vec())
        }
        9 => Change::World(WorldRecord {
            day: r.u64()?,
            time_of_day: f64::from_bits(r.u64()?),
        }),
        _ => return None,
    };
    r.0.is_empty().then_some(change)
}

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend(v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend(v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend(v.to_le_bytes());
    }
    fn bytes(&mut self, v: &[u8]) {
        self.u32(v.len() as u32);
        self.0.extend(v);
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }
    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }
    fn f32(&mut self) -> Option<f32> {
        self.array().map(f32::from_le_bytes)
    }
    fn text(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }
    fn list<T>(&mut self, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let n = self.u32()?;
        (0..n).map(|_| one(self)).collect()
    }
}

impl Store for FileStore {
    fn login(&mut self, token: &TokenHash, name: &str) -> Result<Account> {
        let before = self.state.inner().accounts.get(token).cloned();
        let account = self.state.login(token, name)?;
        // 새 계정이거나 이름이 바뀌었을 때만 적는다
        if before.is_none_or(|(_, old)| old != account.name) {
            self.append(&Change::Login(*token, account.name.clone()))?;
        }
        Ok(account)
    }

    fn save_character(&mut self, account: u64, character: &CharacterRecord) -> Result<()> {
        self.record(Change::Character(account, *character))
    }

    fn save_wallet(&mut self, account: u64, wallet: &WalletRecord) -> Result<()> {
        self.record(Change::Wallet(account, wallet.clone()))
    }

    fn save_garden(&mut self, account: u64, plots: &[GardenRecord]) -> Result<()> {
        self.record(Change::Garden(account, plots.to_vec()))
    }

    fn save_home(&mut self, account: u64, pieces: &[DecorRecord]) -> Result<()> {
        self.record(Change::Home(account, pieces.to_vec()))
    }

    fn save_work_day(&mut self, account: u64, work: &WorkDayRecord) -> Result<()> {
        self.record(Change::WorkDay(account, *work))
    }

    fn save_race_best(&mut self, account: u64, ms: u32) -> Result<()> {
        self.record(Change::RaceBest(account, ms))
    }

    fn save_profile(&mut self, account: u64, name: &str, profile: &[u8]) -> Result<()> {
        self.record(Change::Profile(account, name.into(), profile.to_vec()))
    }

    fn race_leaders(&mut self, limit: usize) -> Result<Vec<RaceRecord>> {
        self.state.race_leaders(limit)
    }

    fn load_world(&mut self) -> Result<Option<WorldRecord>> {
        self.state.load_world()
    }

    fn save_world(&mut self, world: &WorldRecord) -> Result<()> {
        self.record(Change::World(*world))
    }

    fn describe(&self) -> String {
        format!("파일 ({})", self.path.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 시험마다 빈 폴더 하나
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("terrive_store_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn file(&self) -> PathBuf {
            self.0.join("save.dat")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn contract() {
        let dir = Folder::new("contract");
        crate::check_store_contract(&mut FileStore::open(dir.file()).unwrap());
    }

    fn fill(s: &mut FileStore) -> [Account; 2] {
        let a = s.login(&[1; 32], "하나").unwrap().id;
        let b = s.login(&[2; 32], "둘").unwrap().id;
        let place = CharacterRecord {
            zone: 101,
            position: Vec3::new(1.0, 0.0, -2.5),
            yaw: 0.5,
            look: 3,
        };
        s.save_character(b, &place).unwrap();
        let wallet = WalletRecord {
            coins: 777,
            items: vec![(4, 2), (9, 1)],
        };
        s.save_wallet(a, &wallet).unwrap();
        s.save_profile(b, "둘째", &[7, 0, 9]).unwrap();
        s.save_race_best(a, 61_000).unwrap();
        let piece = DecorRecord {
            id: 5,
            item: 11,
            x: 0.5,
            z: 1.0,
            yaw: 1.5,
        };
        s.save_home(a, &[piece]).unwrap();
        let day = WorkDayRecord {
            day: 2,
            clock_in: Some(540),
            clock_out: None,
            worked_seconds: 60,
            earned: 5,
        };
        s.save_work_day(b, &day).unwrap();
        let world = WorldRecord {
            day: 4,
            time_of_day: 99.5,
        };
        s.save_world(&world).unwrap();
        [[1; 32], [2; 32]].map(|t| s.login(&t, "").unwrap())
    }

    /// 껐다 켜도 (정리를 여러 번 거쳐도) 그대로다. 열려 있는 파일은 또 열 수 없다
    #[test]
    fn everything_survives_a_restart() {
        let dir = Folder::new("restart");
        let mut s = FileStore::open(dir.file()).unwrap();
        let before = fill(&mut s);
        assert!(
            FileStore::open(dir.file()).is_err(),
            "두 서버가 함께 쓰지 못한다"
        );
        drop(s);
        for _ in 0..3 {
            let mut s = FileStore::open(dir.file()).unwrap();
            let after = [[1; 32], [2; 32]].map(|t| s.login(&t, "").unwrap());
            assert_eq!(after, before);
            assert_eq!(s.load_world().unwrap().unwrap().day, 4);
        }
    }

    /// 쓰다가 꺼져 끝이 잘려도 그 앞까지는 남고, 이어서 저장할 수 있다
    #[test]
    fn a_torn_end_loses_only_the_last_change() {
        let dir = Folder::new("torn");
        let mut s = FileStore::open(dir.file()).unwrap();
        fill(&mut s);
        let id = s.login(&[1; 32], "").unwrap().id;
        let coins = |n| WalletRecord {
            coins: n,
            items: vec![],
        };
        s.save_wallet(id, &coins(10)).unwrap();
        s.save_wallet(id, &coins(20)).unwrap();
        drop(s);
        let bytes = std::fs::read(dir.file()).unwrap();
        std::fs::write(dir.file(), &bytes[..bytes.len() - 3]).unwrap();
        let mut s = FileStore::open(dir.file()).unwrap();
        assert_eq!(s.login(&[1; 32], "").unwrap().wallet, Some(coins(10)));
        s.save_wallet(id, &coins(30)).unwrap();
        drop(s);
        let mut s = FileStore::open(dir.file()).unwrap();
        assert_eq!(s.login(&[1; 32], "").unwrap().wallet, Some(coins(30)));
    }

    /// 다른 파일을 저장 파일로 잘못 골라도 덮어쓰지 않는다
    #[test]
    fn refuses_a_file_that_is_not_a_save() {
        let dir = Folder::new("other");
        std::fs::write(dir.file(), "소중한 글").unwrap();
        assert!(FileStore::open(dir.file()).is_err());
        assert_eq!(std::fs::read_to_string(dir.file()).unwrap(), "소중한 글");
    }
}
