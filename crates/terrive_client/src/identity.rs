//! 이 기기의 계정 열쇠(토큰). 처음 실행할 때 무작위로 만들어 파일로 보관한다.
//! 서버는 토큰의 해시로 계정을 찾으므로, 같은 파일이 있으면 어디서든 같은 캐릭터로 접속한다.
//!
//! --profile 이름으로 여러 계정을 쓸 수 있다 (한 PC에서 클라이언트 두 개로 시험할 때).

use std::path::PathBuf;

use terrive_core::sha256::{from_hex, to_hex};
use terrive_shared::avatar::Avatar;
use terrive_shared::protocol::TOKEN_LEN;

pub fn load_or_create(profile: &str) -> std::io::Result<[u8; TOKEN_LEN]> {
    let path = token_path(profile)?;
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Some(bytes) = from_hex(&text)
            && let Ok(token) = <[u8; TOKEN_LEN]>::try_from(bytes.as_slice())
        {
            return Ok(token);
        }
        eprintln!(
            "[계정] 토큰 파일이 손상되어 새로 만듭니다: {}",
            path.display()
        );
    }
    let mut token = [0u8; TOKEN_LEN];
    terrive_platform::os::random_bytes(&mut token)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, to_hex(&token))?;
    println!("[계정] 새 계정 토큰 생성: {}", path.display());
    Ok(token)
}

/// 캐릭터 고르기 화면에 보여 줄 마지막 모습 (진짜 기록은 서버에 있다)
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card {
    pub name: String,
    pub look: Avatar,
    pub coins: i64,
    /// 마을에서 지낸 날 (0이면 아직 접속한 적 없음)
    pub day: u64,
    /// 마지막으로 논 때 (유닉스 초)
    pub played: u64,
}

impl Card {
    fn to_text(&self) -> String {
        format!(
            "name={}\nfigure={}\ncoins={}\nday={}\nplayed={}\n",
            self.name,
            self.look
                .bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            self.coins,
            self.day,
            self.played
        )
    }

    fn from_text(text: &str) -> Option<Self> {
        let mut c = Card::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k {
                "name" => {
                    c.name = terrive_shared::protocol::clean_text(
                        v,
                        terrive_shared::protocol::MAX_NAME_CHARS,
                    )
                }
                // 예전 카드
                "look" => c.look = Avatar::from_packed(u128::from_str_radix(v, 16).ok()?),
                "figure" => {
                    let byte = |i| u8::from_str_radix(v.get(i..i + 2)?, 16).ok();
                    let bytes: Option<Vec<u8>> = (0..v.len()).step_by(2).map(byte).collect();
                    c.look = Avatar::from_bytes(&bytes?);
                }
                "coins" => c.coins = v.parse().ok()?,
                "day" => c.day = v.parse().ok()?,
                "played" => c.played = v.parse().ok()?,
                _ => {}
            }
        }
        (!c.name.is_empty()).then_some(c)
    }
}

/// 이 PC의 캐릭터 하나
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub profile: String,
    /// 아직 접속해 본 적 없는 옛 계정이면 없다
    pub card: Option<Card>,
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// 한국 시간으로 며칠째인지
pub fn day_of(unix: u64) -> u64 {
    (unix + 9 * 3600) / 86_400
}

fn profiles_dir() -> std::io::Result<PathBuf> {
    let base = terrive_platform::os::data_dir()
        .ok_or_else(|| std::io::Error::other("사용자 데이터 폴더를 찾을 수 없음"))?;
    Ok(base.join("profiles"))
}

