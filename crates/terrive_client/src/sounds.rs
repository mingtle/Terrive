//! 게임 소리: 소리 만들기(발소리·새·파도…)와, 세상을 살펴 알맞은 소리를 내는 시스템.
//!
//! 대부분은 상태가 바뀐 것을 보고 낸다 (걸음 박자, 코인, 찌, 창 열림). 화면에 흔적이 남지 않는 일만
//! `SoundQueue`에 적어 둔다. 스피커가 없으면 조용히 돌아간다.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::mpsc::{Receiver, channel};

use terrive_audio::synth::{Filter, Noise, decay, finish, render, seamless, sine};
use terrive_audio::{Audio, Bus, Command, Play, Sound};
use terrive_core::ecs::{Entity, World};
use terrive_core::{Rng, WorldClock};
use terrive_math::Vec3;
use terrive_shared::city::{self, District};
use terrive_shared::components::{InZone, Motion, Transform};
use terrive_shared::map::{OFFICE, OUTDOOR, SharedMap};
use terrive_shared::play::{self, POND_CENTER, POND_RADIUS};
use terrive_shared::protocol::FishState;
use terrive_shared::weather::weather_at;

use crate::actions::ActionState;
use crate::camera::OrbitCamera;
use crate::chat::ChatState;
use crate::components::{LocalPlayer, WalkAnim};
use crate::graphics::Setting;
use crate::music::{self, Instrument, Mood, Phrase};
use crate::net::WalletView;
use crate::windows::Windows;

/// 소리 크기 설정 (0~10)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volumes {
    pub master: u8,
    pub effects: u8,
    pub ambience: u8,
    pub music: u8,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            master: 80,
            effects: 80,
            ambience: 70,
            music: 50,
        }
    }
}

impl Volumes {
    pub fn of(self, s: Setting) -> u8 {
        let mut v = self;
        v.of_mut(s).map_or(0, |v| *v)
    }

    pub fn of_mut(&mut self, s: Setting) -> Option<&mut u8> {
        match s {
            Setting::Master => Some(&mut self.master),
            Setting::Effects => Some(&mut self.effects),
            Setting::Ambience => Some(&mut self.ambience),
            Setting::Music => Some(&mut self.music),
            _ => None,
        }
    }

    pub fn to_text(self) -> String {
        format!(
            "{},{},{},{}",
            self.master, self.effects, self.ambience, self.music
        )
    }

    /// 열 단계로 적던 예전 파일
    pub fn from_tenths(text: &str) -> Self {
        let v = Self::from_text(text);
        if v == Self::default() {
            return v;
        }
        let up = |x: u8| x.min(10) * 10;
        Self {
            master: up(v.master),
            effects: up(v.effects),
            ambience: up(v.ambience),
            music: up(v.music),
        }
    }

    /// 읽을 수 없으면 기본값
    pub fn from_text(text: &str) -> Self {
        let v: Vec<u8> = text
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .map(|v: u8| v.min(100))
            .collect();
        match v[..] {
            [master, effects, ambience, music] => Self {
                master,
                effects,
                ambience,
                music,
            },
            _ => Self::default(),
        }
    }
}

/// 다른 코드가 부탁하는 소리
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Click,
}

#[derive(Default)]
pub struct SoundQueue(pub Vec<Cue>);

