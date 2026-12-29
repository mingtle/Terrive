//! 조작 키와 조작 방식 설정.
//!
//! 키는 동작(Control)마다 하나씩, 감도·누르는 방식·카메라 같은 것은 Opt마다 하나씩 있고,
//! 사용자 데이터 폴더의 `controls.txt`에 저장된다. 바꾸는 화면은 `menu.rs`에 있다.

use std::path::PathBuf;

use terrive_platform::Key;

/// 바꿀 수 있는 동작
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    Forward,
    Back,
    Left,
    Right,
    Run,
    Walk,
    AutoRun,
    Jump,
    Crouch,
    Prone,
    LeanLeft,
    LeanRight,
    ViewSwitch,
    FreeLook,
    Interact,
    SitDown,
    Emotes,
    Bag,
    BigMap,
    Profile,
    People,
    Journal,
}

impl Control {
    pub const ALL: [Control; 22] = [
        Control::Forward,
        Control::Back,
        Control::Left,
        Control::Right,
        Control::Run,
        Control::Walk,
        Control::AutoRun,
        Control::Jump,
        Control::Crouch,
        Control::Prone,
        Control::LeanLeft,
        Control::LeanRight,
        Control::ViewSwitch,
        Control::FreeLook,
        Control::Interact,
        Control::SitDown,
        Control::Emotes,
        Control::Bag,
        Control::BigMap,
        Control::Profile,
        Control::People,
        Control::Journal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Control::Forward => "앞으로",
            Control::Back => "뒤로",
            Control::Left => "왼쪽으로",
            Control::Right => "오른쪽으로",
            Control::Run => "달리기",
            Control::Walk => "천천히 걷기 (누르고 있기)",
            Control::AutoRun => "저절로 달리기",
            Control::Jump => "점프 · 넘기 · 일어서기",
            Control::Crouch => "웅크리기",
            Control::Prone => "엎드리기",
            Control::LeanLeft => "왼쪽으로 기울이기",
            Control::LeanRight => "오른쪽으로 기울이기",
            Control::ViewSwitch => "1인칭 · 3인칭 바꾸기",
            Control::FreeLook => "둘러보기 (누르고 있기)",
            Control::Interact => "상호작용 (말 걸기·앉기·줍기)",
            Control::SitDown => "제자리에 앉기",
            Control::Emotes => "감정 표현 고르기 (누르고 있기)",
            Control::Bag => "가방",
            Control::BigMap => "큰 지도",
            Control::Profile => "내 정보",
            Control::People => "사람들",
            Control::Journal => "수첩 (오늘 할 일)",
        }
    }

    /// 설정 파일에 쓰는 이름
    fn key_name(self) -> &'static str {
        match self {
            Control::Forward => "forward",
            Control::Back => "back",
            Control::Left => "left",
            Control::Right => "right",
            Control::Run => "run",
            Control::Walk => "walk",
            Control::AutoRun => "auto_run",
            Control::Jump => "jump",
            Control::Crouch => "crouch",
            Control::Prone => "prone",
            Control::LeanLeft => "lean_left",
            Control::LeanRight => "lean_right",
            Control::ViewSwitch => "view_switch",
            Control::FreeLook => "free_look",
            Control::Interact => "interact",
            Control::SitDown => "sit_ground",
            Control::Emotes => "emotes",
            Control::Bag => "bag",
            Control::BigMap => "big_map",
            Control::Profile => "profile",
            Control::People => "people",
            Control::Journal => "journal",
        }
    }

    fn default_key(self) -> Key {
        match self {
            Control::Forward => Key::W,
            Control::Back => Key::S,
            Control::Left => Key::A,
            Control::Right => Key::D,
            Control::Run => Key::Shift,
            Control::Walk => Key::Ctrl,
            Control::AutoRun => Key::R,
            Control::Jump => Key::Space,
            Control::Crouch => Key::C,
            Control::Prone => Key::Z,
            Control::LeanLeft => Key::Q,
            Control::LeanRight => Key::E,
            Control::ViewSwitch => Key::V,
            Control::FreeLook => Key::B,
            Control::Interact => Key::F,
            Control::SitDown => Key::X,
            Control::Emotes => Key::G,
            Control::Bag => Key::I,
            Control::BigMap => Key::M,
            Control::Profile => Key::P,
            Control::People => Key::O,
            Control::Journal => Key::J,
        }
    }
}

