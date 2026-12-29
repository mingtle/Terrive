//! 창과 입력. winit은 이 크레이트 밖으로 노출하지 않는다.
//! 나중에 OS API를 직접 쓰는 구현으로 바꿔도 게임 코드는 그대로 둔다.

pub mod os;

use std::error::Error;
use std::sync::Arc;
use std::time::Instant;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, Ime, MouseButton as WButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode as WKey, PhysicalKey};
use winit::window::WindowId;

pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    /// 마우스 커서 그림을 만든다 (화면 배율을 받는다). 없으면 운영체제 기본 커서
    pub cursors: Option<fn(f64) -> Vec<CursorImage>>,
}

/// 커서 그림: RGBA (곧은 알파), 가리키는 점(hot)
#[derive(Debug, Clone)]
pub struct CursorImage {
    pub rgba: Vec<u8>,
    pub width: u16,
    pub height: u16,
    pub hot_x: u16,
    pub hot_y: u16,
}

/// 화면 모드
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    /// 테두리와 제목 줄이 있는 창
    Windowed,
    /// 테두리 없이 화면을 꽉 채운 창 (다른 창으로 빨리 넘어간다)
    Borderless,
    /// 전체 화면 (화면을 독차지한다. 안 되면 테두리 없는 창으로)
    Fullscreen,
}

/// Terrive 창. 복제해도 같은 창을 가리킨다.
#[derive(Clone)]
pub struct Window(Arc<winit::window::Window>, Arc<Cursors>);

/// 만들어 둔 커서들과 지금 보이는 것
struct Cursors {
    list: Vec<winit::window::CustomCursor>,
    shown: std::sync::atomic::AtomicUsize,
}

impl Window {
    /// 실제 픽셀 크기 (가로, 세로)
    pub fn size(&self) -> (u32, u32) {
        let s = self.0.inner_size();
        (s.width, s.height)
    }

    /// 창이 놓인 화면의 주사율 (Hz). 모르면 60
    pub fn refresh_hz(&self) -> f64 {
        self.0
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .map_or(60.0, |mhz| mhz as f64 / 1000.0)
            .clamp(30.0, 360.0)
    }

    /// 미리 만든 커서 그림 가운데 `index`번을 보인다 (같은 것이면 아무것도 하지 않는다)
    pub fn set_cursor_image(&self, index: usize) {
        use std::sync::atomic::Ordering;
        let c = &self.1;
        if index < c.list.len() && c.shown.swap(index, Ordering::Relaxed) != index {
            self.0.set_cursor(c.list[index].clone());
        }
    }

    /// 화면 배율 (글자·커서 크기)
    pub fn scale_factor(&self) -> f64 {
        self.0.scale_factor()
    }

    /// 화면 모드를 바꾼다. 창 모드면 `size`(실제 픽셀) 크기로, 화면 가운데에 둔다
    /// (화면보다 크면 화면에 들어가게 줄인다)
    pub fn set_display_mode(&self, mode: DisplayMode, size: (u32, u32)) {
        use winit::window::Fullscreen;
        let w = &self.0;
        if in_background() {
            let _ = w.request_inner_size(winit::dpi::PhysicalSize::new(size.0, size.1));
            w.set_outer_position(OFF_SCREEN);
            return;
        }
        let monitor = w.current_monitor().or_else(|| w.primary_monitor());
        match mode {
            DisplayMode::Windowed => {
                w.set_fullscreen(None);
                w.set_decorations(true);
                let _ = w.request_inner_size(winit::dpi::PhysicalSize::new(size.0, size.1));
                // 화면보다 크면 줄이고, 가운데로
                if let Some(m) = &monitor {
                    let (mw, mh) = (m.size().width as f64, m.size().height as f64);
                    let (ww, wh) = (size.0 as f64, size.1 as f64);
                    if ww > mw * 0.95 || wh > mh * 0.9 {
                        let k = (mw * 0.9 / ww).min(mh * 0.85 / wh);
                        let _ = w.request_inner_size(winit::dpi::PhysicalSize::new(ww * k, wh * k));
                    }
                    let p = m.position();
                    let (ww, wh) = (ww.min(mw * 0.9), wh.min(mh * 0.85));
                    w.set_outer_position(winit::dpi::PhysicalPosition::new(
                        p.x + ((mw - ww) / 2.0) as i32,
                        p.y + ((mh - wh) / 2.0 - 20.0).max(0.0) as i32,
                    ));
                }
            }
            DisplayMode::Borderless => w.set_fullscreen(Some(Fullscreen::Borderless(monitor))),
            DisplayMode::Fullscreen => {
                // 화면 해상도 그대로, 주사율이 가장 높은 모드
                let best = monitor.as_ref().and_then(|m| {
                    let size = m.size();
                    m.video_modes()
                        .filter(|v| v.size() == size)
                        .max_by_key(|v| (v.refresh_rate_millihertz(), v.bit_depth()))
                });
                match best {
                    Some(v) => w.set_fullscreen(Some(Fullscreen::Exclusive(v))),
                    None => w.set_fullscreen(Some(Fullscreen::Borderless(monitor))),
                }
            }
        }
    }