/// 소리 부탁 (소리 장치가 없는 화면 찍기·시험에서는 아무 일도 없다)
pub fn cue(world: &mut World, cue: Cue) {
    if let Some(q) = world.try_resource_mut::<SoundQueue>() {
        q.0.push(cue);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Grass,
    Stone,
    Sand,
    Wood,
    Snow,
}

/// 만들어 둔 소리들
struct Library {
    steps: [[Sound; 3]; 5],
    birds: [Sound; 4],
    jump: Sound,
    click: Sound,
    open: Sound,
    close: Sound,
    coin: Sound,
    chime: Sound,
    pop: Sound,
    bite: Sound,
    splash: Sound,
    door: Sound,
    kick: Sound,
    wind: Sound,
    rain: Sound,
    waves: Sound,
    lapping: Sound,
    crickets: Sound,
    murmur: Sound,
    room: Sound,
    keys: Sound,
    pad: Sound,
    bell: Sound,
    drum: Sound,
    clap: Sound,
}

fn step_sound(ground: Ground, seed: u32) -> Sound {
    let mut n = Noise::new(100 + seed);
    let mut a = Filter::default();
    let mut b = Filter::default();
    let v = 0.92 + 0.08 * seed as f32;
    finish(
        render(0.2, |t| {
            let w = n.white();
            match ground {
                Ground::Grass => {
                    let rustle = a.step(w, 2600.0 * v, 0.8).1 * decay(t, 0.012, 0.03);
                    rustle * (0.6 + 0.4 * n.unit()) + sine(t, 90.0) * decay(t, 0.004, 0.018) * 0.5
                }
                Ground::Stone => {
                    a.step(w, 1700.0 * v, 1.6).1 * decay(t, 0.001, 0.011)
                        + sine(t, 150.0 * v) * decay(t, 0.002, 0.016) * 0.7
                }
                Ground::Sand => a.step(w, 1100.0 * v, 0.6).0 * decay(t, 0.025, 0.04),
                Ground::Wood => {
                    sine(t, 210.0 * v) * decay(t, 0.001, 0.022)
                        + sine(t, 395.0 * v) * decay(t, 0.001, 0.012) * 0.4
                        + a.step(w, 1400.0, 1.0).1 * decay(t, 0.001, 0.008) * 0.6
                }
                Ground::Snow => {
                    // 뽀드득: 잘게 끊기는 잡음
                    let grain = if (t * 190.0 * v).fract() < 0.5 {
                        1.0
                    } else {
                        0.35
                    };
                    let x = a.step(w, 1900.0 * v, 2.0).1;
                    b.step(x, 3200.0, 0.7).0 * grain * decay(t, 0.03, 0.045)
                }
            }
        }),
        0.8,
    )
}

/// 새소리: 짧게 휘어지는 음 몇 개
fn bird(kind: u32) -> Sound {
    // (시작, 길이, 처음 높이, 끝 높이)
    let chirps: &[(f32, f32, f32, f32)] = match kind {
        0 => &[
            (0.0, 0.09, 3100.0, 4200.0),
            (0.14, 0.09, 3100.0, 4200.0),
            (0.28, 0.14, 4300.0, 3000.0),
        ],
        1 => &[(0.0, 0.18, 2600.0, 3300.0), (0.26, 0.3, 3300.0, 2300.0)],
        2 => &[
            (0.0, 0.05, 5000.0, 4300.0),
            (0.08, 0.05, 5000.0, 4300.0),
            (0.16, 0.05, 5000.0, 4300.0),
            (0.24, 0.05, 5000.0, 4300.0),
            (0.32, 0.05, 5000.0, 4300.0),
        ],
        _ => &[(0.0, 0.22, 900.0, 820.0), (0.34, 0.4, 860.0, 700.0)],
    };
    let mut phase = 0.0f32;
    finish(
        render(0.85, |t| {
            let Some(&(at, len, from, to)) =
                chirps.iter().find(|(at, len, ..)| t >= *at && t < at + len)
            else {
                return 0.0;
            };
            let k = (t - at) / len;
            let hz = from + (to - from) * k + 60.0 * sine(t, 38.0);
            phase += hz / terrive_audio::RATE as f32;
            let p = phase * 2.0 * PI;
            (p.sin() + 0.18 * (2.0 * p).sin()) * (k * PI).sin().powf(0.7)
        }),
        0.6,
    )
}

fn bell_tone(secs: f32, half: f32, partials: &[(f32, f32)], hz: f32) -> Vec<f32> {
    render(secs, |t| {
        partials
            .iter()
            .map(|(ratio, gain)| gain * sine(t, hz * ratio) * decay(t, 0.003, half / ratio.sqrt()))
            .sum()
    })
}

/// 음 여러 개를 차례로 (단추·알림 소리)
fn arpeggio(tones: &[(f32, f32)], half: f32) -> Vec<f32> {
    let end = tones.last().map_or(0.0, |t| t.0) + half * 6.0;
    render(end, |t| {
        tones
            .iter()
            .filter(|(at, _)| t >= *at)
            .map(|(at, hz)| {
                let u = t - at;
                (sine(u, *hz) + 0.25 * sine(u, hz * 2.0)) * decay(u, 0.004, half)
            })
            .sum()
    })
}

impl Library {
    fn build() -> Self {
        let mut n = Noise::new(11);
        let mut f = Filter::default();
        let mut g = Filter::default();
        // 바람: 자르는 높이가 천천히 오르내리는 잡음
        let wind = seamless(
            render(14.0, |t| {
                let gust = 0.5 + 0.3 * sine(t, 0.11) + 0.2 * sine(t, 0.27);
                f.step(n.white(), 220.0 + 420.0 * gust, 0.9).0 * (0.4 + 0.6 * gust)
            }),
            2.0,
            0.6,
        );
        // 비: 고른 빗소리 위에 큰 방울
        let mut drop = 0.0f32;
        let rain = seamless(
            render(7.0, |_| {
                if n.unit() > 0.9993 {
                    drop = 1.0;
                }
                drop *= 0.994;
                let hiss = f.step(n.white(), 5200.0, 0.6).1;
                hiss * 0.5 + g.step(n.white(), 1500.0, 2.5).1 * drop * 0.6
            }),
            1.0,
            0.6,
        );
        // 파도: 밀려왔다 (빠르게) 쓸려 나간다 (천천히)
        let waves = seamless(
            render(19.0, |t| {
                let swell = |period: f32, shift: f32| {
                    let k = ((t + shift) / period).fract();
                    if k < 0.3 {
                        (k / 0.3).powi(2)
                    } else {
                        (1.0 - (k - 0.3) / 0.7).powf(1.6)
                    }
                };
                let s = swell(8.5, 0.0).max(0.7 * swell(6.1, 3.0));
                f.step(n.white(), 350.0 + 1900.0 * s, 0.6).0 * (0.12 + 0.88 * s)
            }),
            2.5,
            0.7,
        );
        let lapping = seamless(
            render(9.0, |t| {
                let k = (sine(t, 0.71) * 0.5 + 0.5) * (sine(t, 0.43) * 0.5 + 0.5);
                f.step(n.white(), 420.0 + 500.0 * k, 1.8).0 * (0.15 + k)
            }),
            1.0,
            0.5,
        );
        let crickets = seamless(
            render(8.0, |t| {
                let song = |hz: f32, beat: f32, shift: f32| {
                    let k = ((t + shift) * beat).fract();
                    let on = if k < 0.42 { (k / 0.42 * PI).sin() } else { 0.0 };
                    let pulse = (sine(t + shift, 31.0) * 0.5 + 0.5).powi(2);
                    sine(t, hz) * on * pulse
                };
                song(4300.0, 1.4, 0.0)
                    + 0.6 * song(4720.0, 1.1, 0.3)
                    + 0.35 * song(3900.0, 0.8, 0.7)
            }),
            1.0,
            0.4,
        );
        // 웅성거림: 말소리 높이의 잡음이 음절처럼 끊긴다 (말은 들리지 않는다)
        let mut voices: Vec<(Filter, f32, f32, f32)> = (0..7)
            .map(|i| {
                (
                    Filter::default(),
                    320.0 + 95.0 * i as f32,
                    2.1 + 0.43 * i as f32,
                    n.unit() * 9.0,
                )
            })
            .collect();
        let murmur = seamless(
            render(12.0, |t| {
                let w = n.white();
                voices
                    .iter_mut()
                    .map(|(f, hz, rate, shift)| {
                        let talk = (sine(t + *shift, *rate) * 0.5 + 0.5)
                            * (sine(t + *shift, 0.21) * 0.5 + 0.5);
                        let glide = 1.0 + 0.3 * sine(t + *shift, *rate * 0.37);
                        f.step(w, *hz * glide, 5.0).1 * talk
                    })
                    .sum()
            }),
            1.5,
            0.5,
        );
        let room = seamless(
            render(5.0, |t| {
                f.step(n.white(), 260.0, 0.7).0 + 0.02 * sine(t, 120.0)
            }),
            1.0,
            0.3,
        );
        let splash = finish(
            render(0.7, |t| {
                f.step(n.white(), 900.0 + 2200.0 * (-t * 7.0).exp(), 1.2).1 * decay(t, 0.006, 0.11)
            }),
            0.7,
        );
        let door = finish(
            render(0.5, |t| {
                let latch = f.step(n.white(), 2300.0, 3.0).1 * decay(t, 0.001, 0.01);
                let u = (t - 0.13).max(0.0);
                let shut = if t > 0.13 {
                    (sine(u, 105.0) + g.step(n.white(), 500.0, 1.0).0) * decay(u, 0.002, 0.05)
                } else {
                    0.0
                };
                latch * 0.5 + shut
            }),
            0.7,
        );
        let jump = finish(
            render(0.22, |t| {
                f.step(n.white(), 500.0 + 3000.0 * t, 1.1).1 * decay(t, 0.03, 0.05)
            }),
            0.35,
        );
        let kick = finish(
            render(0.2, |t| {
                sine(t, 130.0 - 180.0 * t) * decay(t, 0.001, 0.035)
                    + f.step(n.white(), 1800.0, 1.0).1 * decay(t, 0.001, 0.007)
            }),
            0.8,
        );
        let clap = finish(
            render(0.25, |t| {
                let hits: f32 = [0.0, 0.011, 0.023]
                    .iter()
                    .filter(|a| t >= **a)
                    .map(|a| decay(t - a, 0.0005, 0.012))
                    .sum();
                f.step(n.white(), 1500.0, 1.5).1 * hits
            }),
            0.7,
        );
        let drum = finish(
            render(0.45, |t| {
                sine(t, 62.0 + 50.0 * (-t * 30.0).exp()) * decay(t, 0.002, 0.07)
                    + f.step(n.white(), 700.0, 1.0).0 * decay(t, 0.001, 0.012)
            }),
            0.9,
        );
        const C4: f32 = 261.626;
        let keys = finish(
            bell_tone(
                3.2,
                0.55,
                &[
                    (1.0, 1.0),
                    (2.0, 0.42),
                    (3.0, 0.16),
                    (4.0, 0.07),
                    (5.0, 0.03),
                ],
                C4,
            ),
            0.6,
        );
        let bell = finish(
            bell_tone(2.8, 0.6, &[(1.0, 1.0), (2.76, 0.28), (5.4, 0.1)], C4),
            0.5,
        );
        let pad = finish(
            render(4.6, |t| {
                let swell = (t / 0.9).min(1.0) * ((4.6 - t) / 1.6).clamp(0.0, 1.0);
                let warm = sine(t, C4) + 0.5 * sine(t, C4 * 1.004) + 0.3 * sine(t, C4 * 0.5);
                (warm + 0.12 * sine(t, C4 * 2.0)) * swell
            }),
            0.5,
        );
        let kinds = [
            Ground::Grass,
            Ground::Stone,
            Ground::Sand,
            Ground::Wood,
            Ground::Snow,
        ];
        Self {
            steps: kinds.map(|g| [0, 1, 2].map(|i| step_sound(g, i))),
            birds: [0, 1, 2, 3].map(bird),
            jump,
            click: finish(arpeggio(&[(0.0, 880.0)], 0.014), 0.45),
            open: finish(arpeggio(&[(0.0, 523.3), (0.045, 784.0)], 0.035), 0.4),
            close: finish(arpeggio(&[(0.0, 784.0), (0.045, 523.3)], 0.03), 0.35),
            coin: finish(arpeggio(&[(0.0, 1318.5), (0.07, 1975.5)], 0.075), 0.45),
            chime: finish(
                arpeggio(&[(0.0, 659.3), (0.08, 880.0), (0.16, 1108.7)], 0.09),
                0.4,
            ),
            pop: finish(
                render(0.09, |t| {
                    sine(t, 500.0 + 3500.0 * t) * decay(t, 0.004, 0.02)
                }),
                0.35,
            ),
            bite: finish(
                arpeggio(&[(0.0, 1046.5), (0.09, 1046.5), (0.18, 1568.0)], 0.05),
                0.6,
            ),
            splash,
            door,
            kick,
            wind,
            rain,
            waves,
            lapping,
            crickets,
            murmur,
            room,
            keys,
            pad,
            bell,
            drum,
            clap,
        }
    }

    fn instrument(&self, i: Instrument) -> &Sound {
        match i {
            Instrument::Keys => &self.keys,
            Instrument::Pad => &self.pad,
            Instrument::Bell => &self.bell,
            Instrument::Drum => &self.drum,
            Instrument::Clap => &self.clap,
        }
    }
}

/// 발밑이 무엇인지 (바깥)
fn ground_at(p: Vec3, snowy: bool) -> Ground {
    let near_street = |v: f32| {
        city::GRID
            .iter()
            .any(|g| (v - g).abs() < 6.0 + city::SIDEWALK)
    };
    match city::district_at(p.x, p.z) {
        District::Beach if p.z > city::BEACH_Z => Ground::Sand,
        _ if snowy => Ground::Snow,
        District::Village => {
            let plaza = p.x.hypot(p.z) < 9.0;
            let ns = p.x.abs() < 3.0 && (-24.0..58.0).contains(&p.z);
            let ew = p.z.abs() < 2.5 && p.x.abs() < 58.0;
            if plaza || ns || ew {
                Ground::Stone
            } else {
                Ground::Grass
            }
        }
        District::Downtown | District::Market | District::Beach => Ground::Stone,
        District::Park => Ground::Grass,
        District::Residential => {
            if near_street(p.x) || near_street(p.z) {
                Ground::Stone
            } else {
                Ground::Grass
            }
        }
    }
}

/// 1이면 바로 곁, 0이면 `far`보다 멀다
fn closeness(distance: f32, near: f32, far: f32) -> f32 {
    let k = (1.0 - (distance - near) / (far - near)).clamp(0.0, 1.0);
    k * k
}

/// 다른 사람 발소리가 들리는 거리
const HEAR_STEPS: f32 = 16.0;
/// 음악은 이만큼 앞서 보낸다 (프레임이 튀어도 박자가 흔들리지 않게)
const MUSIC_AHEAD: f32 = 0.6;

/// 지난 프레임의 상태 (바뀐 것을 찾으려고)
#[derive(Default)]
struct Seen {
    zone: Option<u16>,
    coins: Option<i64>,
    notice: String,
    windows: usize,
    chat: usize,
    typing: bool,
    fish: FishState,
    race: Option<usize>,
    ball: Vec3,
}

pub struct Sounds {
    /// 지금 정해진 소리 크기
    pub volumes: Volumes,
    audio: Audio,
    /// 소리는 불러오는 동안 다른 스레드에서 만든다
    making: Receiver<Library>,
    library: Option<Library>,
    sent: Option<(Volumes, bool)>,
    walkers: HashMap<Entity, (i64, bool)>,
    seen: Seen,
    rng: Rng,
    next_bird: f32,
    music: Option<(Phrase, usize)>,
    /// 이 묶음이 시작하고 흐른 시간 (음수면 쉬는 중)
    music_at: f32,
    turn: u64,
}

impl Sounds {
    /// 소리 장치를 연다. 없으면 None (게임은 그대로 돌아간다)
    pub fn open(volumes: Volumes) -> Option<Self> {
        let audio = Audio::open()
            .map_err(|e| eprintln!("[audio] 소리 없이 실행합니다: {e}"))
            .ok()?;
        let (tx, making) = channel();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let library = Library::build();
            println!(
                "[audio] 소리 만들기 {:.0}ms",
                started.elapsed().as_secs_f32() * 1000.0
            );
            let _ = tx.send(library);
        });
        Some(Self {
            volumes,
            audio,
            making,
            library: None,
            sent: None,
            walkers: HashMap::new(),
            seen: Seen::default(),
            rng: Rng::new(0x736f_756e_6473),
            next_bird: 3.0,
            music: None,
            music_at: -4.0,
            turn: 0,
        })
    }

    /// 크기 설정과 "창이 뒤에 있으면 조용히"를 알린다 (바뀌었을 때만)
    pub fn set_volumes(&mut self, volumes: Volumes, muted: bool) {
        self.volumes = volumes;
        if self.sent == Some((volumes, muted)) {
            return;
        }
        self.sent = Some((volumes, muted));
        // 귀에는 제곱으로 줄여야 고르게 작아진다
        let v = |x: u8| (x as f32 / 100.0).powi(2);
        self.audio.send(Command::Volumes {
            master: if muted { 0.0 } else { v(volumes.master) },
            effects: v(volumes.effects),
            ambience: v(volumes.ambience),
            music: v(volumes.music),
        });
    }

    fn play(&self, sound: &Sound, bus: Bus, gain: f32, pan: f32, pitch: f32, delay: f32) {
        self.audio.send(Command::Play(Play {
            sound: sound.clone(),
            bus,
            gain,
            pan,
            pitch,
            delay,
        }));
    }

    fn effect(&self, sound: &Sound, gain: f32) {
        self.play(sound, Bus::Effects, gain, 0.0, 1.0, 0.0);
    }
}