/// 조작 방식·게임플레이 설정 하나하나
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opt {
    Sensitivity,
    Vertical,
    FpSensitivity,
    AimSensitivity,
    InvertY,
    Crouch,
    Prone,
    Lean,
    Run,
    Aim,
    FaceLook,
    HeadLook,
    Fov,
    Distance,
    Shoulder,
    RunView,
    Hints,
}

/// 고르는 방식: 가로 막대 또는 몇 가지 가운데 하나
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// (가장 작은 값, 가장 큰 값, 한 칸)
    Slider(f32, f32, f32),
    Choice(&'static [&'static str]),
}

const ON: Kind = Kind::Choice(&["끔", "켬"]);
const HOLD: Kind = Kind::Choice(&["눌러서 바꾸기", "누르는 동안만"]);

impl Opt {
    pub const ALL: [Opt; 17] = [
        Opt::Sensitivity,
        Opt::Vertical,
        Opt::FpSensitivity,
        Opt::AimSensitivity,
        Opt::InvertY,
        Opt::Crouch,
        Opt::Prone,
        Opt::Lean,
        Opt::Run,
        Opt::Aim,
        Opt::FaceLook,
        Opt::HeadLook,
        Opt::Fov,
        Opt::Distance,
        Opt::Shoulder,
        Opt::RunView,
        Opt::Hints,
    ];

    /// (파일에 쓰는 이름, 이름, 설명, 방식, 기본값)
    fn spec(self) -> (&'static str, &'static str, &'static str, Kind, f32) {
        let times = |hi| Kind::Slider(0.2, hi, 0.05);
        match self {
            Opt::Sensitivity => (
                "sensitivity",
                "마우스 감도",
                "마우스를 움직일 때 시점이 도는 빠르기예요.",
                times(4.0),
                1.0,
            ),
            Opt::Vertical => (
                "vertical",
                "위아래 감도",
                "좌우 감도에 곱하는 값이에요. 낮추면 위아래가 차분해져요.",
                times(2.0),
                1.0,
            ),
            Opt::FpSensitivity => (
                "fp_sensitivity",
                "1인칭 감도",
                "1인칭으로 볼 때 곱하는 값이에요.",
                times(2.0),
                1.0,
            ),
            Opt::AimSensitivity => (
                "aim_sensitivity",
                "어깨 시점 감도",
                "마우스 오른쪽 단추로 가까이 볼 때 곱하는 값이에요.",
                times(2.0),
                0.7,
            ),
            Opt::InvertY => (
                "invert_y",
                "위아래 뒤집기",
                "마우스를 밀면 아래를, 당기면 위를 봐요.",
                ON,
                0.0,
            ),
            Opt::Crouch => (
                "crouch_mode",
                "웅크리기",
                "한 번 눌러 바꿀지, 누르고 있는 동안만 웅크릴지 골라요.",
                HOLD,
                0.0,
            ),
            Opt::Prone => (
                "prone_mode",
                "엎드리기",
                "한 번 눌러 바꿀지, 누르고 있는 동안만 엎드릴지 골라요.",
                HOLD,
                0.0,
            ),
            Opt::Lean => (
                "lean_mode",
                "기울이기",
                "몸을 옆으로 기울여 모퉁이 너머를 볼 때의 방식이에요.",
                HOLD,
                1.0,
            ),
            Opt::Run => (
                "run_mode",
                "달리기",
                "한 번 눌러 켤지, 누르고 있는 동안만 달릴지 골라요.",
                HOLD,
                1.0,
            ),
            Opt::Aim => (
                "aim_mode",
                "어깨 시점",
                "마우스 오른쪽 단추로 어깨 너머 가까이 보는 방식이에요.",
                HOLD,
                1.0,
            ),
            Opt::FaceLook => (
                "face_look",
                "몸이 향하는 쪽",
                "'보는 쪽'이면 옆걸음·뒷걸음을 해요. 어깨 시점과 1인칭에서는 늘 보는 쪽이에요.",
                Kind::Choice(&["움직이는 쪽", "보는 쪽"]),
                0.0,
            ),
            Opt::HeadLook => (
                "head_look",
                "고개가 시점 따라가기",
                "서 있거나 걸을 때 내가 보는 곳으로 고개를 돌려요. 다른 사람에게도 보여요.",
                ON,
                1.0,
            ),
            Opt::Fov => (
                "fov",
                "시야각",
                "넓히면 더 많이 보이고, 좁히면 가까이 보여요.",
                Kind::Slider(70.0, 120.0, 1.0),
                100.0,
            ),
            Opt::Distance => (
                "distance",
                "카메라 거리",
                "들어갈 때의 3인칭 카메라 거리예요. 마우스 바퀴로도 바꿀 수 있어요.",
                Kind::Slider(2.5, 12.0, 0.1),
                5.5,
            ),
            Opt::Shoulder => (
                "shoulder",
                "어깨 시점 쪽",
                "어깨 시점에서 캐릭터가 서는 쪽이에요.",
                Kind::Choice(&["오른쪽 어깨", "왼쪽 어깨"]),
                0.0,
            ),
            Opt::RunView => (
                "run_view",
                "달릴 때 시야 넓히기",
                "빨리 달리면 시야가 살짝 넓어져 속도감이 나요. 어지러우면 꺼 주세요.",
                ON,
                1.0,
            ),
            Opt::Hints => (
                "hints",
                "조작 안내 보이기",
                "화면 오른쪽 아래에 자주 쓰는 키를 보여 줘요.",
                ON,
                1.0,
            ),
        }
    }