    pub fn set_title(&self, title: &str) {
        self.0.set_title(title);
    }

    /// 한글 등 입력기(IME) 사용 여부. 글을 쓰는 동안만 켠다
    /// (켜 두면 이동 키가 입력기 조합에 먹힐 수 있다).
    pub fn set_text_input(&self, on: bool) {
        self.0.set_ime_allowed(on);
    }

    /// 마우스를 창에 가두고 숨긴다 (마우스로 바로 시점을 돌릴 때). 풀면 커서가 다시 보인다.
    pub fn set_cursor_captured(&self, on: bool) {
        use winit::window::CursorGrabMode;
        if on {
            if self.0.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = self.0.set_cursor_grab(CursorGrabMode::Confined);
            }
        } else {
            let _ = self.0.set_cursor_grab(CursorGrabMode::None);
        }
        self.0.set_cursor_visible(!on);
    }
}

impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.0.display_handle()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Up,
    Down,
    Left,
    Right,
    Space,
    Shift,
    Ctrl,
    Alt,
    Tab,
    Escape,
    Enter,
    Backspace,
    Other,
}

impl Key {
    /// 바꿀 수 있는 모든 키
    pub const ALL: [Key; 60] = [
        Key::A,
        Key::B,
        Key::C,
        Key::D,
        Key::E,
        Key::F,
        Key::G,
        Key::H,
        Key::I,
        Key::J,
        Key::K,
        Key::L,
        Key::M,
        Key::N,
        Key::O,
        Key::P,
        Key::Q,
        Key::R,
        Key::S,
        Key::T,
        Key::U,
        Key::V,
        Key::W,
        Key::X,
        Key::Y,
        Key::Z,
        Key::Digit0,
        Key::Digit1,
        Key::Digit2,
        Key::Digit3,
        Key::Digit4,
        Key::Digit5,
        Key::Digit6,
        Key::Digit7,
        Key::Digit8,
        Key::Digit9,
        Key::F1,
        Key::F2,
        Key::F3,
        Key::F4,
        Key::F5,
        Key::F6,
        Key::F7,
        Key::F8,
        Key::F9,
        Key::F10,
        Key::F11,
        Key::F12,
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Space,
        Key::Shift,
        Key::Ctrl,
        Key::Alt,
        Key::Tab,
        Key::Escape,
        Key::Enter,
        Key::Backspace,
    ];

