//! 운영체제 기능: 안전한 난수, 사용자 데이터 폴더.

use std::path::PathBuf;

/// 운영체제의 암호학적으로 안전한 난수로 채운다
pub fn random_bytes(buf: &mut [u8]) -> std::io::Result<()> {
    getrandom::fill(buf).map_err(|e| std::io::Error::other(e.to_string()))
}

/// 이 앱의 사용자 데이터 폴더
/// - Windows: %APPDATA%\Terrive
/// - macOS: ~/Library/Application Support/Terrive
/// - Linux 등: $XDG_DATA_HOME/terrive 또는 ~/.local/share/terrive
pub fn data_dir() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(target_os = "windows") {
        env("APPDATA").map(|p| p.join("Terrive"))
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|p| p.join("Library/Application Support/Terrive"))
    } else {
        env("XDG_DATA_HOME")
            .or_else(|| env("HOME").map(|p| p.join(".local/share")))
            .map(|p| p.join("terrive"))
    }
}
