//! 이 기기의 계정 열쇠(토큰). 처음 실행할 때 무작위로 만들어 파일로 보관한다.
//! 서버는 토큰의 해시로 계정을 찾으므로, 같은 파일이 있으면 어디서든 같은 캐릭터로 접속한다.
//!
//! --profile 이름으로 여러 계정을 쓸 수 있다 (한 PC에서 클라이언트 두 개로 시험할 때).

use std::path::PathBuf;

use terrive_core::sha256::{from_hex, to_hex};
use terrive_shared::protocol::TOKEN_LEN;

pub fn load_or_create(profile: &str) -> std::io::Result<[u8; TOKEN_LEN]> {
    let path = token_path(profile)?;
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Some(bytes) = from_hex(&text) {
            if let Ok(token) = <[u8; TOKEN_LEN]>::try_from(bytes.as_slice()) {
                return Ok(token);
            }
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
    let base = terrive_platform::os::data_dir()
        .ok_or_else(|| std::io::Error::other("사용자 데이터 폴더를 찾을 수 없음"))?;
    Ok(base.join("profiles").join(safe).join("account.token"))
}