/// 매 프레임: 세상을 살펴 소리를 낸다
pub fn sound_system(world: &mut World, dt: f32) {
    if world.try_resource::<Sounds>().is_none() {
        return;
    }
    let cues = world
        .try_resource_mut::<SoundQueue>()
        .map(|q| std::mem::take(&mut q.0))
        .unwrap_or_default();
    world.resource_scope::<Sounds, _>(|world, s| {
        if s.library.is_none() {
            s.library = s.making.try_recv().ok();
        }
        // 잠깐 꺼내 쓰고 돌려놓는다 (소리를 내면서 s의 다른 값을 바꾸려고)
        if let Some(lib) = s.library.take() {
            s.update(world, &lib, &cues, dt);
            s.library = Some(lib);
        }
    });
}

impl Sounds {
    fn update(&mut self, world: &World, lib: &Library, cues: &[Cue], dt: f32) {
        let Some((me, at, zone)) =
            world
                .query2::<LocalPlayer, Transform>()
                .next()
                .map(|(e, _, t)| {
                    let zone = world.get::<InZone>(e).copied().unwrap_or_default().0;
                    (e, t.position, zone)
                })
        else {
            return;
        };
        let clock = world.resource::<WorldClock>();
        let (day, hour) = (clock.day(), clock.hour());
        let weather = weather_at(day, hour);
        let indoor = crate::is_indoor(world.resource::<SharedMap>(), zone);
        let right = world.resource::<OrbitCamera>().right();
        let pan_of = |p: Vec3| {
            let d = p - at;
            let len = d.x.hypot(d.z);
            if len < 0.5 {
                0.0
            } else {
                (d.x * right.x + d.z * right.z) / len * 0.7
            }
        };

        for c in cues {
            match c {
                Cue::Click => self.effect(&lib.click, 0.5),
            }
        }
        self.footsteps(world, lib, me, at, zone, weather.snow > 0.4, &pan_of);
        self.changes(world, lib, zone, at, &pan_of);
        self.ambience(lib, at, zone, hour, indoor, &weather, &pan_of);
        if !indoor && (5.5..18.5).contains(&hour) && weather.rain < 0.3 {
            self.next_bird -= dt;
            if self.next_bird <= 0.0 {
                // 숲과 공원에서 더 자주
                let leafy = !matches!(
                    city::district_at(at.x, at.z),
                    District::Downtown | District::Market
                );
                self.next_bird = self.rng.range(1.5, 7.0) * if leafy { 1.0 } else { 2.5 };
                let bird = lib.birds[self.rng.index(lib.birds.len())].clone();
                let gain = self.rng.range(0.06, 0.22);
                let pan = self.rng.range(-0.9, 0.9);
                let pitch = self.rng.range(0.88, 1.12);
                self.play(&bird, Bus::Ambience, gain, pan, pitch, 0.0);
            }
        }
        self.music(lib, mood_of(zone, hour, indoor), dt);
    }

