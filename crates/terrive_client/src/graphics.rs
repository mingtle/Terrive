//! 화면·화질·소리 설정: 화면 모드, 창 크기, 밝기, 3D 해상도, 프레임 지키기, 그림자, 후처리, 프레임 상한.
//!
//! 메뉴의 설정(`menu.rs`)에서 바꾸고 `graphics.txt`에 저장한다. MSAA만 다시 켤 때 적용되고 나머지는 바로 바뀐다.

use std::path::PathBuf;

use terrive_platform::DisplayMode;
use terrive_render::Quality;

use crate::sounds::Volumes;

/// 창 모드일 때 창 크기 (실제 픽셀)
const WINDOW_SIZES: [(u32, u32); 5] = [
    (1280, 720),
    (1600, 900),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];
const DISPLAY_MODES: [DisplayMode; 3] = [
    DisplayMode::Windowed,
    DisplayMode::Borderless,
    DisplayMode::Fullscreen,
];

const MSAA: [u32; 3] = [1, 2, 4];
/// 프레임 상한 (0 = 화면 주사율)
const FPS: [u32; 6] = [30, 60, 90, 120, 144, 0];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Graphics {
    pub display: DisplayMode,
    /// 창 모드일 때 창 크기
    pub window_size: (u32, u32),
    pub render_scale: f32,
    pub msaa: u32,
    /// 3D 해상도를 저절로 낮춰 프레임을 지키기: 0 끔, 1 균형(60 가까이), 2 부드러움 먼저(화면 주사율)
    pub auto_scale: u8,
    /// 0 끔, 1 보통, 2 부드럽게
    pub shadows: u8,
    pub detail: bool,
    pub grass: f32,
    /// 나무·물건을 자세히 그리는 거리 배율
    pub view: f32,
    pub bloom: bool,
    pub corners: bool,
    pub rays: bool,
    pub far_blur: bool,
    /// 화면 밝기 (1 = 기본)와 또렷하게 (0~1)
    pub brightness: f32,
    pub sharpness: f32,
    /// 프레임 상한 (0 = 화면 주사율)
    pub fps_cap: u32,
    pub vsync: bool,
    pub show_fps: bool,
    pub volumes: Volumes,
}

impl Default for Graphics {
    fn default() -> Self {
        Preset::High.apply(Graphics {
            display: DisplayMode::Windowed,
            window_size: (1600, 900),
            render_scale: 1.0,
            msaa: 4,
            auto_scale: 2,
            shadows: 2,
            detail: true,
            grass: 1.0,
            view: 1.0,
            bloom: true,
            corners: true,
            rays: true,
            far_blur: true,
            brightness: 1.0,
            sharpness: 0.0,
            fps_cap: 0,
            vsync: true,
            show_fps: false,
            volumes: Volumes::default(),
        })
    }
}

/// 한 번에 고르기
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Low,
    Medium,
    High,
}

impl Preset {
    const ALL: [Preset; 3] = [Preset::Low, Preset::Medium, Preset::High];

    fn name(self) -> &'static str {
        match self {
            Preset::Low => "낮음",
            Preset::Medium => "보통",
            Preset::High => "높음",
        }
    }

    /// 화면 모드·창 크기·프레임·밝기는 그대로 두고 나머지를 바꾼다
    fn apply(self, g: Graphics) -> Graphics {
        let (render_scale, msaa, shadows, grass, view) = match self {
            Preset::Low => (0.75, 1, 0, 0.5, 0.6),
            Preset::Medium => (0.85, 2, 1, 0.75, 0.8),
            Preset::High => (1.0, 4, 2, 1.0, 1.0),
        };
        Graphics {
            render_scale,
            msaa,
            shadows,
            grass,
            view,
            detail: self == Preset::High,
            bloom: true,
            corners: self != Preset::Low,
            rays: self != Preset::Low,
            far_blur: self == Preset::High,
            ..g
        }
    }
}

