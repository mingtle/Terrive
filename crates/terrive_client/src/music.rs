//! 배경 음악: 때와 곳의 분위기에 맞춰 여덟 마디씩 그 자리에서 짓는다 (남의 곡은 쓰지 않는다).
//! 소리는 실제 피아노·글로켄슈필·북 녹음이다 (`recordings.rs`).
//!
//! 화음 진행 위에 다섯 음 음계(어떤 화음과도 부딪히지 않는다)로 가락을 얹는다.
//! 첫 네 마디의 가락을 뒤에서 조금 바꿔 되풀이해서 노래처럼 들리게 한다.

use terrive_core::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mood {
    Morning,
    Day,
    Evening,
    Night,
    /// 실내 (집, 사무실)
    Indoor,
    Festival,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instrument {
    /// 부드러운 건반
    Keys,
    /// 길게 깔리는 소리
    Pad,
    /// 작은 종 (높은 가락)
    Bell,
    /// 축제 북과 손뼉
    Drum,
    Clap,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    /// 마디 묶음의 시작에서 몇 초 뒤
    pub at: f32,
    pub instrument: Instrument,
    /// 가운데 도(60)를 기준으로 한 음 번호
    pub key: i32,
    pub gain: f32,
}

pub struct Phrase {
    pub notes: Vec<Note>,
    pub secs: f32,
}

/// `base`번 음의 녹음을 `key`번 음으로 바꾸는 빠르기
pub fn pitch_of(key: i32, base: i32) -> f32 {
    2f32.powf((key - base) as f32 / 12.0)
}

struct Style {
    bpm: f32,
    /// 으뜸음
    root: i32,
    /// 마디마다 화음: 음계에서 으뜸음까지의 반음, 단화음인지
    chords: [(i32, bool); 4],
    /// 여덟 칸 가운데 가락이 울릴 확률
    melody: f32,
    bell: bool,
    drums: bool,
}

fn style(mood: Mood, turn: u64) -> Style {
    // 때마다 화음 진행 둘을 번갈아 쓴다
    let pick = |a, b| if turn.is_multiple_of(2) { a } else { b };
    match mood {
        Mood::Morning => Style {
            bpm: 84.0,
            root: 62,
            chords: pick(
                [(0, false), (5, false), (9, true), (7, false)],
                [(0, false), (4, true), (5, false), (7, false)],
            ),
            melody: 0.42,
            bell: true,
            drums: false,
        },
        Mood::Day => Style {
            bpm: 92.0,
            root: 60,
            chords: pick(
                [(0, false), (9, true), (5, false), (7, false)],
                [(5, false), (7, false), (4, true), (9, true)],
            ),
            melody: 0.48,
            bell: false,
            drums: false,
        },
        Mood::Evening => Style {
            bpm: 72.0,
            root: 57,
            chords: pick(
                [(5, false), (4, true), (2, true), (0, false)],
                [(9, true), (5, false), (0, false), (7, false)],
            ),
            melody: 0.36,
            bell: false,
            drums: false,
        },
        Mood::Night => Style {
            bpm: 58.0,
            root: 55,
            chords: pick(
                [(9, true), (5, false), (2, true), (4, true)],
                [(0, false), (4, true), (9, true), (5, false)],
            ),
            melody: 0.24,
            bell: true,
            drums: false,
        },
        Mood::Indoor => Style {
            bpm: 76.0,
            root: 58,
            chords: pick(
                [(2, true), (7, false), (0, false), (9, true)],
                [(0, false), (2, true), (5, false), (7, false)],
            ),
            melody: 0.32,
            bell: false,
            drums: false,
        },
        Mood::Festival => Style {
            bpm: 116.0,
            root: 62,
            chords: pick(
                [(0, false), (5, false), (0, false), (7, false)],
                [(9, true), (5, false), (0, false), (7, false)],
            ),
            melody: 0.62,
            bell: true,
            drums: true,
        },
    }
}

const PENTATONIC: [i32; 5] = [0, 2, 4, 7, 9];
const BARS: usize = 8;

/// 음계의 몇 번째 음 (음수면 아래 옥타브)
fn scale(root: i32, step: i32) -> i32 {
    root + 12 * step.div_euclid(5) + PENTATONIC[step.rem_euclid(5) as usize]
}

/// 여덟 마디를 짓는다. `turn`: 몇 번째 묶음인지 (화음 진행이 바뀐다)
pub fn compose(mood: Mood, turn: u64, rng: &mut Rng) -> Phrase {
    let s = style(mood, turn);
    let beat = 60.0 / s.bpm;
    let bar = beat * 4.0;
    let mut notes = Vec::new();
    // 네 마디 가락: 칸(여덟째 음표)마다 음계 자리
    let mut motif = [None; 32];
    let mut step: i32 = rng.range(3.0, 7.0) as i32;
    for (i, slot) in motif.iter_mut().enumerate() {
        let strong = i % 4 == 0;
        // 마지막 마디 끝은 쉰다 (숨 쉴 자리)
        if i < 28 && rng.chance(if strong { s.melody + 0.25 } else { s.melody }) {
            step = (step + rng.range(-2.0, 3.0).floor() as i32).clamp(1, 10);
            *slot = Some(step);
        }
    }
    for b in 0..BARS {
        let start = b as f32 * bar;
        let (offset, minor) = s.chords[b % 4];
        let base = s.root + offset - if offset > 6 { 12 } else { 0 };
        let triad = [base, base + if minor { 3 } else { 4 }, base + 7];
        for key in triad {
            notes.push(Note {
                at: start,
                instrument: Instrument::Pad,
                key,
                gain: 0.16,
            });
        }
        notes.push(Note {
            at: start,
            instrument: Instrument::Keys,
            key: base - 12,
            gain: 0.34,
        });
        // 펼친 화음
        for (k, half) in [1, 2, 3, 5, 6, 7].into_iter().enumerate() {
            if s.drums || k % 2 == 1 || rng.chance(0.6) {
                notes.push(Note {
                    at: start + half as f32 * beat / 2.0,
                    instrument: Instrument::Keys,
                    key: triad[k % 3],
                    gain: rng.range(0.1, 0.17),
                });
            }
        }
        for i in 0..8 {
            let Some(mut step) = motif[(b % 4) * 8 + i] else {
                continue;
            };
            // 되풀이할 때는 조금 바꾼다
            if b >= 4 && rng.chance(0.25) {
                step += if rng.chance(0.5) { 1 } else { -1 };
            }
            let human = rng.range(0.0, 0.012);
            notes.push(Note {
                at: start + i as f32 * beat / 2.0 + human,
                instrument: if s.bell && b >= 4 {
                    Instrument::Bell
                } else {
                    Instrument::Keys
                },
                key: scale(s.root, step),
                gain: rng.range(0.24, 0.34),
            });
        }
        if s.drums {
            for (half, instrument, gain) in [
                (0, Instrument::Drum, 0.55),
                (2, Instrument::Clap, 0.28),
                (3, Instrument::Drum, 0.3),
                (4, Instrument::Drum, 0.5),
                (6, Instrument::Clap, 0.3),
            ] {
                notes.push(Note {
                    at: start + half as f32 * beat / 2.0,
                    instrument,
                    key: 60,
                    gain,
                });
            }
        }
    }
    notes.sort_by(|a, b| a.at.total_cmp(&b.at));
    Phrase {
        notes,
        secs: bar * BARS as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_makes_a_playable_phrase() {
        for mood in [
            Mood::Morning,
            Mood::Day,
            Mood::Evening,
            Mood::Night,
            Mood::Indoor,
            Mood::Festival,
        ] {
            for turn in 0..20 {
                let p = compose(mood, turn, &mut Rng::new(turn + 7));
                assert!(p.notes.len() > 40, "{mood:?}: {}", p.notes.len());
                assert!(p.notes.windows(2).all(|w| w[0].at <= w[1].at));
                for n in &p.notes {
                    assert!(n.at >= 0.0 && n.at < p.secs);
                    assert!((30..=96).contains(&n.key), "{mood:?} {}", n.key);
                }
            }
        }
    }
}
