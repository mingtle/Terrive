//! 게임 소리의 재료: 실제로 녹음한 소리(CC0, `assets/sounds`)와 음악에 까는 부드러운 화음 하나.
//!
//! 녹음은 `tools/sounds/fetch.py`가 자르고 크기를 맞췄다: 가장 큰 순간의 세기가 모두 같으니
//! 여기서는 풀기만 하고, 얼마나 크게 낼지는 `sounds.rs`가 정한다.

use terrive_audio::Sound;
use terrive_audio::recording::{decode, split};
use terrive_audio::synth::{finish, pack, render, seamless, sine};

use crate::music::Instrument;

/// 계속 도는 소리의 끝과 처음을 겹치는 시간 (초)
const OVERLAP: f32 = 2.0;

/// 녹음 표: `이름: 칸 수` (칸 수는 fetch.py와 같아야 한다). 0이면 계속 도는 소리
macro_rules! recordings {
    ($($name:ident: $slots:literal,)*) => {
        /// 풀어 둔 소리들. 칸마다 조금씩 다른 변주다
        pub struct Library {
            $(pub $name: Vec<Sound>,)*
            /// 음악에 길게 깔리는 화음 (가운데 도)
            pad: Sound,
        }

        static FILES: &[(&str, &[u8], usize)] = &[
            $((
                stringify!($name),
                include_bytes!(concat!("../../../assets/sounds/", stringify!($name), ".ogg")),
                $slots,
            ),)*
        ];

        impl Library {
            fn from_sets(sets: Vec<Vec<Sound>>, pad: Sound) -> Self {
                let mut sets = sets.into_iter();
                Self {
                    $($name: sets.next().unwrap_or_default(),)*
                    pad,
                }
            }
        }
    };
}

recordings! {
    // 발소리
    stone_walk: 7,
    stone_run: 8,
    wood_walk: 5,
    wood_run: 8,
    grass_walk: 8,
    grass_run: 8,
    sand_walk: 7,
    snow_walk: 7,
    wet_step: 8,
    land: 1,
    // 몸
    cloth: 4,
    clap: 8,
    // 물건
    door_open: 1,
    door_close: 1,
    shop_bell: 1,
    coins: 3,
    pick_up: 3,
    put_down: 3,
    crunch: 3,
    sip: 1,
    pour: 1,
    leaves: 2,
    paper: 2,
    wood_tap: 2,
    glass_tap: 1,
    ball: 4,
    // 물
    plop: 2,
    splash: 2,
    reel_in: 1,
    // 새
    tit: 1,
    blackbird: 2,
    titmouse: 1,
    songbird: 2,
    gull: 2,
    // 계속 도는 소리
    wind: 0,
    rain: 0,
    rain_window: 0,
    sea: 0,
    lapping: 0,
    night_insects: 0,
    cicadas: 0,
    birds: 0,
    crowd: 0,
    city: 0,
    typing: 0,
    hum: 0,
    clock: 0,
    // 악기 (이름의 수는 음 번호)
    piano_42: 1,
    piano_51: 1,
    piano_57: 1,
    piano_60: 1,
    piano_66: 1,
    piano_75: 1,
    piano_81: 1,
    piano_84: 1,
    glockenspiel: 1,
    hand_drum: 1,
}

/// 녹음한 글로켄슈필의 음 번호
const GLOCKENSPIEL: i32 = 96;

/// 압축하면서 옆 칸의 소리가 살짝 번져 든다: 칸의 양 끝을 짧게 줄여 툭 튀지 않게
fn trimmed(slot: &[f32]) -> Sound {
    const IN: f32 = 60.0;
    const OUT: f32 = 700.0;
    let n = slot.len();
    let faded: Vec<f32> = slot
        .iter()
        .enumerate()
        .map(|(i, v)| v * (i as f32 / IN).min((n - 1 - i) as f32 / OUT).min(1.0))
        .collect();
    pack(&faded)
}

fn load(name: &str, bytes: &[u8], slots: usize) -> Vec<Sound> {
    let samples = match decode(bytes) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[audio] {name} 녹음을 읽지 못했습니다: {e}");
            return vec![pack(&[0.0; 2])];
        }
    };
    if slots == 0 {
        vec![seamless(&samples, OVERLAP)]
    } else {
        split(&samples, slots).into_iter().map(trimmed).collect()
    }
}

/// 현악처럼 천천히 부풀었다 사라지는 화음
fn pad() -> Sound {
    const C4: f32 = 261.626;
    finish(
        render(4.6, |t| {
            let swell = (t / 0.9).min(1.0) * ((4.6 - t) / 1.6).clamp(0.0, 1.0);
            let warm = sine(t, C4) + 0.5 * sine(t, C4 * 1.004) + 0.3 * sine(t, C4 * 0.5);
            (warm + 0.12 * sine(t, C4 * 2.0)) * swell
        }),
        0.4,
    )
}