    /// 화면에 보이는 이름 (설정 파일에도 쓴다)
    pub fn name(self) -> &'static str {
        match self {
            Key::A => "A",
            Key::B => "B",
            Key::C => "C",
            Key::D => "D",
            Key::E => "E",
            Key::F => "F",
            Key::G => "G",
            Key::H => "H",
            Key::I => "I",
            Key::J => "J",
            Key::K => "K",
            Key::L => "L",
            Key::M => "M",
            Key::N => "N",
            Key::O => "O",
            Key::P => "P",
            Key::Q => "Q",
            Key::R => "R",
            Key::S => "S",
            Key::T => "T",
            Key::U => "U",
            Key::V => "V",
            Key::W => "W",
            Key::X => "X",
            Key::Y => "Y",
            Key::Z => "Z",
            Key::Digit0 => "0",
            Key::Digit1 => "1",
            Key::Digit2 => "2",
            Key::Digit3 => "3",
            Key::Digit4 => "4",
            Key::Digit5 => "5",
            Key::Digit6 => "6",
            Key::Digit7 => "7",
            Key::Digit8 => "8",
            Key::Digit9 => "9",
            Key::F1 => "F1",
            Key::F2 => "F2",
            Key::F3 => "F3",
            Key::F4 => "F4",
            Key::F5 => "F5",
            Key::F6 => "F6",
            Key::F7 => "F7",
            Key::F8 => "F8",
            Key::F9 => "F9",
            Key::F10 => "F10",
            Key::F11 => "F11",
            Key::F12 => "F12",
            Key::Up => "↑",
            Key::Down => "↓",
            Key::Left => "←",
            Key::Right => "→",
            Key::Space => "Space",
            Key::Shift => "Shift",
            Key::Ctrl => "Ctrl",
            Key::Alt => "Alt",
            Key::Tab => "Tab",
            Key::Escape => "Esc",
            Key::Enter => "Enter",
            Key::Backspace => "Backspace",
            Key::Other => "?",
        }
    }

    pub fn from_name(name: &str) -> Option<Key> {
        Key::ALL.into_iter().find(|k| k.name() == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Other,
}

#[derive(Debug, Clone)]
pub enum Event {
    Resized {
        width: u32,
        height: u32,
    },
    Key {
        key: Key,
        pressed: bool,
    },
    MouseButton {
        button: MouseButton,
        pressed: bool,
    },
    /// 마우스 이동량 (픽셀 단위, 커서 위치와 무관한 원시 값)
    MouseMotion {
        dx: f32,
        dy: f32,
    },
    /// 휠. 위로 굴리면 양수 (줄 단위)
    Scroll {
        lines: f32,
    },
    /// 입력된 글자 (영문 키 입력, 입력기에서 완성된 한글 등)
    Text(String),
    /// 입력기에서 조합 중인 글자 (예: 'ㅎ' → '하' → '한'). 완성되면 Text로 온다.
    Preedit(String),
    /// 마우스 커서 위치 (창 안 픽셀)
    CursorMoved {
        x: f32,
        y: f32,
    },
    /// 창이 앞에 왔는지(true) 다른 창으로 넘어갔는지(false)
    Focused(bool),
}

pub enum Flow {
    Continue,
    Exit,
}

pub trait App {
    fn init(&mut self, window: &Window);
    fn event(&mut self, event: Event);
    /// 매 프레임 호출. dt = 지난 프레임 이후 현실 초
    fn frame(&mut self, dt: f64) -> Flow;
}

pub fn run<A: App>(config: WindowConfig, app: A) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut runner = Runner {
        config,
        app,
        window: None,
        last_frame: Instant::now(),
        composing: false,
    };
    event_loop.run_app(&mut runner)?;
    Ok(())
}

/// 시험용: TERRIVE_BACKGROUND가 있으면 창을 화면 밖에 두고 초점도 받지 않는다
/// (다른 일을 하는 사람을 방해하지 않고 뒤에서 확인한다)
pub fn in_background() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("TERRIVE_BACKGROUND").is_some())
}

const OFF_SCREEN: winit::dpi::PhysicalPosition<i32> =
    winit::dpi::PhysicalPosition::new(-12000, -9000);

struct Runner<A> {
    config: WindowConfig,
    app: A,
    window: Option<Window>,
    last_frame: Instant,
    /// 입력기에서 글자를 조합하는 중 (이때 들어오는 키 글자는 입력기 몫이다)
    composing: bool,
}

impl<A: App> ApplicationHandler for Runner<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = winit::window::Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(self.config.width, self.config.height));
        if in_background() {
            attrs = attrs
                .with_active(false)
                .with_decorations(false)
                .with_position(OFF_SCREEN);
            #[cfg(windows)]
            {
                use winit::platform::windows::WindowAttributesExtWindows;
                attrs = attrs.with_skip_taskbar(true);
            }
        }
        let window = match event_loop.create_window(attrs) {
            Ok(w) => {
                let mut list = Vec::new();
                if let Some(make) = self.config.cursors {
                    for img in make(w.scale_factor()) {
                        match winit::window::CustomCursor::from_rgba(
                            img.rgba, img.width, img.height, img.hot_x, img.hot_y,
                        ) {
                            Ok(src) => list.push(event_loop.create_custom_cursor(src)),
                            Err(e) => eprintln!("커서 그림 오류: {e}"),
                        }
                    }
                }
                if let Some(first) = list.first() {
                    w.set_cursor(first.clone());
                }
                Window(
                    Arc::new(w),
                    Arc::new(Cursors {
                        list,
                        shown: std::sync::atomic::AtomicUsize::new(0),
                    }),
                )
            }
            Err(e) => {
                eprintln!("창 생성 실패: {e}");
                event_loop.exit();
                return;
            }
        };
        self.app.init(&window);
        self.last_frame = Instant::now();
        window.0.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => self.app.event(Event::Resized {
                width: size.width,
                height: size.height,
            }),
            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state == ElementState::Pressed;
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.app.event(Event::Key {
                        key: map_key(code),
                        pressed,
                    });
                }
                if pressed
                    && !self.composing
                    && let Some(text) = &event.text
                    && text.chars().all(|c| !c.is_control())
                {
                    self.app.event(Event::Text(text.to_string()));
                }
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Commit(text) => {
                    self.composing = false;
                    self.app.event(Event::Preedit(String::new()));
                    self.app.event(Event::Text(text));
                }
                Ime::Preedit(text, _) => {
                    self.composing = !text.is_empty();
                    self.app.event(Event::Preedit(text));
                }
                Ime::Disabled => {
                    self.composing = false;
                    self.app.event(Event::Preedit(String::new()));
                }
                Ime::Enabled => {}
            },
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    WButton::Left => MouseButton::Left,
                    WButton::Right => MouseButton::Right,
                    WButton::Middle => MouseButton::Middle,
                    _ => MouseButton::Other,
                };
                self.app.event(Event::MouseButton {
                    button,
                    pressed: state == ElementState::Pressed,
                });
            }
            WindowEvent::CursorMoved { position, .. } => self.app.event(Event::CursorMoved {
                x: position.x as f32,
                y: position.y as f32,
            }),
            WindowEvent::Focused(on) => self.app.event(Event::Focused(on)),
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                self.app.event(Event::Scroll { lines });
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = now.duration_since(self.last_frame).as_secs_f64();
                self.last_frame = now;
                if let Flow::Exit = self.app.frame(dt) {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    /// 이벤트를 다 처리한 뒤 다음 프레임을 요청한다.
    /// (그리는 중에 바로 요청하면 Windows가 화면 갱신 신호에 맞춰 늦게 보내 주어 프레임이 끊긴다)
    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.0.request_redraw();
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.app.event(Event::MouseMotion {
                dx: delta.0 as f32,
                dy: delta.1 as f32,
            });
        }
    }
}

