//! 저장소 작업 스레드. 게임 루프는 작업을 넣고 바로 돌아가며, 결과는 나중에 `poll`로 꺼낸다.
//! 작업은 넣은 순서대로 처리된다 (저장 직후 로그인하면 저장된 내용이 보인다).

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use crate::{
    Account, CharacterRecord, DecorRecord, GardenRecord, Store, TokenHash, WalletRecord,
    WorkDayRecord, WorldRecord,
};

pub enum Job {
    Login {
        /// 결과를 맞춰 볼 번호 (서버가 정한다)
        ticket: u64,
        token: TokenHash,
        name: String,
    },
    SaveCharacter {
        account: u64,
        character: CharacterRecord,
    },
    SaveWallet {
        account: u64,
        wallet: WalletRecord,
    },
    SaveGarden {
        account: u64,
        plots: Vec<GardenRecord>,
    },
    SaveRaceBest {
        account: u64,
        ms: u32,
    },
    SaveProfile {
        account: u64,
        name: String,
        profile: Vec<u8>,
    },
    SaveHome {
        account: u64,
        pieces: Vec<DecorRecord>,
    },
    SaveWorkDay {
        account: u64,
        work: WorkDayRecord,
    },
    SaveWorld(WorldRecord),
}

pub struct LoginResult {
    pub ticket: u64,
    pub result: Result<Account, String>,
}

pub struct StoreWorker {
    jobs: Option<Sender<Job>>,
    results: Receiver<LoginResult>,
    thread: Option<JoinHandle<()>>,
}

impl StoreWorker {
    pub fn start(mut store: Box<dyn Store>) -> Self {
        let (job_tx, job_rx) = channel::<Job>();
        let (result_tx, result_rx) = channel();
        let thread = std::thread::Builder::new()
            .name("terrive-store".into())
            .spawn(move || {
                for job in job_rx {
                    match job {
                        Job::Login {
                            ticket,
                            token,
                            name,
                        } => {
                            let result = store.login(&token, &name).map_err(|e| e.to_string());
                            if let Err(e) = &result {
                                eprintln!("[store] 로그인 처리 실패: {e}");
                            }
                            let _ = result_tx.send(LoginResult { ticket, result });
                        }
                        Job::SaveCharacter { account, character } => {
                            if let Err(e) = store.save_character(account, &character) {
                                eprintln!("[store] 캐릭터 저장 실패 (계정 {account}): {e}");
                            }
                        }
                        Job::SaveWallet { account, wallet } => {
                            if let Err(e) = store.save_wallet(account, &wallet) {
                                eprintln!("[store] 지갑 저장 실패 (계정 {account}): {e}");
                            }
                        }
                        Job::SaveRaceBest { account, ms } => {
                            if let Err(e) = store.save_race_best(account, ms) {
                                eprintln!("[store] 달리기 기록 저장 실패 (계정 {account}): {e}");
                            }
                        }
                        Job::SaveProfile {
                            account,
                            name,
                            profile,
                        } => {
                            if let Err(e) = store.save_profile(account, &name, &profile) {
                                eprintln!("[store] 진행 기록 저장 실패 (계정 {account}): {e}");
                            }
                        }
                        Job::SaveGarden { account, plots } => {
                            if let Err(e) = store.save_garden(account, &plots) {
                                eprintln!("[store] 텃밭 저장 실패 (계정 {account}): {e}");
                            }
                        }
                        Job::SaveHome { account, pieces } => {
                            if let Err(e) = store.save_home(account, &pieces) {
                                eprintln!("[store] 집 저장 실패 (계정 {account}): {e}");
                            }
                        }
                        Job::SaveWorkDay { account, work } => {
                            if let Err(e) = store.save_work_day(account, &work) {
                                eprintln!("[store] 근무 기록 저장 실패 (계정 {account}): {e}");
                            }
                        }
                        Job::SaveWorld(w) => {
                            if let Err(e) = store.save_world(&w) {
                                eprintln!("[store] 월드 저장 실패: {e}");
                            }
                        }
                    }
                }
            })
            .expect("저장소 스레드를 시작할 수 없음");
        Self {
            jobs: Some(job_tx),
            results: result_rx,
            thread: Some(thread),
        }
    }

    pub fn submit(&self, job: Job) {
        if let Some(tx) = &self.jobs {
            let _ = tx.send(job);
        }
    }

    /// 끝난 로그인 결과 하나 (없으면 None)
    pub fn poll(&self) -> Option<LoginResult> {
        self.results.try_recv().ok()
    }
}

impl Drop for StoreWorker {
    /// 남은 저장 작업을 모두 끝낸 뒤 종료한다
    fn drop(&mut self) {
        self.jobs.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryStore;
    use terrive_math::Vec3;

    #[test]
    fn jobs_run_in_order_and_flush_on_drop() {
        let store = MemoryStore::new();
        let worker = StoreWorker::start(Box::new(store.clone()));
        worker.submit(Job::Login {
            ticket: 7,
            token: [3; 32],
            name: "셋".into(),
        });
        let r = loop {
            if let Some(r) = worker.poll() {
                break r;
            }
            std::thread::yield_now();
        };
        assert_eq!(r.ticket, 7);
        let id = r.result.unwrap().id;
        worker.submit(Job::SaveCharacter {
            account: id,
            character: CharacterRecord {
                zone: 0,
                position: Vec3::new(4.0, 0.0, 4.0),
                yaw: 0.0,
                look: 1,
            },
        });
        drop(worker); // 저장이 끝날 때까지 기다린다

        let mut store = store;
        let acc = store.login(&[3; 32], "").unwrap();
        assert_eq!(acc.character.unwrap().position, Vec3::new(4.0, 0.0, 4.0));
    }
}