    pub fn label(self) -> &'static str {
        self.spec().1
    }

    pub fn help(self) -> &'static str {
        self.spec().2
    }

    pub fn kind(self) -> Kind {
        self.spec().3
    }

    /// 허락된 범위와 칸에 맞춘다
    fn fit(self, v: f32) -> f32 {
        match self.kind() {
            Kind::Slider(lo, hi, step) => ((v / step).round() * step).clamp(lo, hi),
            Kind::Choice(list) => v.round().clamp(0.0, list.len() as f32 - 1.0),
        }
    }
}

/// 메뉴가 쓰지 못하게 막은 키 (메뉴·채팅·감정 표현·가게 번호에 쓰인다)
pub fn reserved(key: Key) -> bool {
    matches!(
        key,
        Key::Escape
            | Key::Enter
            | Key::Backspace
            | Key::F3
            | Key::F11
            | Key::Other
            | Key::Digit0
            | Key::Digit1
            | Key::Digit2
            | Key::Digit3
            | Key::Digit4
            | Key::Digit5
            | Key::Digit6
            | Key::Digit7
            | Key::Digit8
            | Key::Digit9
    )
}

/// 동작별 키와 조작 방식
#[derive(Debug, Clone, PartialEq)]
pub struct Bindings {
    keys: [Key; Control::ALL.len()],
    options: [f32; Opt::ALL.len()],
}

impl Default for Bindings {
    fn default() -> Self {
        Self {
            keys: Control::ALL.map(|c| c.default_key()),
            options: Opt::ALL.map(|o| o.spec().4),
        }
    }
}

impl Bindings {
    pub fn get(&self, o: Opt) -> f32 {
        self.options[o as usize]
    }

    /// 켜져 있는지 (둘 가운데 고르는 것이면 두 번째인지)
    pub fn is(&self, o: Opt) -> bool {
        self.get(o) > 0.5
    }

    pub fn put(&mut self, o: Opt, v: f32) {
        self.options[o as usize] = o.fit(v);
    }

    /// 이 설정을 기본값으로
    pub fn reset(&mut self, o: Opt) {
        self.options[o as usize] = o.spec().4;
    }

    pub fn reset_keys(&mut self) {
        self.keys = Self::default().keys;
    }

