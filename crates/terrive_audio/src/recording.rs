//! 녹음한 소리(Ogg Vorbis) 읽기.

use lewton::inside_ogg::OggStreamReader;

use crate::RATE;

/// 녹음을 풀어 한 줄(모노) 소리로. RATE 빠르기의 한 줄 녹음만 받는다 (tools/sounds/fetch.py가 그렇게 만든다)
pub fn decode(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let mut reader =
        OggStreamReader::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let head = (
        reader.ident_hdr.audio_channels,
        reader.ident_hdr.audio_sample_rate,
    );
    if head != (1, RATE) {
        return Err(format!("한 줄 {RATE}Hz 녹음이어야 하는데 {head:?}"));
    }
    let mut out = Vec::new();
    while let Some(packet) = reader
        .read_dec_packet_generic::<Vec<Vec<f32>>>()
        .map_err(|e| e.to_string())?
    {
        out.extend_from_slice(&packet[0]);
    }
    // 마지막 묶음은 남는 자리까지 채워져 있다: 파일에 적힌 진짜 길이까지만
    if let Some(len) = reader.get_last_absgp() {
        out.truncate(len as usize);
    }
    Ok(out)
}

/// 같은 길이의 칸 `slots`개로 이어 붙인 녹음을 나눈다
pub fn split(samples: &[f32], slots: usize) -> Vec<&[f32]> {
    samples
        .chunks_exact((samples.len() / slots).max(1))
        .take(slots)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_equal_and_broken_files_are_refused() {
        let s = vec![0.0; 1001];
        let parts = split(&s, 5);
        assert_eq!(parts.len(), 5);
        assert!(parts.iter().all(|p| p.len() == 200));
        assert!(decode(b"not a sound").is_err());
    }
}