/// 설정 줄
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Display,
    WindowSize,
    Brightness,
    Sharpness,
    Preset,
    Scale,
    AutoScale,
    Msaa,
    Shadows,
    Detail,
    Grass,
    View,
    Bloom,
    Corners,
    Rays,
    FarBlur,
    Fps,
    Vsync,
    ShowFps,
    Master,
    Effects,
    Ambience,
    Music,
}

impl Setting {
    /// 화면 쪽에 보일 것
    pub const SCREEN: [Setting; 7] = [
        Setting::Display,
        Setting::WindowSize,
        Setting::Brightness,
        Setting::Sharpness,
        Setting::Fps,
        Setting::Vsync,
        Setting::ShowFps,
    ];
    /// 그래픽 쪽에 보일 것
    pub const PICTURE: [Setting; 12] = [
        Setting::Preset,
        Setting::Scale,
        Setting::AutoScale,
        Setting::Msaa,
        Setting::Shadows,
        Setting::Corners,
        Setting::Rays,
        Setting::Bloom,
        Setting::Grass,
        Setting::View,
        Setting::Detail,
        Setting::FarBlur,
    ];
    pub const SOUND: [Setting; 4] = [
        Setting::Master,
        Setting::Effects,
        Setting::Ambience,
        Setting::Music,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Setting::Display => "화면 모드",
            Setting::WindowSize => "창 크기",
            Setting::Brightness => "화면 밝기",
            Setting::Sharpness => "또렷하게",
            Setting::Preset => "화질 한 번에 고르기",
            Setting::Scale => "3D 해상도",
            Setting::AutoScale => "프레임 지키기",
            Setting::Msaa => "계단 현상 줄이기",
            Setting::Shadows => "그림자",
            Setting::Detail => "땅 입체 무늬",
            Setting::Grass => "풀이 보이는 거리",
            Setting::View => "자세히 보이는 거리",
            Setting::Bloom => "빛 번짐",
            Setting::Corners => "구석 그늘",
            Setting::Rays => "햇살 줄기",
            Setting::FarBlur => "먼 곳 흐리기",
            Setting::Fps => "프레임 상한",
            Setting::Vsync => "수직 동기화",
            Setting::ShowFps => "프레임 수 보이기",
            Setting::Master => "전체 소리",
            Setting::Effects => "효과음 (발소리·단추)",
            Setting::Ambience => "자연 소리 (바람·새·파도)",
            Setting::Music => "배경 음악",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Setting::Display => {
                "창 모드, 테두리 없는 창, 전체 화면 가운데 골라요. F11로도 바뀌어요."
            }
            Setting::WindowSize => "창 모드일 때의 크기예요.",
            Setting::Brightness => "어두운 방에서는 낮추고, 밝은 곳에서는 높여 보세요.",
            Setting::Sharpness => "윤곽을 살짝 세워요. 3D 해상도를 낮췄을 때 특히 좋아요.",
            Setting::Preset => "아래 화질 설정을 한꺼번에 바꿔요.",
            Setting::Scale => "낮추면 훨씬 가벼워져요. 글자와 단추는 늘 또렷해요.",
            Setting::AutoScale => {
                "그래픽 카드가 버거우면 3D 해상도를 잠깐 낮춰 움직임을 부드럽게 지켜요."
            }
            Setting::Msaa => "비스듬한 선을 매끈하게 해요. 게임을 다시 켜면 적용돼요.",
            Setting::Shadows => "'부드럽게'는 가장자리가 곱고, '보통'은 가벼워요.",
            Setting::Detail => "보도블록과 자갈의 깊이를 살려요.",
            Setting::Grass => "풀잎을 그리는 거리예요. 낮추면 가벼워져요.",
            Setting::View => "나무와 물건을 자세히 그리는 거리예요.",
            Setting::Bloom => "등불과 햇빛이 은은하게 번져요.",
            Setting::Corners => "벽과 바닥이 만나는 곳을 어둡게 해 입체감을 살려요.",
            Setting::Rays => "해를 볼 때 나무와 건물 사이로 빛줄기가 보여요.",
            Setting::FarBlur => "멀리 있는 것을 사진처럼 살짝 흐려요.",
            Setting::Fps => "노트북이 뜨거우면 낮춰 보세요.",
            Setting::Vsync => "끄면 반응이 조금 빨라지지만 화면이 갈라져 보일 수 있어요.",
            Setting::ShowFps => "화면 오른쪽 위에 지금 프레임 수를 보여 줘요.",
            Setting::Master => "모든 소리의 크기예요.",
            Setting::Effects => "발소리, 단추, 줍는 소리의 크기예요.",
            Setting::Ambience => "바람, 새, 파도, 빗소리의 크기예요.",
            Setting::Music => "음악의 크기예요.",
        }
    }

    #[cfg(test)]
    fn all() -> impl Iterator<Item = Setting> {
        let pictures = Self::SCREEN.into_iter().chain(Self::PICTURE);
        pictures.chain(Self::SOUND)
    }

    /// 몇 가지 가운데 고르는 것이면 그 이름들 (막대면 빈 목록)
    pub fn options(self) -> &'static [&'static str] {
        match self {
            Setting::Display => &["창 모드", "테두리 없는 창", "전체 화면"],
            Setting::WindowSize => &[
                "1280×720",
                "1600×900",
                "1920×1080",
                "2560×1440",
                "3840×2160",
            ],
            Setting::Preset => &["낮음", "보통", "높음"],
            Setting::AutoScale => &AUTO,
            Setting::Msaa => &["끔", "2배", "4배"],
            Setting::Shadows => &SHADOWS,
            Setting::Fps => &["30", "60", "90", "120", "144", "주사율"],
            Setting::Detail
            | Setting::Bloom
            | Setting::Corners
            | Setting::Rays
            | Setting::FarBlur
            | Setting::Vsync
            | Setting::ShowFps => &["끔", "켬"],
            _ => &[],
        }
    }

    /// 그래픽 카드에 주는 부담 (1 가벼움 ~ 3 큼). 화질과 상관없으면 None
    pub fn load(self) -> Option<u8> {
        Some(match self {
            Setting::Preset | Setting::Scale => 3,
            Setting::Msaa
            | Setting::Shadows
            | Setting::Corners
            | Setting::Grass
            | Setting::View => 2,
            Setting::Detail | Setting::Bloom | Setting::Rays | Setting::FarBlur => 1,
            _ => return None,
        })
    }

    /// 가로 막대로 고르는 것이면 (가장 작은 값, 가장 큰 값, 한 칸)
    pub fn slides(self) -> Option<(f32, f32, f32)> {
        Some(match self {
            Setting::Scale => (0.5, 1.0, 0.01),
            Setting::Grass => (0.4, 1.0, 0.05),
            Setting::View => (0.5, 1.5, 0.05),
            Setting::Brightness => (0.7, 1.3, 0.01),
            Setting::Sharpness => (0.0, 1.0, 0.05),
            Setting::Master | Setting::Effects | Setting::Ambience | Setting::Music => {
                (0.0, 100.0, 1.0)
            }
            _ => return None,
        })
    }
}