    #[allow(clippy::too_many_arguments)]
    fn footsteps(
        &mut self,
        world: &World,
        lib: &Library,
        me: Entity,
        at: Vec3,
        zone: u16,
        snowy: bool,
        pan_of: &dyn Fn(Vec3) -> f32,
    ) {
        let mut now = HashMap::with_capacity(self.walkers.len());
        for (e, anim, motion) in world.query2::<WalkAnim, Motion>() {
            let Some(t) = world.get::<Transform>(e) else {
                continue;
            };
            if world.get::<InZone>(e).copied().unwrap_or_default().0 != zone {
                continue;
            }
            let distance = (t.position - at).length();
            if distance > HEAR_STEPS {
                continue;
            }
            // 반 바퀴마다 한 발이 땅을 딛는다
            let half = (anim.phase / PI).floor() as i64;
            let previous = self.walkers.get(&e).copied();
            now.insert(e, (half, motion.on_ground));
            let Some((before, was_ground)) = previous else {
                continue;
            };
            let near = closeness(distance, 1.5, HEAR_STEPS) * if e == me { 1.0 } else { 0.7 };
            let landed = motion.on_ground && !was_ground;
            if was_ground && !motion.on_ground && motion.vertical_speed > 1.0 {
                self.play(
                    &lib.jump,
                    Bus::Effects,
                    0.5 * near,
                    pan_of(t.position),
                    1.0,
                    0.0,
                );
            }
            let walking = motion.on_ground && motion.ground_speed > 0.4 && half != before;
            if walking || landed {
                let ground = if zone == OUTDOOR {
                    ground_at(t.position, snowy)
                } else {
                    Ground::Wood
                };
                let set = &lib.steps[ground as usize];
                let sound = &set[self.rng.index(set.len())];
                let strength = if landed {
                    0.75
                } else {
                    0.22 + 0.04 * motion.ground_speed.min(7.0)
                };
                let pitch = self.rng.range(0.92, 1.08) * if landed { 0.8 } else { 1.0 };
                self.play(
                    sound,
                    Bus::Effects,
                    strength * near,
                    pan_of(t.position),
                    pitch,
                    0.0,
                );
            }
        }
        self.walkers = now;
    }