/// 이 PC의 캐릭터들 (마지막으로 논 순서)
pub fn characters() -> Vec<Slot> {
    let Ok(entries) = profiles_dir().and_then(std::fs::read_dir) else {
        return Vec::new();
    };
    let mut slots: Vec<Slot> = entries
        .flatten()
        .filter(|e| e.path().join("account.token").is_file())
        .filter_map(|e| {
            let profile = e.file_name().into_string().ok()?;
            Some(Slot {
                card: load_card(&profile),
                profile,
            })
        })
        .collect();
    slots.sort_by_key(|s| std::cmp::Reverse(s.card.as_ref().map_or(0, |c| c.played)));
    slots.truncate(crate::title::MAX_CHARACTERS);
    slots
}

pub fn load_card(profile: &str) -> Option<Card> {
    let path = token_path(profile).ok()?.with_file_name("card.txt");
    Card::from_text(&std::fs::read_to_string(path).ok()?)
}

pub fn save_card(profile: &str, card: &Card) -> std::io::Result<()> {
    let path = token_path(profile)?.with_file_name("card.txt");
    std::fs::write(path, card.to_text())
}

/// 새 캐릭터: 새 계정 열쇠를 만들고 고른 이름과 모습을 적어 둔다. 프로필 이름을 돌려준다
pub fn create(card: &Card) -> std::io::Result<String> {
    let mut id = [0u8; 6];
    terrive_platform::os::random_bytes(&mut id)?;
    let profile = format!("char-{}", to_hex(&id));
    load_or_create(&profile)?;
    save_card(&profile, card)?;
    Ok(profile)
}

/// 캐릭터를 목록에서 뺀다. 열쇠를 없애면 되찾을 수 없으므로 지우지 않고 옆 폴더로 옮긴다
pub fn retire(profile: &str) -> std::io::Result<()> {
    let from = token_path(profile)?;
    let from = from
        .parent()
        .ok_or_else(|| std::io::Error::other("폴더 없음"))?;
    let bin = profiles_dir()?.with_file_name("profiles_removed");
    std::fs::create_dir_all(&bin)?;
    std::fs::rename(from, bin.join(format!("{profile}-{}", now())))
}

fn token_path(profile: &str) -> std::io::Result<PathBuf> {
    // 폴더 이름으로 쓸 수 있는 글자만 남긴다
    let safe: String = profile
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    let safe = if safe.is_empty() {
        "default".into()
    } else {
        safe
    };
    Ok(profiles_dir()?.join(safe).join("account.token"))
}

/// 접속해 본 서버의 신원 키 목록 파일 (한 줄에 "서버주소 키(16진수)")
fn known_servers_path() -> Option<PathBuf> {
    Some(terrive_platform::os::data_dir()?.join("known_servers.txt"))
}

/// 이 서버에 전에 접속했을 때 기억해 둔 신원 키
pub fn known_server_key(server: &str) -> Option<[u8; 32]> {
    let text = std::fs::read_to_string(known_servers_path()?).ok()?;
    text.lines().find_map(|line| {
        let (addr, key) = line.split_once(' ')?;
        (addr == server)
            .then(|| from_hex(key.trim()))
            .flatten()
            .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
    })
}

/// 처음 접속한 서버의 신원 키를 기억한다 (다음부터 다른 키면 접속을 거부한다)
pub fn remember_server_key(server: &str, key: &[u8; 32]) -> std::io::Result<()> {
    let path = known_servers_path()
        .ok_or_else(|| std::io::Error::other("사용자 데이터 폴더를 찾을 수 없음"))?;
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("{server} {}\n", to_hex(key)));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_read_back_and_broken_ones_ignored() {
        let c = Card {
            name: "민트".into(),
            look: Avatar::from_seed(7),
            coins: 1234,
            day: 7,
            played: 1_800_000_000,
        };
        assert_eq!(Card::from_text(&c.to_text()), Some(c));
        assert_eq!(Card::from_text(""), None);
        assert_eq!(Card::from_text("name=민트\nlook=zz\n"), None);
        assert_eq!(Card::from_text("name=민트\nfigure=zz\n"), None);
        assert!(Card::from_text("name=민트\nlook=1f\n").is_some());
    }
}