impl Library {
    /// 녹음을 모두 푼다 (여러 스레드로 나눠서)
    pub fn build() -> Self {
        let threads = std::thread::available_parallelism()
            .map_or(2, |n| n.get() / 2)
            .clamp(1, 6);
        // 긴 녹음이 한 스레드에 몰리지 않게 큰 것부터 돌아가며 맡는다
        let mut order: Vec<usize> = (0..FILES.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(FILES[*i].1.len()));
        let mut sets = vec![Vec::new(); FILES.len()];
        std::thread::scope(|scope| {
            let order = &order;
            let jobs: Vec<_> = (0..threads)
                .map(|t| {
                    scope.spawn(move || {
                        order
                            .iter()
                            .skip(t)
                            .step_by(threads)
                            .map(|&i| {
                                let (name, bytes, slots) = FILES[i];
                                (i, load(name, bytes, slots))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for (i, set) in jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()) {
                sets[i] = set;
            }
        });
        for set in &mut sets {
            if set.is_empty() {
                set.push(pack(&[0.0; 2]));
            }
        }
        Self::from_sets(sets, pad())
    }

    /// 이 음을 낼 소리와 빠르기. 피아노는 가장 가까운 음의 녹음을 조금만 당기거나 늦춘다
    pub fn note(&self, instrument: Instrument, key: i32) -> (&Sound, f32) {
        let piano = [
            (42, &self.piano_42),
            (51, &self.piano_51),
            (57, &self.piano_57),
            (60, &self.piano_60),
            (66, &self.piano_66),
            (75, &self.piano_75),
            (81, &self.piano_81),
            (84, &self.piano_84),
        ];
        match instrument {
            Instrument::Keys => {
                let (base, set) = piano
                    .into_iter()
                    .min_by_key(|(base, _)| (base - key).abs())
                    .unwrap_or(piano[3]);
                (&set[0], crate::music::pitch_of(key, base))
            }
            // 글로켄슈필은 적힌 음보다 한 옥타브 위에서 맑게 울린다
            Instrument::Bell => (
                &self.glockenspiel[0],
                crate::music::pitch_of(key + 12, GLOCKENSPIEL),
            ),
            Instrument::Pad => (&self.pad, crate::music::pitch_of(key, 60)),
            Instrument::Drum => (&self.hand_drum[0], 1.0),
            Instrument::Clap => (&self.clap[2], 1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use terrive_audio::RATE;

    fn secs(sound: &Sound) -> f32 {
        sound.len() as f32 / RATE as f32
    }

    fn loudest(s: &[i16], window: usize) -> f32 {
        s.chunks(window)
            .map(|c| {
                (c.iter().map(|v| (*v as f32 / 32768.0).powi(2)).sum::<f32>() / c.len() as f32)
                    .sqrt()
            })
            .fold(0.0, f32::max)
    }

    #[test]
    fn every_recording_is_clean() {
        let sets: Vec<(&str, usize, Vec<Sound>)> = FILES
            .iter()
            .map(|(name, bytes, slots)| (*name, *slots, load(name, bytes, *slots)))
            .collect();
        for (name, slots, set) in &sets {
            assert_eq!(set.len(), (*slots).max(1), "{name} 칸 수");
            for (i, s) in set.iter().enumerate() {
                assert!(secs(s) > 0.1, "{name} {i}: 너무 짧다");
                let looped = *slots == 0;
                // 크기를 맞춰 두었다: 너무 작거나 찢어지는 것이 없다
                let loud = loudest(s, if looped { RATE as usize } else { 2205 });
                let range = if looped { 0.015..0.13 } else { 0.03..0.45 };
                assert!(range.contains(&loud), "{name} {i}: 세기 {loud}");
                let clipped = s.iter().filter(|v| v.unsigned_abs() > 32_700).count();
                assert!(clipped < 20, "{name} {i}: 찢어진 표본 {clipped}");
                // 한쪽으로 치우치지 않는다 (스피커가 툭 튀는 소리)
                let mean = s.iter().map(|v| *v as f64).sum::<f64>() / s.len() as f64;
                assert!(mean.abs() < 330.0, "{name} {i}: 치우침 {mean}");
                if !looped {
                    assert!(s[0].abs() < 700, "{name} {i}: 툭 시작한다");
                    assert!(s[s.len() - 1].abs() < 700, "{name} {i}: 툭 끊긴다");
                }
            }
        }
    }

    #[test]
    fn feet_are_heard_when_they_touch() {
        // 발이 닿는 순간에 소리를 틀므로, 녹음도 처음부터 커야 박자가 맞는다
        for (name, bytes, slots) in FILES {
            if !(name.ends_with("_walk") || name.ends_with("_run") || *name == "land") {
                continue;
            }
            for (i, s) in load(name, bytes, *slots).iter().enumerate() {
                let start = loudest(&s[..RATE as usize * 13 / 100], 441);
                let all = loudest(s, 441);
                assert!(start > all * 0.85, "{name} {i}: {start} < {all}");
            }
        }
    }

    #[test]
    fn piano_notes_are_barely_stretched() {
        let l = Library::build();
        for key in 36..=96 {
            let (_, pitch) = l.note(Instrument::Keys, key);
            assert!((0.7..2.01).contains(&pitch), "{key}: {pitch}");
        }
        for key in 45..=84 {
            let (_, pitch) = l.note(Instrument::Keys, key);
            assert!((0.7..1.42).contains(&pitch), "{key}: {pitch}");
        }
    }
}
