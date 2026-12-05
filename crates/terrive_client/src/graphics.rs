//! 화면·화질 설정: 화면 모드(창·테두리 없는 창·전체 화면), 창 크기, 3D 해상도,
//! 계단 현상 줄이기(MSAA), 그림자, 땅 세부, 풀 거리, 프레임 상한.
//!
//! 메뉴의 "화면 · 화질"에서 바꾸고 `graphics.txt`에 저장한다. MSAA만 다시 켤 때 적용되고 나머지는 바로 바뀐다.

use std::path::PathBuf;

use terrive_platform::DisplayMode;
use terrive_render::Quality;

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

/// 3D 해상도 비율 단계
const SCALES: [f32; 5] = [0.5, 0.67, 0.75, 0.85, 1.0];
/// 풀잎이 보이는 거리 배율 단계
const GRASS: [f32; 3] = [0.5, 0.75, 1.0];
const MSAA: [u32; 3] = [1, 2, 4];
/// 프레임 상한 (0 = 화면 주사율)
const FPS: [u32; 3] = [30, 60, 0];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Graphics {
    pub display: DisplayMode,
    /// 창 모드일 때 창 크기
    pub window_size: (u32, u32),
    pub render_scale: f32,
    pub msaa: u32,
    pub shadows: bool,
    pub detail: bool,
    pub grass: f32,
    /// 프레임 상한 (0 = 화면 주사율)
    pub fps_cap: u32,
}

impl Default for Graphics {
    fn default() -> Self {
        Preset::High.apply(Graphics {
            display: DisplayMode::Windowed,
            window_size: (1600, 900),
            render_scale: 1.0,
            msaa: 4,
            shadows: true,
            detail: true,
            grass: 1.0,
            fps_cap: 0,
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

    /// 화면 모드·창 크기·프레임 상한은 그대로 두고 나머지를 바꾼다
    fn apply(self, g: Graphics) -> Graphics {
        let (render_scale, msaa, shadows, detail, grass) = match self {
            Preset::Low => (0.75, 1, false, false, 0.5),
            Preset::Medium => (0.85, 2, true, false, 0.75),
            Preset::High => (1.0, 4, true, true, 1.0),
        };
        Graphics {
            render_scale,
            msaa,
            shadows,
            detail,
            grass,
            ..g
        }
    }
}

/// 설정 줄
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Display,
    WindowSize,
    Preset,
    Scale,
    Msaa,
    Shadows,
    Detail,
    Grass,
    Fps,
}

impl Setting {
    pub const ALL: [Setting; 9] = [
        Setting::Display,
        Setting::WindowSize,
        Setting::Preset,
        Setting::Scale,
        Setting::Msaa,
        Setting::Shadows,
        Setting::Detail,
        Setting::Grass,
        Setting::Fps,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Setting::Display => "화면 모드",
            Setting::WindowSize => "창 크기",
            Setting::Preset => "화질 한 번에 고르기",
            Setting::Scale => "3D 해상도",
            Setting::Msaa => "계단 현상 줄이기",
            Setting::Shadows => "그림자",
            Setting::Detail => "땅 세부 · 먼 나무",
            Setting::Grass => "풀이 보이는 거리",
            Setting::Fps => "프레임 상한",
        }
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

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

impl Graphics {
    pub fn quality(self) -> Quality {
        Quality {
            render_scale: self.render_scale,
            shadows: self.shadows,
            detail: self.detail,
            grass: self.grass,
        }
    }

    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.apply(*self) == *self)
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
            Setting::Scale => format!("{:.0}%", self.render_scale * 100.0),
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
            Setting::Shadows => on(self.shadows),
            Setting::Detail => on(self.detail),
            Setting::Grass => match GRASS.iter().position(|g| close(*g, self.grass)) {
                Some(0) => "가까이".to_string(),
                Some(1) => "보통".to_string(),
                _ => "멀리".to_string(),
            },
            Setting::Fps => match self.fps_cap {
                0 => "화면 주사율".to_string(),
                n => format!("{n}"),
            },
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
            Setting::Scale => self.render_scale = cycle(&SCALES, self.render_scale, dir, close),
            Setting::Msaa => self.msaa = cycle(&MSAA, self.msaa, dir, |a, b| a == b),
            Setting::Shadows => self.shadows = !self.shadows,
            Setting::Detail => self.detail = !self.detail,
            Setting::Grass => self.grass = cycle(&GRASS, self.grass, dir, close),
            Setting::Fps => self.fps_cap = cycle(&FPS, self.fps_cap, dir, |a, b| a == b),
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
            format!("fps_cap={}", self.fps_cap),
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
                "render_scale" => {
                    if let Ok(x) = v.parse::<f32>() {
                        g.render_scale = x.clamp(0.5, 1.0);
                    }
                }
                "msaa" => {
                    if let Ok(x) = v.parse::<u32>()
                        && MSAA.contains(&x)
                    {
                        g.msaa = x;
                    }
                }
                "shadows" => g.shadows = v == "true",
                "detail" => g.detail = v == "true",
                "grass" => {
                    if let Ok(x) = v.parse::<f32>() {
                        g.grass = x.clamp(0.4, 1.0);
                    }
                }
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
        assert!(!g.shadows && g.msaa == 1);
        g.step(Setting::Scale, -1);
        g.step(Setting::Fps, -1);
        g.step(Setting::Display, 1);
        g.step(Setting::WindowSize, 1);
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

    #[test]
    fn broken_lines_fall_back_to_defaults() {
        let g = Graphics::from_text("msaa=3\nfps_cap=abc\nrender_scale=x\n");
        assert_eq!(g, Graphics::default());
    }
}
