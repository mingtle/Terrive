//! 메모리 저장소: 서버를 끄면 사라진다. 시험과 데이터베이스 없는 개발용.
//! 복제(clone)하면 같은 내용을 공유하므로, 서버를 "다시 켜는" 시험도 할 수 있다.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::{
    Account, CharacterRecord, DecorRecord, GardenRecord, RaceRecord, Result, Store, TokenHash,
    WalletRecord, WorkDayRecord, WorldRecord,
};

#[derive(Default)]
pub(crate) struct Inner {
    pub(crate) accounts: HashMap<TokenHash, (u64, String)>,
    pub(crate) characters: HashMap<u64, CharacterRecord>,
    pub(crate) wallets: HashMap<u64, WalletRecord>,
    pub(crate) work_days: HashMap<(u64, u64), WorkDayRecord>,
    pub(crate) homes: HashMap<u64, Vec<DecorRecord>>,
    pub(crate) gardens: HashMap<u64, Vec<GardenRecord>>,
    pub(crate) race_best: HashMap<u64, u32>,
    pub(crate) profiles: HashMap<u64, Vec<u8>>,
    pub(crate) world: Option<WorldRecord>,
    pub(crate) next_id: u64,
}

#[derive(Clone, Default)]
pub struct MemoryStore {
    inner: Arc<Mutex<Inner>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Store for MemoryStore {
    fn login(&mut self, token: &TokenHash, name: &str) -> Result<Account> {
        let mut inner = self.inner();
        let next = inner.next_id + 1;
        let named: Vec<u64> = inner.profiles.keys().copied().collect();
        let (id, stored_name) = {
            let entry = inner
                .accounts
                .entry(*token)
                .or_insert((next, String::new()));
            // 게임 안에서 정한 이름은 접속할 때 받은 이름이 덮지 않는다
            if !name.is_empty() && !named.contains(&entry.0) {
                entry.1 = name.to_string();
            }
            entry.clone()
        };
        if id == next {
            inner.next_id = next;
        }
        Ok(Account {
            id,
            name: stored_name,
            character: inner.characters.get(&id).copied(),
            wallet: inner.wallets.get(&id).cloned(),
            last_work_day: inner
                .work_days
                .iter()
                .filter(|((a, _), _)| *a == id)
                .max_by_key(|((_, day), _)| *day)
                .map(|(_, w)| *w),
            home: inner.homes.get(&id).cloned().unwrap_or_default(),
            garden: inner.gardens.get(&id).cloned().unwrap_or_default(),
            race_best: inner.race_best.get(&id).copied(),
            profile: inner.profiles.get(&id).cloned(),
        })
    }

    fn save_character(&mut self, account: u64, character: &CharacterRecord) -> Result<()> {
        self.inner().characters.insert(account, *character);
        Ok(())
    }

    fn save_wallet(&mut self, account: u64, wallet: &WalletRecord) -> Result<()> {
        self.inner().wallets.insert(account, wallet.clone());
        Ok(())
    }

    fn save_garden(&mut self, account: u64, plots: &[GardenRecord]) -> Result<()> {
        self.inner().gardens.insert(account, plots.to_vec());
        Ok(())
    }

    fn save_home(&mut self, account: u64, pieces: &[DecorRecord]) -> Result<()> {
        self.inner().homes.insert(account, pieces.to_vec());
        Ok(())
    }

    fn save_work_day(&mut self, account: u64, work: &WorkDayRecord) -> Result<()> {
        self.inner().work_days.insert((account, work.day), *work);
        Ok(())
    }

    fn save_race_best(&mut self, account: u64, ms: u32) -> Result<()> {
        let mut inner = self.inner();
        let best = inner.race_best.entry(account).or_insert(ms);
        *best = (*best).min(ms);
        Ok(())
    }

    fn save_profile(&mut self, account: u64, name: &str, profile: &[u8]) -> Result<()> {
        let mut inner = self.inner();
        if let Some(a) = inner.accounts.values_mut().find(|(id, _)| *id == account) {
            a.1 = name.to_string();
        }
        inner.profiles.insert(account, profile.to_vec());
        Ok(())
    }

    fn race_leaders(&mut self, limit: usize) -> Result<Vec<RaceRecord>> {
        let inner = self.inner();
        let mut out: Vec<RaceRecord> = inner
            .accounts
            .values()
            .filter_map(|(id, name)| {
                Some(RaceRecord {
                    account: *id,
                    name: name.clone(),
                    ms: *inner.race_best.get(id)?,
                })
            })
            .collect();
        out.sort_by_key(|r| (r.ms, r.account));
        out.truncate(limit);
        Ok(out)
    }

    fn load_world(&mut self) -> Result<Option<WorldRecord>> {
        Ok(self.inner().world)
    }

    fn save_world(&mut self, world: &WorldRecord) -> Result<()> {
        self.inner().world = Some(*world);
        Ok(())
    }

    fn describe(&self) -> String {
        "메모리 (서버를 끄면 사라짐)".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract() {
        crate::check_store_contract(&mut MemoryStore::new());
    }

    #[test]
    fn clones_share_data() {
        let mut a = MemoryStore::new();
        let mut b = a.clone();
        let acc = a.login(&[1; 32], "하나").unwrap();
        assert_eq!(b.login(&[1; 32], "").unwrap().id, acc.id);
    }
}
