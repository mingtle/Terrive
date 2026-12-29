//! 소리 섞기: 한 번 나는 소리와 계속 도는 소리를 더해 좌우 두 줄로 낸다.
//! 장치 없이도 돌아가므로 시험할 수 있다.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use crate::RATE;

/// 만들어 둔 소리 (한 줄, RATE 빠르기). 복제해도 같은 내용을 가리킨다.
pub type Sound = Arc<[f32]>;

/// 소리 갈래: 설정에서 따로 키우고 줄인다
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    /// 발소리, 단추, 물건
    Effects,
    /// 바람, 새, 파도
    Ambience,
    Music,
}

/// 한 번 내는 소리
#[derive(Clone)]
pub struct Play {
    pub sound: Sound,
    pub bus: Bus,
    pub gain: f32,
    /// -1 왼쪽 ~ 1 오른쪽
    pub pan: f32,
    /// 빠르기 (2면 한 옥타브 위)
    pub pitch: f32,
    /// 이만큼 뒤에 (초). 음악을 프레임과 상관없이 고르게 낼 때 쓴다
    pub delay: f32,
}

pub enum Command {
    Play(Play),
    /// `slot`번 도는 소리를 정한다 (이미 돌고 있으면 크기·방향만 바뀐다)
    Loop {
        slot: usize,
        sound: Sound,
        bus: Bus,
        gain: f32,
        pan: f32,
    },
    /// 전체, 효과음, 자연, 음악 크기
    Volumes {
        master: f32,
        effects: f32,
        ambience: f32,
        music: f32,
    },
}

/// 한꺼번에 내는 한 번짜리 소리 수 (넘으면 가장 오래 난 것을 끊는다)
const MAX_VOICES: usize = 64;
/// 크기가 바뀔 때 툭 소리가 나지 않게 따라가는 시간 (초)
const GLIDE_SECS: f32 = 0.12;

struct Voice {
    play: Play,
    /// 표본 위치. 음수면 아직 기다리는 중
    at: f64,
}

struct Loop {
    sound: Sound,
    bus: Bus,
    gain: f32,
    pan: f32,
    now_gain: f32,
    now_pan: f32,
    at: f64,
}

pub struct Mixer {
    inbox: Receiver<Command>,
    /// 장치 표본 하나마다 소리 표본이 나아가는 양
    step: f64,
    glide: f32,
    voices: Vec<Voice>,
    loops: Vec<Option<Loop>>,
    /// [효과음, 자연, 음악] 목표 크기와 지금 크기
    volume: [f32; 3],
    now_volume: [f32; 3],
}

/// 소리의 `at` 위치 값 (표본 사이는 이어서)
fn sample(sound: &[f32], at: f64, wrap: bool) -> f32 {
    let i = at as usize;
    let f = (at - i as f64) as f32;
    let a = sound.get(i).copied().unwrap_or(0.0);
    let b = match sound.get(i + 1) {
        Some(b) => *b,
        None if wrap => sound[0],
        None => 0.0,
    };
    a + (b - a) * f
}

/// 좌우 크기 (가운데에서도 전체 세기가 같게)
fn pan_gains(pan: f32) -> [f32; 2] {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    [a.cos(), a.sin()]
}

/// 여러 소리가 겹쳐 너무 커지면 부드럽게 눌러 준다 (찢어지는 소리 방지)
fn soften(x: f32) -> f32 {
    const KNEE: f32 = 0.7;
    if x.abs() <= KNEE {
        x
    } else {
        let over = (x.abs() - KNEE) / (1.0 - KNEE);
        x.signum() * (KNEE + (1.0 - KNEE) * over.tanh())
    }
}

impl Mixer {
    pub fn new(device_rate: u32, inbox: Receiver<Command>) -> Self {
        let rate = device_rate.max(8_000);
        Self {
            inbox,
            step: RATE as f64 / rate as f64,
            glide: 1.0 - (-1.0 / (GLIDE_SECS * rate as f32)).exp(),
            voices: Vec::with_capacity(MAX_VOICES),
            loops: Vec::with_capacity(16),
            volume: [1.0; 3],
            now_volume: [0.0; 3],
        }
    }

    /// 밀린 명령을 모두 받는다
    pub fn receive(&mut self) {
        while let Ok(command) = self.inbox.try_recv() {
            self.apply(command);
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Play(play) => {
                if play.sound.is_empty() || play.gain <= 0.0 {
                    return;
                }
                if self.voices.len() == MAX_VOICES {
                    let oldest = (0..self.voices.len())
                        .max_by(|a, b| self.voices[*a].at.total_cmp(&self.voices[*b].at))
                        .unwrap_or(0);
                    self.voices.swap_remove(oldest);
                }
                let at = -(play.delay.max(0.0) as f64) * RATE as f64;
                self.voices.push(Voice { play, at });
            }
            Command::Loop {
                slot,
                sound,
                bus,
                gain,
                pan,
            } => {
                if sound.len() < 2 || slot >= 64 {
                    return;
                }
                if self.loops.len() <= slot {
                    self.loops.resize_with(slot + 1, || None);
                }
                match &mut self.loops[slot] {
                    Some(l) if Arc::ptr_eq(&l.sound, &sound) => {
                        l.gain = gain;
                        l.pan = pan;
                    }
                    empty => {
                        *empty = Some(Loop {
                            sound,
                            bus,
                            gain,
                            pan,
                            now_gain: 0.0,
                            now_pan: pan,
                            at: 0.0,
                        })
                    }
                }
            }
            Command::Volumes {
                master,
                effects,
                ambience,
                music,
            } => self.volume = [effects, ambience, music].map(|v| (v * master).clamp(0.0, 1.0)),
        }
    }