    /// 지난 프레임과 달라진 것에 소리를 붙인다
    fn changes(
        &mut self,
        world: &World,
        lib: &Library,
        zone: u16,
        at: Vec3,
        pan_of: &dyn Fn(Vec3) -> f32,
    ) {
        if self.seen.zone.is_some_and(|z| z != zone) {
            self.effect(&lib.door, 0.7);
        }
        self.seen.zone = Some(zone);

        let mut paid = false;
        if let Some(w) = world.try_resource::<WalletView>().filter(|w| w.known) {
            if self.seen.coins.is_some_and(|c| c != w.coins) {
                self.effect(&lib.coin, 0.5);
                paid = true;
            }
            self.seen.coins = Some(w.coins);
        }
        let notice = world
            .try_resource::<ActionState>()
            .and_then(|a| a.notice.as_ref())
            .map_or("", |n| n.0.as_str());
        if notice != self.seen.notice {
            if !notice.is_empty() && !paid {
                self.effect(&lib.chime, 0.4);
            }
            self.seen.notice = notice.to_string();
        }
        if let Some(w) = world.try_resource::<Windows>() {
            let count = w.open_count();
            if count > self.seen.windows {
                self.effect(&lib.open, 0.5);
            } else if count < self.seen.windows {
                self.effect(&lib.close, 0.5);
            }
            self.seen.windows = count;
        }
        if let Some(c) = world.try_resource::<ChatState>() {
            let lines = c.received();
            if lines != self.seen.chat || (c.typing && !self.seen.typing) {
                self.effect(&lib.pop, 0.5);
            }
            self.seen.chat = lines;
            self.seen.typing = c.typing;
        }
        if let Some(f) = world.try_resource::<crate::play::FishView>() {
            match (self.seen.fish, f.state) {
                (a, FishState::Bite) if a != FishState::Bite => self.effect(&lib.bite, 0.8),
                (FishState::Idle, FishState::Waiting) | (FishState::Bite, _)
                    if self.seen.fish != f.state =>
                {
                    self.effect(&lib.splash, 0.5)
                }
                _ => {}
            }
            self.seen.fish = f.state;
        }
        if let Some(r) = world.try_resource::<crate::race::RaceView>() {
            if r.next.is_some() && r.next != self.seen.race {
                self.effect(&lib.chime, 0.6);
            }
            self.seen.race = r.next;
        }
        if let Some(b) = world.try_resource::<crate::play::BallView>() {
            let v = b.ball.velocity;
            let near = closeness((b.ball.position - at).length(), 2.0, 40.0);
            // 갑자기 빨라지면 찬 것
            if zone == OUTDOOR && near > 0.0 && (v - self.seen.ball).length() > 2.5 {
                let gain = 0.8 * near;
                self.play(
                    &lib.kick,
                    Bus::Effects,
                    gain,
                    pan_of(b.ball.position),
                    1.0,
                    0.0,
                );
            }
            self.seen.ball = v;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ambience(
        &self,
        lib: &Library,
        at: Vec3,
        zone: u16,
        hour: f64,
        indoor: bool,
        weather: &terrive_shared::weather::WeatherNow,
        pan_of: &dyn Fn(Vec3) -> f32,
    ) {
        let out = if indoor { 0.0 } else { 1.0 };
        let night = crate::environment::night_factor(hour);
        let lake = Vec3::new(city::LAKE_CENTER.x, 0.0, city::LAKE_CENTER.z);
        let to_lake = (at - lake).length() - city::LAKE_RADIUS;
        let to_pond = (at - POND_CENTER).length() - POND_RADIUS;
        let water = closeness(to_lake, 2.0, 35.0).max(closeness(to_pond, 1.0, 14.0));
        let nearest_water = if to_lake < to_pond { lake } else { POND_CENTER };
        let sea = closeness(city::SEA_Z - at.z, 4.0, 130.0);
        let sea_at = Vec3::new(at.x, 0.0, city::SEA_Z + 5.0);
        // 광장과 상가는 낮에, 축제 때는 더 북적인다
        let day_crowd = (((hour - 7.0) / 3.0).min((21.0 - hour) / 3.0) as f32).clamp(0.0, 1.0);
        let plaza = closeness(at.x.hypot(at.z), 8.0, 45.0);
        let busy = match city::district_at(at.x, at.z) {
            District::Market => 0.5,
            District::Downtown => 0.35,
            _ => plaza * 0.5,
        };
        let festival = if play::festival_on(hour) { plaza } else { 0.0 };
        let crowd = if indoor {
            if zone == OFFICE {
                0.25 * day_crowd
            } else {
                0.0
            }
        } else {
            (busy * day_crowd).max(festival) * (1.0 - 0.6 * weather.rain)
        };
        // 실내에서는 바깥 비가 벽 너머로 작게 들린다
        let rain = weather.rain * if indoor { 0.12 } else { 0.55 };
        let loops = [
            (
                &lib.wind,
                0.16 + 0.22 * weather.rain.max(weather.snow),
                0.0,
                out,
            ),
            (&lib.rain, rain, 0.0, 1.0),
            (&lib.waves, 0.75 * sea, pan_of(sea_at), out),
            (&lib.lapping, 0.35 * water, pan_of(nearest_water), out),
            (&lib.crickets, 0.13 * night * (1.0 - weather.rain), 0.2, out),
            (&lib.murmur, 0.4 * crowd, pan_of(Vec3::ZERO) * 0.5, 1.0),
            (&lib.room, 0.12, 0.0, 1.0 - out),
        ];
        for (slot, (sound, gain, pan, on)) in loops.into_iter().enumerate() {
            self.audio.send(Command::Loop {
                slot,
                sound: sound.clone(),
                bus: Bus::Ambience,
                gain: gain * on,
                pan,
            });
        }
    }

    fn music(&mut self, lib: &Library, mood: Mood, dt: f32) {
        self.music_at += dt;
        if self.music.is_none() {
            if self.music_at < 0.0 {
                return;
            }
            self.music = Some((music::compose(mood, self.turn / 2, &mut self.rng), 0));
            self.music_at = -MUSIC_AHEAD;
            self.turn += 1;
        }
        let Some((phrase, mut next)) = self.music.take() else {
            return;
        };
        while let Some(n) = phrase.notes.get(next)
            && n.at < self.music_at + MUSIC_AHEAD
        {
            let pan = match n.instrument {
                Instrument::Bell => 0.3,
                Instrument::Keys => ((n.key - 60) as f32 / 40.0).clamp(-0.4, 0.4),
                _ => 0.0,
            };
            let sound = lib.instrument(n.instrument);
            let delay = (n.at - self.music_at).max(0.0);
            self.play(
                sound,
                Bus::Music,
                n.gain,
                pan,
                music::pitch_of(n.key),
                delay,
            );
            next += 1;
        }
        if self.music_at >= phrase.secs {
            // 두 묶음마다 한동안 쉰다 (자연 소리가 들리게). 축제는 쉬지 않는다
            let rest = if mood == Mood::Festival || self.turn % 2 == 1 {
                0.0
            } else {
                self.rng.range(18.0, 40.0)
            };
            self.music_at = -rest;
        } else {
            self.music = Some((phrase, next));
        }
    }
}

fn mood_of(zone: u16, hour: f64, indoor: bool) -> Mood {
    if zone == OUTDOOR && play::festival_on(hour) {
        Mood::Festival
    } else if indoor {
        Mood::Indoor
    } else if (5.0..10.0).contains(&hour) {
        Mood::Morning
    } else if (10.0..17.0).contains(&hour) {
        Mood::Day
    } else if (17.0..21.0).contains(&hour) {
        Mood::Evening
    } else {
        Mood::Night
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_clean() {
        let l = Library::build();
        let mut all: Vec<&Sound> = l.steps.iter().flatten().chain(&l.birds).collect();
        all.extend([
            &l.jump,
            &l.click,
            &l.open,
            &l.close,
            &l.coin,
            &l.chime,
            &l.pop,
            &l.bite,
            &l.splash,
            &l.door,
            &l.kick,
            &l.wind,
            &l.rain,
            &l.waves,
            &l.lapping,
            &l.crickets,
            &l.murmur,
            &l.room,
            &l.keys,
            &l.pad,
            &l.bell,
            &l.drum,
            &l.clap,
        ]);
        for (i, s) in all.iter().enumerate() {
            let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(s.iter().all(|v| v.is_finite()), "소리 {i}");
            assert!((0.2..=0.91).contains(&peak), "소리 {i} 크기 {peak}");
            // 한쪽으로 치우치지 않는다 (스피커가 툭 튀는 소리)
            let mean = s.iter().sum::<f32>() / s.len() as f32;
            assert!(mean.abs() < 0.05, "소리 {i} 치우침 {mean}");
        }
    }

    #[test]
    fn ground_matches_the_map() {
        assert_eq!(ground_at(Vec3::ZERO, false), Ground::Stone);
        assert_eq!(ground_at(Vec3::new(20.0, 0.0, 30.0), false), Ground::Grass);
        assert_eq!(ground_at(Vec3::new(20.0, 0.0, 30.0), true), Ground::Snow);
        assert_eq!(ground_at(Vec3::new(0.0, 0.0, 420.0), false), Ground::Sand);
        assert_eq!(ground_at(Vec3::new(4.0, 0.0, -80.0), false), Ground::Stone);
    }
}