    /// 화면에 보일 값
    pub fn value(&self, o: Opt) -> String {
        let v = self.get(o);
        match (o, o.kind()) {
            (_, Kind::Choice(list)) => list[v as usize].to_string(),
            (Opt::Fov, _) => format!("{v:.0}%"),
            (Opt::Distance, _) => format!("{v:.1}m"),
            _ => format!("{v:.2}"),
        }
    }

    pub fn key(&self, c: Control) -> Key {
        self.keys[c as usize]
    }

    /// 키를 바꾼다. 다른 동작이 같은 키를 쓰고 있으면 서로 맞바꾼다.
    pub fn set(&mut self, c: Control, key: Key) {
        let old = self.keys[c as usize];
        if let Some(other) = self.keys.iter().position(|k| *k == key) {
            self.keys[other] = old;
        }
        self.keys[c as usize] = key;
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# Terrive 조작 설정 (게임 안 메뉴에서 바꿀 수 있다)\n");
        for c in Control::ALL {
            out += &format!("{}={}\n", c.key_name(), self.key(c).name());
        }
        for o in Opt::ALL {
            out += &format!("{}={}\n", o.spec().0, self.get(o));
        }
        out
    }

    /// 읽을 수 없는 줄은 건너뛰고 기본값을 쓴다
    pub fn from_text(text: &str) -> Bindings {
        let mut b = Bindings::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            if let Some(o) = Opt::ALL.into_iter().find(|o| o.spec().0 == k) {
                // 예전 파일의 켜짐·꺼짐은 true/false로 적혀 있다
                match v {
                    "true" => b.put(o, 1.0),
                    "false" => b.put(o, 0.0),
                    _ => {
                        if let Some(n) = v.parse::<f32>().ok().filter(|n| n.is_finite()) {
                            b.put(o, n);
                        }
                    }
                }
            } else if let (Some(c), Some(key)) = (
                Control::ALL.into_iter().find(|c| c.key_name() == k),
                Key::from_name(v),
            ) && !reserved(key)
            {
                b.set(c, key);
            }
        }
        b
    }

    fn path() -> Option<PathBuf> {
        terrive_platform::os::data_dir().map(|d| d.join("controls.txt"))
    }

    pub fn load() -> Bindings {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| Bindings::from_text(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, self.to_text()) {
            eprintln!("[controls] 저장 실패: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_round_trip() {
        let mut b = Bindings::default();
        b.set(Control::Jump, Key::C);
        for o in Opt::ALL {
            b.put(o, 1.0e9);
            assert_eq!(Bindings::from_text(&b.to_text()), b, "{o:?}");
            assert!(!b.value(o).is_empty());
        }
    }

    #[test]
    fn taking_a_used_key_swaps() {
        let mut b = Bindings::default();
        b.set(Control::Forward, Key::S);
        assert_eq!(b.key(Control::Forward), Key::S);
        assert_eq!(b.key(Control::Back), Key::W);
    }

    #[test]
    fn broken_lines_fall_back_to_defaults() {
        let b = Bindings::from_text("jump=Enter\nforward=???\nsensitivity=abc\nfov=NaN\n");
        assert_eq!(b, Bindings::default());
    }

    /// 예전 판의 파일: 이름이 바뀐 동작은 새 기본 키를 쓰고, 나머지는 그대로 읽는다
    #[test]
    fn reads_the_old_file() {
        let b = Bindings::from_text(
            "forward=W\nsit_down=C\nlie_down=Z\nturn_left=Q\nturn_right=E\nbag=K\n\
             sensitivity=1.70\ninvert_y=true\n",
        );
        assert_eq!(b.key(Control::Crouch), Key::C);
        assert_eq!(b.key(Control::LeanLeft), Key::Q);
        assert_eq!(b.key(Control::Bag), Key::K);
        assert!((b.get(Opt::Sensitivity) - 1.7).abs() < 1e-4 && b.is(Opt::InvertY));
    }

    #[test]
    fn default_keys_do_not_clash() {
        for (i, a) in Control::ALL.iter().enumerate() {
            assert!(!reserved(a.default_key()));
            for b in &Control::ALL[i + 1..] {
                assert_ne!(a.default_key(), b.default_key(), "{a:?} {b:?}");
            }
        }
    }
}