    /// 다음 표본 하나 (왼쪽, 오른쪽)
    pub fn next_frame(&mut self) -> [f32; 2] {
        for (now, want) in self.now_volume.iter_mut().zip(self.volume) {
            *now += (want - *now) * self.glide;
        }
        let mut out = [0.0f32; 2];
        for v in &mut self.voices {
            if v.at >= 0.0 {
                let g = v.play.gain * self.now_volume[v.play.bus as usize];
                let s = sample(&v.play.sound, v.at, false) * g;
                let [l, r] = pan_gains(v.play.pan);
                out[0] += s * l;
                out[1] += s * r;
                v.at += self.step * v.play.pitch.clamp(0.05, 8.0) as f64;
            } else {
                v.at = (v.at + self.step).min(0.0);
            }
        }
        self.voices.retain(|v| v.at < v.play.sound.len() as f64);
        for l in self.loops.iter_mut().flatten() {
            l.now_gain += (l.gain - l.now_gain) * self.glide * 0.25;
            l.now_pan += (l.pan - l.now_pan) * self.glide * 0.5;
            if l.now_gain > 1e-4 {
                let s = sample(&l.sound, l.at, true) * l.now_gain * self.now_volume[l.bus as usize];
                let [a, b] = pan_gains(l.now_pan);
                out[0] += s * a;
                out[1] += s * b;
            }
            l.at = (l.at + self.step) % l.sound.len() as f64;
        }
        out.map(soften)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn play(sound: &Sound) -> Play {
        Play {
            sound: sound.clone(),
            bus: Bus::Effects,
            gain: 1.0,
            pan: 0.0,
            pitch: 1.0,
            delay: 0.0,
        }
    }

    fn energy(m: &mut Mixer, frames: usize) -> [f32; 2] {
        let mut e = [0.0; 2];
        for _ in 0..frames {
            let f = m.next_frame();
            e[0] += f[0] * f[0];
            e[1] += f[1] * f[1];
        }
        e
    }

    #[test]
    fn delayed_sounds_start_later_and_end() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(RATE, rx);
        let tone: Sound = vec![0.5; 4800].into();
        tx.send(Command::Play(Play {
            delay: 0.1,
            ..play(&tone)
        }))
        .unwrap();
        m.receive();
        assert_eq!(energy(&mut m, 4700), [0.0; 2], "아직 조용해야 한다");
        assert!(energy(&mut m, 4800)[0] > 1.0);
        energy(&mut m, 400);
        assert!(m.voices.is_empty(), "다 낸 소리는 지운다");
    }

    #[test]
    fn pan_moves_sound_to_one_side() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(44_100, rx);
        let tone: Sound = vec![0.5; 9600].into();
        tx.send(Command::Play(Play {
            pan: 1.0,
            ..play(&tone)
        }))
        .unwrap();
        m.receive();
        let [l, r] = energy(&mut m, 4000);
        assert!(r > 1.0 && l < r * 0.01, "{l} {r}");
    }

    #[test]
    fn many_loud_sounds_never_clip_and_mute_works() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(RATE, rx);
        let tone: Sound = vec![1.0; 120_000].into();
        for _ in 0..200 {
            tx.send(Command::Play(play(&tone))).unwrap();
        }
        m.receive();
        assert_eq!(m.voices.len(), MAX_VOICES);
        for _ in 0..24_000 {
            assert!(m.next_frame().iter().all(|s| s.abs() <= 1.0));
        }
        tx.send(Command::Volumes {
            master: 0.0,
            effects: 1.0,
            ambience: 1.0,
            music: 1.0,
        })
        .unwrap();
        m.receive();
        for _ in 0..60_000 {
            m.next_frame();
        }
        assert!(!m.voices.is_empty(), "소리는 아직 나는 중이어야 한다");
        assert!(m.next_frame()[0].abs() < 0.01);
    }

    #[test]
    fn loops_keep_going_and_fade() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(RATE, rx);
        let hum: Sound = vec![0.3; 100].into();
        let set = |gain| Command::Loop {
            slot: 2,
            sound: hum.clone(),
            bus: Bus::Ambience,
            gain,
            pan: 0.0,
        };
        tx.send(set(1.0)).unwrap();
        m.receive();
        energy(&mut m, 96_000);
        assert!(m.next_frame()[0] > 0.1);
        tx.send(set(0.0)).unwrap();
        m.receive();
        energy(&mut m, 300_000);
        assert!(m.next_frame()[0].abs() < 1e-3);
    }
}
