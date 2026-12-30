//! 게임 소리: 세상을 살펴 알맞은 때에 알맞은 곳에서 소리를 내는 시스템. 소리 자체는 `recordings.rs`에 있다.
//!
//! 대부분은 상태가 바뀐 것을 보고 낸다 (걸음 박자, 코인, 찌, 창 열림). 화면에 흔적이 남지 않는 일만
//! `SoundQueue`에 적어 둔다. 스피커가 없으면 조용히 돌아간다.
//!
//! 진짜처럼 들리게 하는 것: 디딘 바닥마다 다른 발소리(걷기와 달리기가 따로), 같은 소리를 잇달아 내지 않기,
//! 멀수록 작고 먹먹하게, 방 안에서는 울리게, 비·풀벌레·매미·새는 날씨와 계절과 시각대로.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::mpsc::{Receiver, channel};

use terrive_audio::{Audio, Bus, Command, OPEN, Play, Sound};
use terrive_core::ecs::{Entity, World};
use terrive_core::{Rng, WorldClock};
use terrive_math::Vec3;
use terrive_shared::city::{self, District};
use terrive_shared::components::{InZone, Motion, Pose, Stance, Transform};
use terrive_shared::garden::Stage;
use terrive_shared::items;
use terrive_shared::map::{self, OFFICE, OUTDOOR, SharedMap, WorldMap};
use terrive_shared::play::{self, POND_CENTER, POND_RADIUS};
use terrive_shared::protocol::{FishState, PlotView};
use terrive_shared::season::Season;
use terrive_shared::shops;
use terrive_shared::weather::weather_at;

use crate::actions::ActionState;
use crate::camera::OrbitCamera;
use crate::chat::ChatState;
use crate::components::{LocalPlayer, WalkAnim};
use crate::graphics::Setting;
use crate::music::{self, Instrument, Mood, Phrase};
use crate::net::WalletView;
use crate::recordings::Library;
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

/// 발밑의 바닥
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Grass,
    Stone,
    Sand,
    Wood,
    Snow,
}

impl Ground {
    /// 걷는 소리와 달리는 소리
    fn steps(self, l: &Library) -> [&[Sound]; 2] {
        match self {
            Ground::Grass => [&l.grass_walk, &l.grass_run],
            Ground::Stone => [&l.stone_walk, &l.stone_run],
            Ground::Wood => [&l.wood_walk, &l.wood_run],
            Ground::Sand => [&l.sand_walk, &l.sand_walk],
            Ground::Snow => [&l.snow_walk, &l.snow_walk],
        }
    }

    /// 녹음은 크기를 모두 맞춰 두었으니 실제 바닥만큼 되돌린다 (풀과 모래는 부드럽다)
    fn loudness(self) -> f32 {
        match self {
            Ground::Stone => 1.0,
            Ground::Wood => 0.95,
            Ground::Snow => 0.8,
            Ground::Grass => 0.8,
            Ground::Sand => 0.65,
        }
    }
}

/// 발밑이 무엇인지 (바깥). 지도에 깔린 대로: 보도·차도, 마을 돌길, 건물 둘레 돌바닥, 물가 모래, 나머지는 풀
fn ground_at(world: &WorldMap, p: Vec3, snowy: bool) -> Ground {
    // 지붕이나 담 위에 올라섰다
    if p.y > 0.5 {
        return Ground::Stone;
    }
    if p.z > city::BEACH_Z - 1.0 {
        return Ground::Sand;
    }
    if snowy {
        return Ground::Snow;
    }
    let on = |r: &map::Rect| r.contains(p.x, p.z);
    let paved = world.streets.iter().any(|s| on(&s.grow(city::SIDEWALK)))
        || world.roads.iter().any(on)
        || world
            .buildings
            .iter()
            .any(|b| crate::props::paved(b).iter().any(on));
    if paved {
        return Ground::Stone;
    }
    let shore = |center: Vec3, radius: f32| (p - center).length() < radius + 1.2;
    if shore(city::LAKE_CENTER, city::LAKE_RADIUS) || shore(POND_CENTER, POND_RADIUS) {
        return Ground::Sand;
    }
    Ground::Grass
}

/// 1이면 바로 곁, 0이면 `far`보다 멀다
fn closeness(distance: f32, near: f32, far: f32) -> f32 {
    let k = (1.0 - (distance - near) / (far - near)).clamp(0.0, 1.0);
    k * k
}

/// 멀리서 난 소리는 높은 쪽부터 사라진다: 이 거리에서 남는 높이(Hz)
fn air(distance: f32) -> f32 {
    if distance < 1.5 {
        OPEN
    } else {
        (18_000.0 / (1.0 + (distance - 1.5) * 0.28)).max(1_200.0)
    }
}

/// 다른 사람 발소리가 들리는 거리
const HEAR_STEPS: f32 = 18.0;
/// 이보다 빠르면 달리는 발소리 (m/s). 걸음새가 걷기에서 뛰기로 넘어가는 속력이다
const RUN_SPEED: f32 = 3.2;
/// 음악은 이만큼 앞서 보낸다 (프레임이 튀어도 박자가 흔들리지 않게)
const MUSIC_AHEAD: f32 = 0.6;
/// 다른 게임과 비슷한 크기로 들리게 전체를 올린다 (넘치는 것은 섞을 때 부드럽게 눌린다)
const LIFT: f32 = 2.2;
/// 문을 연 뒤 닫히기까지 (초)
const DOOR_SWING: f32 = 0.75;

/// 걸음 하나를 얼마나 크게 (0~1)
fn step_strength(speed: f32, stance: Stance) -> f32 {
    let base = 0.2 + 0.075 * speed.min(7.5);
    match stance {
        Stance::Stand => base,
        Stance::Crouch => base * 0.4,
        Stance::Prone => base * 0.5,
    }
}