fn display_name(m: DisplayMode) -> &'static str {
    match m {
        DisplayMode::Windowed => "창 모드",
        DisplayMode::Borderless => "테두리 없는 창",
        DisplayMode::Fullscreen => "전체 화면",
    }
}

fn display_key(m: DisplayMode) -> &'static str {
    match m {
        DisplayMode::Windowed => "windowed",
        DisplayMode::Borderless => "borderless",
        DisplayMode::Fullscreen => "fullscreen",
    }
}

/// 목록에서 지금 값의 다음(앞) 값
fn cycle<T: Copy + PartialEq>(list: &[T], now: T, dir: i32, near: impl Fn(T, T) -> bool) -> T {
    let i = list
        .iter()
        .position(|v| near(*v, now))
        .unwrap_or(list.len() - 1) as i32;
    let n = list.len() as i32;
    list[((i + dir).rem_euclid(n)) as usize]
}

const AUTO: [&str; 3] = ["끔", "균형", "부드러움 먼저"];
const SHADOWS: [&str; 3] = ["끔", "보통", "부드럽게"];

impl Graphics {
    pub fn quality(self) -> Quality {
        Quality {
            render_scale: self.render_scale,
            shadows: self.shadows > 0,
            soft_shadows: self.shadows > 1,
            detail: self.detail,
            grass: self.grass,
            view: self.view,
            bloom: self.bloom,
            corners: self.corners,
            rays: self.rays,
            far_blur: self.far_blur,
            brightness: self.brightness,
            sharpness: self.sharpness,
        }
    }

    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.apply(*self) == *self)
    }

    /// `Setting::options` 가운데 지금 고른 자리 (어느 것도 아니면 None)
    pub fn option(&self, s: Setting) -> Option<usize> {
        let at = |b: bool| Some(b as usize);
        match s {
            Setting::Display => DISPLAY_MODES.iter().position(|m| *m == self.display),
            Setting::WindowSize => WINDOW_SIZES.iter().position(|m| *m == self.window_size),
            Setting::Preset => {
                let now = self.preset();
                Preset::ALL.iter().position(|p| Some(*p) == now)
            }
            Setting::AutoScale => Some(self.auto_scale.min(2) as usize),
            Setting::Msaa => MSAA.iter().position(|m| *m == self.msaa),
            Setting::Shadows => Some(self.shadows.min(2) as usize),
            Setting::Fps => FPS.iter().position(|m| *m == self.fps_cap),
            Setting::Detail => at(self.detail),
            Setting::Bloom => at(self.bloom),
            Setting::Corners => at(self.corners),
            Setting::Rays => at(self.rays),
            Setting::FarBlur => at(self.far_blur),
            Setting::Vsync => at(self.vsync),
            Setting::ShowFps => at(self.show_fps),
            _ => None,
        }
    }

    /// `Setting::options`의 한 자리를 고른다
    pub fn choose(&mut self, s: Setting, i: usize) {
        if i >= s.options().len() {
            return;
        }
        match s {
            Setting::Display => self.display = DISPLAY_MODES[i],
            Setting::WindowSize => self.window_size = WINDOW_SIZES[i],
            Setting::Preset => *self = Preset::ALL[i].apply(*self),
            Setting::AutoScale => self.auto_scale = i as u8,
            Setting::Msaa => self.msaa = MSAA[i],
            Setting::Shadows => self.shadows = i as u8,
            Setting::Fps => self.fps_cap = FPS[i],
            _ if self.option(s) != Some(i) => self.step(s, 1),
            _ => {}
        }
    }

    /// 메뉴에 보일 값. `msaa_now`: 지금 쓰는 MSAA (다르면 "다시 켜면 적용")
    pub fn value(&self, s: Setting, msaa_now: u32) -> String {
        let on = |b: bool| if b { "켬" } else { "끔" }.to_string();
        match s {
            Setting::Display => display_name(self.display).to_string(),
            Setting::WindowSize => {
                let (w, h) = self.window_size;
                if self.display == DisplayMode::Windowed {
                    format!("{w} × {h}")
                } else {
                    format!("{w} × {h} (창 모드에서)")
                }
            }
            Setting::Preset => self.preset().map_or("직접 고름", |p| p.name()).to_string(),
            Setting::Scale
            | Setting::Grass
            | Setting::View
            | Setting::Brightness
            | Setting::Sharpness => format!("{:.0}%", self.amount(s) * 100.0),
            Setting::AutoScale => AUTO[self.auto_scale.min(2) as usize].to_string(),
            Setting::Msaa => {
                let v = if self.msaa <= 1 {
                    "끔".to_string()
                } else {
                    format!("{}배", self.msaa)
                };
                if self.msaa != msaa_now {
                    format!("{v} (다시 켜면 적용)")
                } else {
                    v
                }
            }
            Setting::Shadows => SHADOWS[self.shadows.min(2) as usize].to_string(),
            Setting::Detail => on(self.detail),
            Setting::Bloom => on(self.bloom),
            Setting::Corners => on(self.corners),
            Setting::Rays => on(self.rays),
            Setting::FarBlur => on(self.far_blur),
            Setting::Vsync => on(self.vsync),
            Setting::ShowFps => on(self.show_fps),
            Setting::Fps => match self.fps_cap {
                0 => "화면 주사율".to_string(),
                n => format!("{n}"),
            },
            Setting::Master | Setting::Effects | Setting::Ambience | Setting::Music => {
                match self.volumes.of(s) {
                    0 => "끔".to_string(),
                    v => format!("{v}%"),
                }
            }
        }
    }

    /// 값을 바꾼다 (dir: -1 앞으로, 1 다음으로)
    pub fn step(&mut self, s: Setting, dir: i32) {
        match s {
            Setting::Display => {
                self.display = cycle(&DISPLAY_MODES, self.display, dir, |a, b| a == b)
            }
            Setting::WindowSize => {
                self.window_size = cycle(&WINDOW_SIZES, self.window_size, dir, |a, b| a == b)
            }
            Setting::Preset => {
                let now = self.preset().unwrap_or(Preset::Medium);
                let next = cycle(&Preset::ALL, now, dir, |a, b| a == b);
                *self = next.apply(*self);
            }
            Setting::AutoScale => {
                self.auto_scale = cycle(&[0, 1, 2], self.auto_scale, dir, |a, b| a == b)
            }
            Setting::Msaa => self.msaa = cycle(&MSAA, self.msaa, dir, |a, b| a == b),
            Setting::Shadows => self.shadows = cycle(&[0, 1, 2], self.shadows, dir, |a, b| a == b),
            Setting::Detail => self.detail = !self.detail,
            Setting::Bloom => self.bloom = !self.bloom,
            Setting::Corners => self.corners = !self.corners,
            Setting::Rays => self.rays = !self.rays,
            Setting::FarBlur => self.far_blur = !self.far_blur,
            Setting::Vsync => self.vsync = !self.vsync,
            Setting::ShowFps => self.show_fps = !self.show_fps,
            Setting::Fps => self.fps_cap = cycle(&FPS, self.fps_cap, dir, |a, b| a == b),
            Setting::Scale
            | Setting::Grass
            | Setting::View
            | Setting::Brightness
            | Setting::Sharpness
            | Setting::Master
            | Setting::Effects
            | Setting::Ambience
            | Setting::Music => {
                let (lo, hi, _) = s.slides().expect("막대 설정");
                self.put(s, self.amount(s) + (hi - lo) * 0.05 * dir as f32);
            }
        }
    }

    /// 가로 막대 설정의 지금 값
    pub fn amount(&self, s: Setting) -> f32 {
        match s {
            Setting::Scale => self.render_scale,
            Setting::Grass => self.grass,
            Setting::View => self.view,
            Setting::Brightness => self.brightness,
            Setting::Sharpness => self.sharpness,
            _ => self.volumes.of(s) as f32,
        }
    }

    /// 가로 막대 설정을 이 값으로 (칸에 맞춘다)
    pub fn put(&mut self, s: Setting, v: f32) {
        let Some((lo, hi, step)) = s.slides() else {
            return;
        };
        let v = ((v / step).round() * step).clamp(lo, hi);
        match s {
            Setting::Scale => self.render_scale = v,
            Setting::Grass => self.grass = v,
            Setting::View => self.view = v,
            Setting::Brightness => self.brightness = v,
            Setting::Sharpness => self.sharpness = v,
            _ => {
                if let Some(x) = self.volumes.of_mut(s) {
                    *x = v as u8;
                }
            }
        }
    }

    /// 이 설정을 기본값으로
    pub fn reset(&mut self, s: Setting) {
        let d = Graphics::default();
        match s {
            Setting::Display => self.display = d.display,
            Setting::WindowSize => self.window_size = d.window_size,
            Setting::Preset => *self = Preset::High.apply(*self),
            Setting::AutoScale => self.auto_scale = d.auto_scale,
            Setting::Msaa => self.msaa = d.msaa,
            Setting::Shadows => self.shadows = d.shadows,
            Setting::Detail => self.detail = d.detail,
            Setting::Bloom => self.bloom = d.bloom,
            Setting::Corners => self.corners = d.corners,
            Setting::Rays => self.rays = d.rays,
            Setting::FarBlur => self.far_blur = d.far_blur,
            Setting::Fps => self.fps_cap = d.fps_cap,
            Setting::Vsync => self.vsync = d.vsync,
            Setting::ShowFps => self.show_fps = d.show_fps,
            _ => self.put(s, d.amount(s)),
        }
    }

    pub fn to_text(self) -> String {
        let lines = [
            "# Terrive 화면·화질 설정 (게임 안 메뉴에서 바꿀 수 있다)".to_string(),
            format!("display={}", display_key(self.display)),
            format!("window={}x{}", self.window_size.0, self.window_size.1),
            format!("render_scale={:.2}", self.render_scale),
            format!("msaa={}", self.msaa),
            format!("shadows={}", self.shadows),
            format!("detail={}", self.detail),
            format!("grass={:.2}", self.grass),
            format!("view={:.2}", self.view),
            format!("auto_scale={}", self.auto_scale),
            format!("bloom={}", self.bloom),
            format!("corners={}", self.corners),
            format!("rays={}", self.rays),
            format!("far_blur={}", self.far_blur),
            format!("brightness={:.2}", self.brightness),
            format!("sharpness={:.2}", self.sharpness),
            format!("fps_cap={}", self.fps_cap),
            format!("vsync={}", self.vsync),
            format!("show_fps={}", self.show_fps),
            format!("sound={}", self.volumes.to_text()),
        ];
        lines.join("\n") + "\n"
    }

    /// 읽을 수 없는 줄은 건너뛰고 기본값을 쓴다
    pub fn from_text(text: &str) -> Graphics {
        let mut g = Graphics::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "display" => {
                    if let Some(m) = DISPLAY_MODES.iter().find(|m| display_key(**m) == v) {
                        g.display = *m;
                    }
                }
                "window" => {
                    let size = v
                        .split_once('x')
                        .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)));
                    if let Some(size) = size
                        && WINDOW_SIZES.contains(&size)
                    {
                        g.window_size = size;
                    }
                }
                "render_scale" | "grass" | "view" | "brightness" | "sharpness" => {
                    let s = match k {
                        "render_scale" => Setting::Scale,
                        "grass" => Setting::Grass,
                        "view" => Setting::View,
                        "brightness" => Setting::Brightness,
                        _ => Setting::Sharpness,
                    };
                    if let Some(x) = v.parse::<f32>().ok().filter(|x| x.is_finite()) {
                        g.put(s, x);
                    }
                }
                "auto_scale" => g.auto_scale = v.parse().unwrap_or(2).min(2),
                "bloom" => g.bloom = v == "true",
                "corners" => g.corners = v == "true",
                "rays" => g.rays = v == "true",
                "far_blur" => g.far_blur = v == "true",
                "vsync" => g.vsync = v == "true",
                "show_fps" => g.show_fps = v == "true",
                "msaa" => {
                    if let Ok(x) = v.parse::<u32>()
                        && MSAA.contains(&x)
                    {
                        g.msaa = x;
                    }
                }
                // 예전 파일에는 true/false로 적혀 있다
                "shadows" => {
                    g.shadows = match v {
                        "true" => 2,
                        "false" => 0,
                        n => n.parse().unwrap_or(2).min(2),
                    }
                }
                "detail" => g.detail = v == "true",
                "volume" => g.volumes = Volumes::from_tenths(v),
                "sound" => g.volumes = Volumes::from_text(v),
                "fps_cap" => {
                    if let Ok(x) = v.parse::<u32>()
                        && FPS.contains(&x)
                    {
                        g.fps_cap = x;
                    }
                }
                _ => {}
            }
        }
        g
    }

    fn path() -> Option<PathBuf> {
        terrive_platform::os::data_dir().map(|d| d.join("graphics.txt"))
    }

    /// 저장된 설정. TERRIVE_GRAPHICS=low|medium|high가 있으면 그 단계 (저장하지 않는 시험용)
    pub fn load_or_env() -> Graphics {
        let base = Self::load();
        match std::env::var("TERRIVE_GRAPHICS").as_deref() {
            Ok("low") => Preset::Low.apply(base),
            Ok("medium") => Preset::Medium.apply(base),
            Ok("high") => Preset::High.apply(base),
            _ => base,
        }
    }

    pub fn load() -> Graphics {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| Graphics::from_text(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, self.to_text()) {
            eprintln!("[graphics] 저장 실패: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_presets() {
        let mut g = Graphics::default();
        assert_eq!(g.preset(), Some(Preset::High));
        g.step(Setting::Preset, 1);
        assert_eq!(g.preset(), Some(Preset::Low), "높음 다음은 낮음");
        assert!(g.shadows == 0 && g.msaa == 1);
        g.step(Setting::Scale, -1);
        g.step(Setting::Fps, -1);
        g.step(Setting::Display, 1);
        g.step(Setting::WindowSize, 1);
        g.step(Setting::Music, -1);
        g.step(Setting::Master, 1);
        assert_eq!(g.display, DisplayMode::Borderless);
        assert_eq!(g.window_size, (1920, 1080));
        assert_eq!(g.preset(), None, "하나를 바꾸면 직접 고름");
        assert_eq!(Graphics::from_text(&g.to_text()), g);
        g.step(Setting::Preset, 1);
        assert_eq!(
            g.display,
            DisplayMode::Borderless,
            "화질 단계는 화면 모드를 건드리지 않는다"
        );
    }

    /// 예전 판의 파일도 같은 뜻으로 읽는다
    #[test]
    fn reads_the_old_file() {
        let g = Graphics::from_text("shadows=true\nrender_scale=0.67\nvolume=5,8,0,10\n");
        assert_eq!(g.shadows, 2);
        assert!((g.render_scale - 0.67).abs() < 1e-3);
        let v = g.volumes;
        assert_eq!((v.master, v.effects, v.ambience, v.music), (50, 80, 0, 100));
    }

    #[test]
    fn every_bar_reaches_both_ends_and_resets() {
        let mut g = Graphics::default();
        for s in Setting::all() {
            assert!(!s.help().is_empty());
            if let Some((lo, hi, _)) = s.slides() {
                g.put(s, -1.0e6);
                assert!((g.amount(s) - lo).abs() < 1e-3, "{s:?}");
                g.put(s, 1.0e6);
                assert!((g.amount(s) - hi).abs() < 1e-3, "{s:?}");
            } else {
                g.step(s, 1);
            }
        }
        for s in Setting::all() {
            g.reset(s);
        }
        assert_eq!(Graphics::from_text(&g.to_text()), Graphics::default());
    }

    #[test]
    fn broken_lines_fall_back_to_defaults() {
        let g = Graphics::from_text("msaa=3\nfps_cap=abc\nrender_scale=x\ngrass=NaN\n");
        assert_eq!(g, Graphics::default());
    }

    /// 이름마다 고를 수 있고, 고른 자리가 그대로 읽힌다
    #[test]
    fn every_option_can_be_chosen() {
        for s in Setting::all() {
            assert_eq!(s.options().is_empty(), s.slides().is_some(), "{s:?}");
            for i in (0..s.options().len()).rev() {
                let mut g = Graphics::default();
                g.choose(s, i);
                assert_eq!(g.option(s), Some(i), "{s:?}");
            }
        }
    }
}
