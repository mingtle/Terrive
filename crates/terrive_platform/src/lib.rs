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
}

/// Terrive 창. 복제해도 같은 창을 가리킨다.
#[derive(Clone)]
pub struct Window(Arc<winit::window::Window>);

impl Window {
    /// 실제 픽셀 크기 (가로, 세로)
    pub fn size(&self) -> (u32, u32) {
        let s = self.0.inner_size();
        (s.width, s.height)
    }

    pub fn set_title(&self, title: &str) {
        self.0.set_title(title);
    }

    /// 한글 등 입력기(IME) 사용 여부. 글을 쓰는 동안만 켠다
    /// (켜 두면 이동 키가 입력기 조합에 먹힐 수 있다).
    pub fn set_text_input(&self, on: bool) {
        self.0.set_ime_allowed(on);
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
    W,
    A,
    S,
    D,
    Up,
    Down,
    Left,
    Right,
    Q,
    E,
    T,
    F,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    I,
    Space,
    Shift,
    Escape,
    Enter,
    Backspace,
    F3,
    Other,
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
        let attrs = winit::window::Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(self.config.width, self.config.height));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Window(Arc::new(w)),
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
        WKey::KeyW => Key::W,
        WKey::KeyA => Key::A,
        WKey::KeyS => Key::S,
        WKey::KeyD => Key::D,
        WKey::ArrowUp => Key::Up,
        WKey::ArrowDown => Key::Down,
        WKey::ArrowLeft => Key::Left,
        WKey::ArrowRight => Key::Right,
        WKey::KeyQ => Key::Q,
        WKey::KeyE => Key::E,
        WKey::KeyT => Key::T,
        WKey::KeyF => Key::F,
        WKey::Digit1 => Key::Digit1,
        WKey::Digit2 => Key::Digit2,
        WKey::Digit3 => Key::Digit3,
        WKey::Digit4 => Key::Digit4,
        WKey::Digit5 => Key::Digit5,
        WKey::Digit6 => Key::Digit6,
        WKey::Digit7 => Key::Digit7,
        WKey::Digit8 => Key::Digit8,
        WKey::Digit9 => Key::Digit9,
        WKey::KeyI => Key::I,
        WKey::Enter | WKey::NumpadEnter => Key::Enter,
        WKey::Backspace => Key::Backspace,
        WKey::F3 => Key::F3,
        WKey::Space => Key::Space,
        WKey::ShiftLeft | WKey::ShiftRight => Key::Shift,
        WKey::Escape => Key::Escape,
        _ => Key::Other,
    }
}