/// 한 사람의 지난 모습
#[derive(Clone, Copy)]
struct Walker {
    /// 걸음 반 바퀴의 번호: 바뀌면 발 하나가 땅에 닿았다
    half: i64,
    on_ground: bool,
    /// 떨어지던 빠르기 (착지 소리의 크기)
    fall: f32,
    /// 바로 앞에 낸 발소리 (잇달아 같은 것을 내지 않는다)
    last: usize,
    pose: Pose,
    /// 손뼉의 번호
    clap: i64,
    vaulting: bool,
}

/// 소리가 난 곳: 크기, 방향, 먹먹함
#[derive(Clone, Copy)]
struct Place {
    gain: f32,
    pan: f32,
    cut: f32,
}

const HERE: Place = Place {
    gain: 1.0,
    pan: 0.0,
    cut: OPEN,
};

/// 듣는 사람
struct Listener {
    at: Vec3,
    right: Vec3,
    zone: u16,
}

impl Listener {
    fn pan(&self, p: Vec3) -> f32 {
        let d = p - self.at;
        let len = d.x.hypot(d.z);
        if len < 0.5 {
            0.0
        } else {
            (d.x * self.right.x + d.z * self.right.z) / len * 0.7
        }
    }

    /// `far`보다 멀면 들리지 않는다
    fn place(&self, p: Vec3, far: f32) -> Place {
        let d = (p - self.at).length();
        Place {
            gain: closeness(d, 1.5, far),
            pan: self.pan(p),
            cut: air(d),
        }
    }
}

/// 지난 프레임의 상태 (바뀐 것을 찾으려고)
#[derive(Default)]
struct Seen {
    zone: Option<u16>,
    coins: Option<i64>,
    items: u32,
    notice: String,
    windows: usize,
    chat: usize,
    typing: bool,
    fish: FishState,
    race: Option<usize>,
    ball: Vec3,
    /// 바닥 물건 (구역, 번호와 자리)
    dropped: Option<(u16, Vec<(u32, Vec3)>)>,
    /// 집의 가구 수와 화분
    pieces: Option<(u16, usize)>,
    plots: Option<(u16, Vec<PlotView>)>,
    room: Option<u16>,
}