fn map_key(code: WKey) -> Key {
    match code {
        WKey::KeyA => Key::A,
        WKey::KeyB => Key::B,
        WKey::KeyC => Key::C,
        WKey::KeyD => Key::D,
        WKey::KeyE => Key::E,
        WKey::KeyF => Key::F,
        WKey::KeyG => Key::G,
        WKey::KeyH => Key::H,
        WKey::KeyI => Key::I,
        WKey::KeyJ => Key::J,
        WKey::KeyK => Key::K,
        WKey::KeyL => Key::L,
        WKey::KeyM => Key::M,
        WKey::KeyN => Key::N,
        WKey::KeyO => Key::O,
        WKey::KeyP => Key::P,
        WKey::KeyQ => Key::Q,
        WKey::KeyR => Key::R,
        WKey::KeyS => Key::S,
        WKey::KeyT => Key::T,
        WKey::KeyU => Key::U,
        WKey::KeyV => Key::V,
        WKey::KeyW => Key::W,
        WKey::KeyX => Key::X,
        WKey::KeyY => Key::Y,
        WKey::KeyZ => Key::Z,
        WKey::Digit0 | WKey::Numpad0 => Key::Digit0,
        WKey::Digit1 | WKey::Numpad1 => Key::Digit1,
        WKey::Digit2 | WKey::Numpad2 => Key::Digit2,
        WKey::Digit3 | WKey::Numpad3 => Key::Digit3,
        WKey::Digit4 | WKey::Numpad4 => Key::Digit4,
        WKey::Digit5 | WKey::Numpad5 => Key::Digit5,
        WKey::Digit6 | WKey::Numpad6 => Key::Digit6,
        WKey::Digit7 | WKey::Numpad7 => Key::Digit7,
        WKey::Digit8 | WKey::Numpad8 => Key::Digit8,
        WKey::Digit9 | WKey::Numpad9 => Key::Digit9,
        WKey::F1 => Key::F1,
        WKey::F2 => Key::F2,
        WKey::F3 => Key::F3,
        WKey::F4 => Key::F4,
        WKey::F5 => Key::F5,
        WKey::F6 => Key::F6,
        WKey::F7 => Key::F7,
        WKey::F8 => Key::F8,
        WKey::F9 => Key::F9,
        WKey::F10 => Key::F10,
        WKey::F11 => Key::F11,
        WKey::F12 => Key::F12,
        WKey::ArrowUp => Key::Up,
        WKey::ArrowDown => Key::Down,
        WKey::ArrowLeft => Key::Left,
        WKey::ArrowRight => Key::Right,
        WKey::Space => Key::Space,
        WKey::ShiftLeft | WKey::ShiftRight => Key::Shift,
        WKey::ControlLeft | WKey::ControlRight => Key::Ctrl,
        WKey::AltLeft | WKey::AltRight => Key::Alt,
        WKey::Tab => Key::Tab,
        WKey::Escape => Key::Escape,
        WKey::Enter | WKey::NumpadEnter => Key::Enter,
        WKey::Backspace => Key::Backspace,
        _ => Key::Other,
    }
}