pub struct Sounds {
    /// 지금 정해진 소리 크기
    pub volumes: Volumes,
    audio: Audio,
    /// 녹음은 불러오는 동안 다른 스레드에서 푼다
    making: Receiver<Library>,
    library: Option<Library>,
    sent: Option<(Volumes, bool)>,
    walkers: HashMap<Entity, Walker>,
    seen: Seen,
    rng: Rng,
    next_call: f32,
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
                "[audio] 녹음 풀기 {:.0}ms",
                started.elapsed().as_secs_f32() * 1000.0
            );
            let _ = tx.send(library);
        });
        Some(Self::with(audio, making, volumes))
    }

    fn with(audio: Audio, making: Receiver<Library>, volumes: Volumes) -> Self {
        Self {
            volumes,
            audio,
            making,
            library: None,
            sent: None,
            walkers: HashMap::new(),
            seen: Seen::default(),
            rng: Rng::new(0x736f_756e_6473),
            next_call: 3.0,
            music: None,
            music_at: -4.0,
            turn: 0,
        }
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
            master: if muted { 0.0 } else { LIFT * v(volumes.master) },
            effects: v(volumes.effects),
            ambience: v(volumes.ambience),
            music: v(volumes.music),
        });
    }

    fn send(&self, sound: &Sound, bus: Bus, at: Place, gain: f32, pitch: f32, delay: f32) {
        let gain = at.gain * gain;
        if gain > 1e-3 {
            self.audio.send(Command::Play(Play {
                sound: sound.clone(),
                bus,
                gain,
                pan: at.pan,
                pitch,
                cut: at.cut,
                delay,
            }));
        }
    }

    /// 변주 가운데 하나를 조금씩 다른 높이로 (같은 소리가 되풀이되지 않게)
    fn one_of(&mut self, set: &[Sound], at: Place, gain: f32, pitch: f32, delay: f32) {
        let sound = &set[self.rng.index(set.len())];
        let pitch = pitch * self.rng.range(0.95, 1.05);
        self.send(sound, Bus::Effects, at, gain, pitch, delay);
    }

    /// 알림: 글로켄슈필 몇 음 (시각, 음)
    fn notes(&self, lib: &Library, notes: &[(f32, i32)], gain: f32) {
        for (delay, key) in notes {
            let (sound, pitch) = lib.note(Instrument::Bell, *key);
            self.send(sound, Bus::Effects, HERE, gain, pitch, *delay);
        }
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
        for c in cues {
            match c {
                Cue::Click => self.one_of(&lib.wood_tap, HERE, 0.22, 1.5, 0.0),
            }
        }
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
        let map = world.resource::<SharedMap>();
        let indoor = crate::is_indoor(map, zone);
        let ear = Listener {
            at,
            right: world.resource::<OrbitCamera>().right(),
            zone,
        };
        if self.seen.room != Some(zone) {
            self.seen.room = Some(zone);
            let (wet, secs) = room_of(zone);
            self.audio.send(Command::Room { wet, secs });
        }
        self.people(world, lib, map, me, &ear, &weather);
        self.changes(world, lib, &ear);
        let scene = Scene {
            hour,
            season: Season::of(day),
            rain: weather.rain,
            snow: weather.snow,
            indoor,
        };
        self.ambience(lib, &ear, &scene);
        self.calls(lib, &ear, &scene, dt);
        self.music(lib, mood_of(zone, hour, indoor), dt);
    }

    /// 사람들의 몸에서 나는 소리: 발소리, 뛰어오르기와 착지, 넘기, 앉고 일어서기, 박수
    fn people(
        &mut self,
        world: &World,
        lib: &Library,
        map: &WorldMap,
        me: Entity,
        ear: &Listener,
        weather: &terrive_shared::weather::WeatherNow,
    ) {
        let mut now = HashMap::with_capacity(self.walkers.len());
        for (e, anim, motion) in world.query2::<WalkAnim, Motion>() {
            let Some(t) = world.get::<Transform>(e) else {
                continue;
            };
            if world.get::<InZone>(e).copied().unwrap_or_default().0 != ear.zone {
                continue;
            }
            let mut from = ear.place(t.position, HEAR_STEPS);
            if e == me {
                from = HERE;
            } else if from.gain <= 0.0 {
                continue;
            } else {
                from.gain *= 0.8;
            }
            let pose = world.get::<Pose>(e).copied().unwrap_or_default();
            // 두 손은 sin(시각 × 7)이 0일 때마다 맞닿는다 (skeleton.rs의 clap)
            let mut w = Walker {
                half: (anim.phase / PI).floor() as i64,
                on_ground: motion.on_ground,
                fall: motion.vertical_speed.min(0.0),
                last: 0,
                pose,
                clap: (anim.clock * 7.0 / PI).floor() as i64,
                vaulting: motion.vault.is_some(),
            };
            let Some(before) = self.walkers.get(&e).copied() else {
                now.insert(e, w);
                continue;
            };
            w.last = before.last;
            let climbing = motion.climb != Vec3::ZERO;
            let stepped = w.half != before.half;
            let landed = w.on_ground && !before.on_ground && !climbing;
            if w.vaulting && !before.vaulting {
                self.one_of(&lib.cloth, from, 0.5, 1.1, 0.0);
                self.one_of(&lib.put_down, from, 0.2, 0.7, 0.05);
            } else if before.on_ground && !w.on_ground && motion.vertical_speed > 1.0 {
                self.one_of(&lib.cloth, from, 0.3, 1.2, 0.0);
            }
            if climbing {
                if stepped {
                    self.one_of(&lib.cloth, from, 0.25, 1.0, 0.0);
                    self.one_of(&lib.stone_walk, from, 0.14, 0.85, 0.02);
                }
            } else if landed || (stepped && w.on_ground) {
                let ground = if ear.zone == OUTDOOR {
                    ground_at(map, t.position, weather.snow > 0.4)
                } else {
                    Ground::Wood
                };
                let speed = motion.ground_speed;
                let [walk, run] = ground.steps(lib);
                let set = if speed > RUN_SPEED || landed {
                    run
                } else {
                    walk
                };
                // 방금 낸 것 말고 다른 하나
                let pick = (w.last + 1 + self.rng.index(set.len() - 1)) % set.len();
                w.last = pick;
                // 높이 떨어질수록 세게
                let hit = (-before.fall / 9.0).clamp(0.0, 1.0);
                let mut strength = step_strength(speed, motion.stance);
                if landed {
                    strength = strength.max(0.3 + 0.5 * hit);
                } else if speed < 0.4 {
                    // 제자리에서 몸을 돌리며 발을 옮긴다
                    strength = 0.1;
                }
                if motion.stance == Stance::Prone {
                    self.one_of(&lib.cloth, from, 0.35, 0.8, 0.0);
                }
                let gain = strength * ground.loudness() * self.rng.range(0.88, 1.1);
                let pitch = self.rng.range(0.94, 1.06);
                self.send(&set[pick], Bus::Effects, from, gain, pitch, 0.0);
                if landed && hit > 0.25 {
                    self.one_of(&lib.land, from, 0.7 * hit, 0.95, 0.0);
                    self.one_of(&lib.cloth, from, 0.3 * hit, 0.9, 0.02);
                }
                // 비에 젖은 바닥은 찰박거린다
                if ear.zone == OUTDOOR && weather.rain > 0.2 && ground != Ground::Sand {
                    self.one_of(&lib.wet_step, from, strength * weather.rain, 1.0, 0.0);
                }
            }
            let resting = |p: Pose| matches!(p, Pose::Sit | Pose::SitGround | Pose::Lie);
            if pose != before.pose && (resting(pose) || resting(before.pose)) {
                self.one_of(&lib.cloth, from, 0.4, 0.85, 0.1);
            }
            let clapping = anim.blend.is_some_and(|b| b.clap > 0.6);
            if clapping && w.clap != before.clap {
                self.one_of(&lib.clap, from, 0.4, 1.0, 0.0);
            }
            now.insert(e, w);
        }
        self.walkers = now;
    }

    /// 지난 프레임과 달라진 것에 소리를 붙인다
    fn changes(&mut self, world: &World, lib: &Library, ear: &Listener) {
        let zone = ear.zone;
        if let Some(before) = self.seen.zone.filter(|z| *z != zone) {
            self.one_of(&lib.door_open, HERE, 0.45, 1.0, 0.0);
            self.one_of(&lib.door_close, HERE, 0.4, 1.0, DOOR_SWING);
            if shops::is_shop(zone) || shops::is_shop(before) {
                self.one_of(&lib.shop_bell, HERE, 0.22, 1.0, 0.12);
            }
        }
        self.seen.zone = Some(zone);

        // 이미 제 소리를 낸 일에는 알림 소리를 겹치지 않는다
        let mut heard = false;
        if let Some(w) = world.try_resource::<WalletView>().filter(|w| w.known) {
            let count = w.items.iter().map(|(_, n)| n).sum();
            if let Some(coins) = self.seen.coins {
                if coins != w.coins {
                    // 큰돈이면 여러 닢
                    let many = ((coins - w.coins).abs() / 40).clamp(0, 2);
                    for i in 0..=many {
                        self.one_of(&lib.coins, HERE, 0.4, 1.0, i as f32 * 0.11);
                    }
                    heard = true;
                } else if count > self.seen.items {
                    self.one_of(&lib.pick_up, HERE, 0.4, 1.0, 0.0);
                    heard = true;
                }
            }
            self.seen.coins = Some(w.coins);
            self.seen.items = count;
        }
        heard |= self.home(world, lib, zone);
        self.dropped(world, lib, ear);
        self.fishing(world, lib);

        let notice = world
            .try_resource::<ActionState>()
            .and_then(|a| a.notice.as_ref())
            .map_or("", |n| n.0.as_str());
        if notice != self.seen.notice {
            let said = |id| {
                items::item(id).is_some_and(|d| !d.use_text.is_empty() && notice == d.use_text)
            };
            if notice.is_empty() {
            } else if said(items::COFFEE) {
                self.one_of(&lib.sip, HERE, 0.5, 1.0, 0.0);
            } else if said(items::SANDWICH) || said(items::COOKIE) {
                for i in 0..3 {
                    self.one_of(&lib.crunch, HERE, 0.45, 1.0, i as f32 * 0.42);
                }
            } else if said(items::MINNOW) {
                self.one_of(&lib.plop, HERE, 0.5, 1.0, 0.0);
            } else if said(items::FLOWERS) {
                self.one_of(&lib.leaves, HERE, 0.25, 1.1, 0.0);
            } else if !heard {
                self.notes(lib, &[(0.0, 76), (0.09, 81)], 0.13);
            }
            self.seen.notice = notice.to_string();
        }
        if let Some(w) = world.try_resource::<Windows>() {
            let count = w.open_count();
            if count > self.seen.windows {
                self.one_of(&lib.paper, HERE, 0.2, 1.1, 0.0);
            } else if count < self.seen.windows {
                self.one_of(&lib.paper, HERE, 0.15, 0.9, 0.0);
            }
            self.seen.windows = count;
        }
        if let Some(c) = world.try_resource::<ChatState>() {
            let lines = c.received();
            if lines != self.seen.chat {
                self.one_of(&lib.glass_tap, HERE, 0.2, 1.0, 0.0);
            } else if c.typing && !self.seen.typing {
                self.one_of(&lib.wood_tap, HERE, 0.18, 1.2, 0.0);
            }
            self.seen.chat = lines;
            self.seen.typing = c.typing;
        }
        if let Some(r) = world.try_resource::<crate::race::RaceView>() {
            if r.next != self.seen.race {
                match r.next {
                    Some(_) => self.notes(lib, &[(0.0, 84)], 0.25),
                    None => self.notes(lib, &[(0.0, 72), (0.12, 76), (0.24, 79), (0.4, 84)], 0.2),
                }
            }
            self.seen.race = r.next;
        }
        if let Some(b) = world.try_resource::<crate::play::BallView>() {
            let v = b.ball.velocity;
            // 갑자기 빨라지면 찬 것, 갑자기 꺾이면 벽에 맞은 것
            let jolt = (v - self.seen.ball).length();
            if zone == OUTDOOR && jolt > 2.5 {
                let from = ear.place(b.ball.position, 45.0);
                let gain = (0.2 + jolt * 0.05).min(0.8);
                self.one_of(&lib.ball, from, gain, 0.9, 0.0);
            }
            self.seen.ball = v;
        }
    }

    /// 집: 가구 놓고 치우기, 화분 돌보기. 소리를 냈으면 true
    fn home(&mut self, world: &World, lib: &Library, zone: u16) -> bool {
        let mut heard = false;
        if let Some(h) = world.try_resource::<crate::home::HomeView>()
            && h.zone == Some(zone)
        {
            let count = h.pieces.len();
            if let Some((z, before)) = self.seen.pieces
                && z == zone
                && count != before
            {
                if count > before {
                    self.one_of(&lib.put_down, HERE, 0.6, 0.6, 0.0);
                } else {
                    self.one_of(&lib.pick_up, HERE, 0.4, 0.8, 0.0);
                }
                heard = true;
            }
            self.seen.pieces = Some((zone, count));
        }
        if let Some(g) = world.try_resource::<crate::garden::GardenView>()
            && g.zone == Some(zone)
        {
            let before = self.seen.plots.take();
            if let Some((z, before)) = &before
                && *z == zone
            {
                for (a, b) in before.iter().zip(&g.plots) {
                    if b.wet && !a.wet {
                        self.one_of(&lib.pour, HERE, 0.45, 1.0, 0.0);
                        heard = true;
                    } else if a.seed != b.seed || (a.stage == Stage::Ripe && b.stage != a.stage) {
                        self.one_of(&lib.leaves, HERE, 0.4, 1.0, 0.0);
                        heard = true;
                    }
                }
            }
            self.seen.plots = match before {
                Some((z, plots)) if z == zone && plots == g.plots => Some((z, plots)),
                _ => Some((zone, g.plots.clone())),
            };
        }
        heard
    }

    /// 바닥에 물건을 내려놓거나 누가 주웠다
    fn dropped(&mut self, world: &World, lib: &Library, ear: &Listener) {
        let Some(g) = world.try_resource::<crate::ground::GroundView>() else {
            return;
        };
        let Some(zone) = g.zone.filter(|z| *z == ear.zone) else {
            return;
        };
        let same = |seen: &Vec<(u32, Vec3)>| {
            seen.len() == g.items.len() && seen.iter().zip(&g.items).all(|(a, b)| a.0 == b.id)
        };
        if let Some((z, before)) = &self.seen.dropped
            && *z == zone
            && same(before)
        {
            return;
        }
        let items: Vec<_> = g.items.iter().map(|i| (i.id, i.position)).collect();
        if let Some((z, before)) = self.seen.dropped.take()
            && z == zone
        {
            let missing = |from: &[(u32, Vec3)], of: &[(u32, Vec3)]| {
                of.iter()
                    .find(|(id, _)| !from.iter().any(|(i, _)| i == id))
                    .map(|(_, p)| ear.place(*p, 12.0))
            };
            if let Some(from) = missing(&before, &items) {
                self.one_of(&lib.put_down, from, 0.3, 0.8, 0.0);
            } else if let Some(from) = missing(&items, &before) {
                self.one_of(&lib.pick_up, from, 0.3, 1.0, 0.0);
            }
        }
        self.seen.dropped = Some((zone, items));
    }

    fn fishing(&mut self, world: &World, lib: &Library) {
        let Some(f) = world.try_resource::<crate::play::FishView>() else {
            return;
        };
        match (self.seen.fish, f.state) {
            (a, b) if a == b => {}
            // 던진다: 휙, 잠시 뒤 퐁당
            (FishState::Idle, FishState::Waiting) => {
                self.one_of(&lib.cloth, HERE, 0.35, 1.3, 0.0);
                self.one_of(&lib.plop, HERE, 0.4, 1.0, 0.45);
            }
            (_, FishState::Bite) => {
                self.one_of(&lib.splash, HERE, 0.55, 1.0, 0.0);
                self.notes(lib, &[(0.0, 84), (0.1, 84), (0.2, 89)], 0.22);
            }
            // 당긴다: 물을 가르며 끌려 나온다
            (FishState::Bite, _) => self.one_of(&lib.reel_in, HERE, 0.5, 1.0, 0.0),
            _ => {}
        }
        self.seen.fish = f.state;
    }

    /// 계속 들리는 둘레의 소리
    fn ambience(&self, lib: &Library, ear: &Listener, scene: &Scene) {
        for (slot, b) in beds(ear.at, ear.zone, scene).into_iter().enumerate() {
            let sound = match b.kind {
                Bed::Wind => &lib.wind,
                Bed::Rain => &lib.rain,
                Bed::RainWindow => &lib.rain_window,
                Bed::Sea => &lib.sea,
                Bed::Lapping => &lib.lapping,
                Bed::NightInsects => &lib.night_insects,
                Bed::Cicadas => &lib.cicadas,
                Bed::Birds => &lib.birds,
                Bed::Crowd => &lib.crowd,
                Bed::City => &lib.city,
                Bed::Typing => &lib.typing,
                Bed::Hum => &lib.hum,
                Bed::Clock => &lib.clock,
            };
            self.audio.send(Command::Loop {
                slot,
                sound: sound[0].clone(),
                bus: Bus::Ambience,
                gain: b.gain,
                pan: b.from.map_or(0.0, |p| ear.pan(p)),
                cut: b.cut,
                wide: b.from.is_none(),
            });
        }
    }

    /// 가끔 들리는 새 한 마리
    fn calls(&mut self, lib: &Library, ear: &Listener, scene: &Scene, dt: f32) {
        let sea = closeness(city::SEA_Z - ear.at.z, 4.0, 90.0);
        let awake = (5.0..19.0).contains(&scene.hour) && scene.rain < 0.3 && !scene.indoor;
        if !awake {
            return;
        }
        self.next_call -= dt;
        if self.next_call > 0.0 {
            return;
        }
        let green = greenery(ear.at);
        let set = if self.rng.chance(sea) {
            &lib.gull
        } else if scene.season == Season::Winter {
            // 겨울에는 텃새만 남는다
            &lib.tit
        } else {
            match self.rng.index(5) {
                0 | 1 => &lib.songbird,
                2 => &lib.blackbird,
                3 => &lib.tit,
                _ => &lib.titmouse,
            }
        };
        let rare = if scene.season == Season::Winter {
            2.5
        } else {
            1.0
        };
        self.next_call = self.rng.range(5.0, 16.0) * rare / green.max(sea).max(0.25);
        // 새는 늘 저만치 있다
        let from = Place {
            gain: self.rng.range(0.12, 0.34),
            pan: self.rng.range(-0.85, 0.85),
            cut: self.rng.range(5_000.0, 12_000.0),
        };
        let sound = &set[self.rng.index(set.len())];
        let pitch = self.rng.range(0.95, 1.05);
        self.send(sound, Bus::Ambience, from, 1.0, pitch, 0.0);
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
            let (sound, pitch) = lib.note(n.instrument, n.key);
            let delay = (n.at - self.music_at).max(0.0);
            let from = Place { pan, ..HERE };
            self.send(sound, Bus::Music, from, n.gain, pitch, delay);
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

/// 방마다 다른 울림: (되돌아오는 크기, 사그라드는 시간)
fn room_of(zone: u16) -> (f32, f32) {
    if zone == OUTDOOR {
        (0.0, 0.4)
    } else if zone == OFFICE {
        (0.34, 0.9)
    } else if shops::is_shop(zone) {
        (0.26, 0.55)
    } else {
        // 집: 가구와 천이 많아 짧게
        (0.2, 0.35)
    }
}

/// 둘레의 소리를 정하는 것들
struct Scene {
    hour: f64,
    season: Season,
    rain: f32,
    snow: f32,
    indoor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bed {
    Wind,
    Rain,
    RainWindow,
    Sea,
    Lapping,
    NightInsects,
    Cicadas,
    Birds,
    Crowd,
    City,
    Typing,
    Hum,
    Clock,
}

struct BedNow {
    kind: Bed,
    gain: f32,
    cut: f32,
    /// 어느 쪽에서 나는지. None이면 사방에서
    from: Option<Vec3>,
}

/// 풀과 나무가 얼마나 많은 곳인지 (0~1)
fn greenery(p: Vec3) -> f32 {
    match city::district_at(p.x, p.z) {
        District::Park => 1.0,
        District::Village => 0.85,
        District::Residential => 0.6,
        District::Beach => 0.3,
        District::Market => 0.25,
        District::Downtown => 0.2,
    }
}

/// `from`시부터 `to`시까지 1, 앞뒤 `edge`시간 동안 서서히
fn between(hour: f64, from: f64, to: f64, edge: f64) -> f32 {
    (((hour - from) / edge).min((to - hour) / edge) as f32).clamp(0.0, 1.0)
}

/// 지금 이곳에서 들리는 둘레의 소리들
fn beds(at: Vec3, zone: u16, s: &Scene) -> [BedNow; 13] {
    let out = if s.indoor { 0.0 } else { 1.0 };
    let dry = (1.0 - 1.3 * s.rain).max(0.0);
    let night = crate::environment::night_factor(s.hour);
    let lake = Vec3::new(city::LAKE_CENTER.x, 0.0, city::LAKE_CENTER.z);
    let to_lake = (at - lake).length() - city::LAKE_RADIUS;
    let to_pond = (at - POND_CENTER).length() - POND_RADIUS;
    let water = closeness(to_lake, 2.0, 35.0).max(closeness(to_pond, 1.0, 14.0));
    let to_sea = (city::SEA_Z - at.z).max(0.0);
    let sea = closeness(to_sea, 4.0, 150.0);
    let green = greenery(at);
    let daytime = between(s.hour, 6.5, 21.5, 2.0);
    // 광장과 상가는 낮에, 축제 때는 더 북적인다
    let plaza = closeness(at.x.hypot(at.z), 8.0, 45.0);
    let district = city::district_at(at.x, at.z);
    let busy = match district {
        District::Market => 0.32,
        District::Downtown => 0.3,
        _ => plaza * 0.22,
    };
    let festival = if play::festival_on(s.hour) {
        plaza * 0.9
    } else {
        0.0
    };
    let crowd = if s.indoor {
        if zone == OFFICE { 0.2 * daytime } else { 0.0 }
    } else {
        (busy * daytime).max(festival) * (1.0 - 0.6 * s.rain)
    };
    let traffic = match district {
        District::Downtown => 0.5,
        District::Market => 0.35,
        District::Residential => 0.16,
        District::Beach => 0.1,
        District::Village | District::Park => 0.06,
    } * (0.45 + 0.55 * daytime);
    let insects = match s.season {
        Season::Spring => 0.35,
        Season::Summer => 0.8,
        Season::Autumn => 1.0,
        Season::Winter => 0.0,
    };
    let summer = if s.season == Season::Summer { 1.0 } else { 0.0 };
    let singing = match s.season {
        Season::Spring => 1.0,
        Season::Summer => 0.6,
        Season::Autumn => 0.45,
        Season::Winter => 0.0,
    };
    // 새벽에 가장 요란하다
    let dawn = between(s.hour, 4.8, 9.0, 1.0);
    let birds = between(s.hour, 5.0, 18.8, 0.7) * (0.6 + 0.4 * dawn);
    let home = map::is_home(zone);
    let bed = |kind, gain: f32| BedNow {
        kind,
        gain,
        cut: OPEN,
        from: None,
    };
    [
        BedNow {
            cut: 3_500.0 + 5_000.0 * green,
            ..bed(
                Bed::Wind,
                out * (0.16 + 0.1 * green + 0.35 * s.rain.max(s.snow)),
            )
        },
        bed(Bed::Rain, out * 1.1 * s.rain),
        // 실내에서는 비가 창을 두드린다
        bed(Bed::RainWindow, (1.0 - out) * 0.5 * s.rain),
        BedNow {
            // 멀리서는 우르릉거리는 낮은 소리만
            cut: 900.0 + 15_000.0 * closeness(to_sea, 8.0, 90.0),
            from: Some(Vec3::new(at.x, 0.0, city::SEA_Z + 5.0)),
            ..bed(Bed::Sea, out * 1.1 * sea)
        },
        BedNow {
            from: Some(if to_lake < to_pond { lake } else { POND_CENTER }),
            ..bed(Bed::Lapping, out * 0.55 * water)
        },
        bed(Bed::NightInsects, out * 0.5 * night * insects * green * dry),
        bed(
            Bed::Cicadas,
            out * 0.4 * summer * between(s.hour, 7.0, 19.0, 1.5) * green * dry,
        ),
        bed(Bed::Birds, out * 0.4 * birds * singing * green * dry),
        bed(Bed::Crowd, crowd),
        BedNow {
            // 벽 너머로는 낮은 웅웅거림만 남는다
            cut: if s.indoor { 350.0 } else { OPEN },
            ..bed(Bed::City, traffic * if s.indoor { 0.5 } else { 1.0 })
        },
        bed(
            Bed::Typing,
            if zone == OFFICE { 0.3 * daytime } else { 0.0 },
        ),
        bed(
            Bed::Hum,
            if !s.indoor {
                0.0
            } else if home {
                0.08
            } else {
                0.16
            },
        ),
        bed(Bed::Clock, if home { 0.2 } else { 0.0 }),
    ]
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

    fn scene(hour: f64, season: Season, rain: f32, indoor: bool) -> Scene {
        Scene {
            hour,
            season,
            rain,
            snow: 0.0,
            indoor,
        }
    }

    fn gain(at: Vec3, zone: u16, s: &Scene, kind: Bed) -> f32 {
        beds(at, zone, s)
            .into_iter()
            .find(|b| b.kind == kind)
            .map_or(0.0, |b| b.gain)
    }

    const PARK: Vec3 = Vec3::new(-352.0, 0.0, 150.0);

    #[test]
    fn ground_matches_the_map() {
        let map = WorldMap::build();
        let at = |x: f32, z: f32| ground_at(&map, Vec3::new(x, 0.0, z), false);
        assert_eq!(at(0.0, 0.0), Ground::Stone);
        assert_eq!(at(20.0, 30.0), Ground::Grass);
        assert_eq!(at(0.0, 420.0), Ground::Sand);
        assert_eq!(at(4.0, -80.0), Ground::Stone);
        let snowy = |x: f32, z: f32| ground_at(&map, Vec3::new(x, 0.0, z), true);
        assert_eq!(snowy(20.0, 30.0), Ground::Snow);
        assert_eq!(
            ground_at(&map, Vec3::new(20.0, 6.0, 30.0), true),
            Ground::Stone,
            "지붕 위"
        );
        // 도심도 길과 건물 둘레만 돌이고 나머지는 풀이다
        let (mut stone, mut grass) = (0, 0);
        for i in 0..200 {
            for j in 0..200 {
                let (x, z) = (-450.0 + i as f32 * 4.5, -450.0 + j as f32 * 4.2);
                if city::district_at(x, z) != District::Downtown {
                    continue;
                }
                match at(x, z) {
                    Ground::Stone => stone += 1,
                    Ground::Grass => grass += 1,
                    other => panic!("도심에 {other:?}"),
                }
            }
        }
        assert!(stone > 100 && grass > 100, "{stone} {grass}");
        // 차도 한가운데와 보도는 언제나 돌
        for s in &map.streets {
            let c = s.center();
            if c.z < city::BEACH_Z - 1.0 {
                assert_eq!(at(c.x, c.z), Ground::Stone, "{c:?}");
            }
        }
    }

    #[test]
    fn nature_follows_season_and_weather() {
        use Season::*;
        let noon = |season| {
            gain(
                PARK,
                OUTDOOR,
                &scene(13.0, season, 0.0, false),
                Bed::Cicadas,
            )
        };
        assert!(noon(Summer) > 0.2);
        assert!([Spring, Autumn, Winter].into_iter().all(|s| noon(s) == 0.0));
        let late = |season, rain| {
            gain(
                PARK,
                OUTDOOR,
                &scene(23.0, season, rain, false),
                Bed::NightInsects,
            )
        };
        assert!(late(Autumn, 0.0) > 0.3);
        assert_eq!(late(Winter, 0.0), 0.0);
        assert_eq!(late(Autumn, 1.0), 0.0, "비가 오면 벌레가 울지 않는다");
        let birds =
            |hour, season| gain(PARK, OUTDOOR, &scene(hour, season, 0.0, false), Bed::Birds);
        assert!(birds(7.0, Spring) > birds(14.0, Spring));
        assert_eq!(birds(23.0, Spring), 0.0);
        assert_eq!(birds(9.0, Winter), 0.0);
    }

    #[test]
    fn walls_keep_the_outside_out() {
        let rainy = scene(13.0, Season::Summer, 1.0, true);
        for b in beds(Vec3::ZERO, OFFICE, &rainy) {
            let inside = matches!(
                b.kind,
                Bed::RainWindow | Bed::Crowd | Bed::City | Bed::Typing | Bed::Hum
            );
            assert_eq!(b.gain > 0.0, inside, "{:?} {}", b.kind, b.gain);
            if b.kind == Bed::City {
                assert!(b.cut < 1000.0);
            }
        }
        assert_eq!(room_of(OUTDOOR).0, 0.0);
        assert!(room_of(OFFICE).1 > room_of(map::home_zone_of(1)).1);
    }

    #[test]
    fn far_sounds_are_quiet_and_dull() {
        let ear = Listener {
            at: Vec3::ZERO,
            right: Vec3::X,
            zone: OUTDOOR,
        };
        let near = ear.place(Vec3::new(2.0, 0.0, 0.0), HEAR_STEPS);
        let far = ear.place(Vec3::new(-12.0, 0.0, 0.0), HEAR_STEPS);
        assert!(near.gain > far.gain * 4.0 && near.cut > far.cut * 2.0);
        assert!(near.pan > 0.5 && far.pan < -0.5);
        assert_eq!(ear.place(Vec3::X * 40.0, HEAR_STEPS).gain, 0.0);
    }

    #[test]
    fn faster_steps_are_louder_and_sneaking_is_quiet() {
        let s = |v, stance| step_strength(v, stance);
        assert!(s(1.4, Stance::Stand) < s(4.5, Stance::Stand));
        assert!(s(4.5, Stance::Stand) < s(7.0, Stance::Stand));
        assert!(s(1.4, Stance::Crouch) < s(1.4, Stance::Stand) * 0.5);
        assert!(s(12.0, Stance::Stand) < 0.8);
    }

    /// 게임을 스피커 없이 돌려 들리는 그대로 받는다
    struct Stage {
        world: World,
        mixer: terrive_audio::Mixer,
        me: Entity,
    }

    impl Stage {
        fn new(day: u64, hour: f64, zone: u16, at: Vec3, volumes: Volumes) -> Self {
            let (audio, mixer) = Audio::offline();
            let (tx, making) = channel();
            tx.send(Library::build()).unwrap();
            let mut sounds = Sounds::with(audio, making, volumes);
            sounds.set_volumes(volumes, false);
            let mut world = World::new();
            let mut clock = WorldClock::new(hour, 0.0);
            clock.set(day, hour * 3600.0);
            world.insert_resource(clock);
            world.insert_resource(WorldMap::shared());
            world.insert_resource(OrbitCamera::new());
            world.insert_resource(sounds);
            let me = world.spawn();
            world.insert(me, LocalPlayer);
            world.insert(me, Transform::at(at));
            world.insert(me, InZone(zone));
            world.insert(me, WalkAnim::default());
            world.insert(
                me,
                Motion {
                    on_ground: true,
                    ..Default::default()
                },
            );
            Self { world, mixer, me }
        }

        /// 이 속력으로 걸으며 `secs`초 동안 들리는 것
        fn hear(&mut self, speed: f32, secs: f32) -> Vec<[f32; 2]> {
            let mut out = Vec::new();
            for _ in 0..(secs * 60.0) as usize {
                self.world.get_mut::<Motion>(self.me).unwrap().ground_speed = speed;
                // 한 걸음은 빠를수록 넓다
                let stride = 0.45 + 0.13 * speed;
                self.world.get_mut::<WalkAnim>(self.me).unwrap().phase +=
                    PI * speed / stride / 60.0;
                sound_system(&mut self.world, 1.0 / 60.0);
                self.mixer.receive();
                out.extend((0..735).map(|_| self.mixer.next_frame()));
            }
            out
        }
    }

    const ONLY_STEPS: Volumes = Volumes {
        master: 100,
        effects: 100,
        ambience: 0,
        music: 0,
    };

    fn rms(s: &[[f32; 2]]) -> f32 {
        (s.iter().map(|[l, r]| l * l + r * r).sum::<f32>() / (2 * s.len()) as f32).sqrt()
    }

    fn peak(s: &[[f32; 2]]) -> f32 {
        s.iter().flatten().fold(0.0, |m, v| m.max(v.abs()))
    }

    /// 비가 이만큼 오는 (날, 시각)
    fn when(season: Season, hours: std::ops::Range<u32>, rain: std::ops::Range<f32>) -> (u64, f64) {
        (0..400u64)
            .filter(|d| Season::of(*d) == season)
            .flat_map(|d| hours.clone().map(move |h| (d, h as f64)))
            .find(|(d, h)| {
                let w = weather_at(*d, *h);
                rain.contains(&w.rain) && w.snow == 0.0
            })
            .expect("그런 날이 없다")
    }

    #[test]
    fn steps_are_heard_and_stop_with_the_feet() {
        let (day, hour) = when(Season::Spring, 10..16, 0.0..0.01);
        let mut s = Stage::new(day, hour, OUTDOOR, Vec3::new(0.0, 0.0, 3.0), ONLY_STEPS);
        s.hear(0.0, 0.5);
        assert_eq!(peak(&s.hear(0.0, 0.5)), 0.0, "서 있으면 조용하다");
        let walk = s.hear(1.4, 3.0);
        let run = s.hear(5.5, 3.0);
        assert!(rms(&walk) > 0.004, "{}", rms(&walk));
        assert!(rms(&run) > rms(&walk) * 1.5);
        assert!(peak(&run) < 0.95, "찢어지지 않는다: {}", peak(&run));
        s.hear(0.0, 1.5);
        assert!(peak(&s.hear(0.0, 0.5)) < 1e-3);
    }

    /// 여러 장면의 소리를 파일로 (`TERRIVE_SOUND_DIR`에 `이름.f32`, 두 줄 44.1kHz)
    #[test]
    #[ignore = "귀나 그림으로 확인할 때만"]
    fn record_scenes() {
        let dir = std::env::var("TERRIVE_SOUND_DIR").expect("TERRIVE_SOUND_DIR");
        let dry = when(Season::Spring, 9..12, 0.0..0.01);
        let summer = when(Season::Summer, 12..16, 0.0..0.01);
        let wet = when(Season::Summer, 12..16, 0.9..1.1);
        let night = when(Season::Autumn, 22..24, 0.0..0.01);
        let square = Vec3::new(0.0, 0.0, 3.0);
        let grass = Vec3::new(20.0, 0.0, 30.0);
        let sand = Vec3::new(0.0, 0.0, 420.0);
        let home = map::home_zone_of(1);
        let all = Volumes {
            music: 0,
            ..Volumes::default()
        };
        let music = Volumes {
            effects: 0,
            ambience: 0,
            ..Volumes::default()
        };
        let scenes = [
            ("square_walk", dry, OUTDOOR, square, 1.4, all),
            ("square_run", dry, OUTDOOR, square, 5.5, all),
            ("grass_walk", dry, OUTDOOR, grass, 1.4, all),
            ("beach_walk", dry, OUTDOOR, sand, 1.4, all),
            ("park_summer", summer, OUTDOOR, PARK, 1.4, all),
            ("park_night", night, OUTDOOR, PARK, 1.4, all),
            ("rain_walk", wet, OUTDOOR, square, 1.4, all),
            ("rain_home", wet, home, Vec3::ZERO, 1.4, all),
            ("office", dry, OFFICE, Vec3::ZERO, 1.4, all),
            ("music", dry, OUTDOOR, square, 0.0, music),
        ];
        std::thread::scope(|scope| {
            for chunk in scenes.chunks(4) {
                let jobs: Vec<_> = chunk
                    .iter()
                    .map(|(name, (day, hour), zone, at, speed, volumes)| {
                        let dir = &dir;
                        scope.spawn(move || {
                            let mut s = Stage::new(*day, *hour, *zone, *at, *volumes);
                            s.hear(0.0, 3.0);
                            if *name == "music" {
                                s.hear(0.0, 4.0);
                            }
                            let still = s.hear(0.0, 4.0);
                            let moving = s.hear(*speed, 8.0);
                            println!(
                                "{name:12} 가만히 {:.4}  움직일 때 {:.4}  꼭대기 {:.2}",
                                rms(&still),
                                rms(&moving),
                                peak(&moving)
                            );
                            let bytes: Vec<u8> = still
                                .iter()
                                .chain(&moving)
                                .flatten()
                                .flat_map(|v| v.to_le_bytes())
                                .collect();
                            std::fs::write(format!("{dir}/{name}.f32"), bytes).unwrap();
                        })
                    })
                    .collect();
                for j in jobs {
                    j.join().unwrap();
                }
            }
        });
    }
}
