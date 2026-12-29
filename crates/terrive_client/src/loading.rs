//! 불러오기 화면: 게임을 켜면 재질·모델·마을을 한 단계씩 준비하며 진행 막대를 보여 준다.
//!
//! 단계마다 한 프레임씩 나눠 하므로 창이 멈춘 것처럼 보이지 않는다. 마을이 다 지어지면
//! 서버에 접속해 내 캐릭터 상태를 받을 때까지 기다린 뒤 (오프라인이면 바로) 화면이 부드럽게 걷힌다.

use std::time::{Duration, Instant};

use terrive_render::{Overlay, Panel, Shape, ShapeKind};

use crate::ui;

/// 준비 단계 (차례대로)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Textures,
    Meshes,
    Models,
    Map,
    Town,
    Player,
    /// 서버 접속과 첫 상태 기다리기 (이때는 세상이 뒤에서 돌아간다)
    Connect,
    Done,
}

impl Step {
    const ORDER: [Step; 8] = [
        Step::Textures,
        Step::Meshes,
        Step::Models,
        Step::Map,
        Step::Town,
        Step::Player,
        Step::Connect,
        Step::Done,
    ];

    fn label(self) -> &'static str {
        match self {
            Step::Textures => "땅과 건물 재질을 불러오는 중",
            Step::Meshes => "나무와 풀을 키우는 중",
            Step::Models => "사람들을 부르는 중",
            Step::Map => "지도를 그리는 중",
            Step::Town => "마을을 짓는 중",
            Step::Player => "내 캐릭터를 준비하는 중",
            Step::Connect => "서버에 접속하는 중",
            Step::Done => "다 됐어요",
        }
    }

    fn index(self) -> usize {
        Step::ORDER.iter().position(|s| *s == self).unwrap_or(0)
    }

    fn next(self) -> Step {
        Step::ORDER
            .get(self.index() + 1)
            .copied()
            .unwrap_or(Step::Done)
    }
}

/// 걷히는 데 걸리는 시간
const FADE: Duration = Duration::from_millis(700);
/// 서버를 이만큼 기다려도 안 되면 그냥 들어간다 (접속은 뒤에서 계속 시도한다)
const CONNECT_WAIT: Duration = Duration::from_secs(8);
/// 도움말이 바뀌는 간격
const TIP_EVERY: f32 = 3.5;

const TIPS: [&str; 11] = [
    "낮은 울타리로 달려가 Space를 누르면 짚고 넘어요",
    "Esc → 설정에서 화질 · 소리 · 감도 · 키를 바꿀 수 있어요",
    "I 가방 · 물건을 끌어 창 밖에 놓으면 바닥에 내려놓아요",
    "바닥에 놓인 물건은 누구나 F로 주울 수 있어요",
    "P 내 정보 · O 사람들 · J 수첩",
    "창은 제목 줄을 끌어 옮길 수 있어요",
    "Alt를 누르고 있으면 마우스 커서가 나와요",
    "F로 앉기 · 가게 · 집 · 낚시 · 줍기",
    "G를 누른 채 마우스를 움직이면 감정 표현 열여덟 가지를 고를 수 있어요",
    "C 웅크리기 · Z 엎드리기 · Q와 E로 기울이기",
    "V 1인칭 · 마우스 오른쪽 단추를 누르면 어깨 너머로 가까이",
];

pub struct Loading {
    pub step: Step,
    started: Instant,
    connect_since: Option<Instant>,
    finished: Option<Instant>,
    /// 진행 막대가 부드럽게 따라가는 값
    shown: f32,
}

impl Loading {
    pub fn new() -> Self {
        Self {
            step: Step::Textures,
            started: Instant::now(),
            connect_since: None,
            finished: None,
            shown: 0.0,
        }
    }

    /// 지금 단계를 마쳤다
    pub fn advance(&mut self) {
        self.step = self.step.next();
        if self.step == Step::Connect {
            self.connect_since = Some(Instant::now());
        }
        if self.step == Step::Done && self.finished.is_none() {
            self.finished = Some(Instant::now());
        }
    }

    /// 세상이 다 준비됐는지 (서버 기다리기부터는 세상을 그린다)
    pub fn world_ready(&self) -> bool {
        self.step >= Step::Connect
    }

    /// 서버 기다리기: 받았거나, 접속하지 않거나, 너무 오래 걸리면 끝낸다
    pub fn wait_for_server(&mut self, ready: bool) {
        if self.step != Step::Connect {
            return;
        }
        let waited = self.connect_since.map_or(Duration::ZERO, |t| t.elapsed());
        if ready || waited > CONNECT_WAIT {
            self.advance();
        }
    }

    /// 다 걷혔으면 true (이제 지워도 된다)
    pub fn gone(&self) -> bool {
        self.finished.is_some_and(|t| t.elapsed() >= FADE)
    }

    /// 입력을 막는지 (걷히는 중에는 이미 놀 수 있다)
    pub fn blocking(&self) -> bool {
        self.finished.is_none()
    }

    fn progress(&self) -> f32 {
        let steps = (Step::ORDER.len() - 1) as f32;
        let base = self.step.index() as f32;
        // 서버 기다리는 동안은 막대가 천천히 차 오른다 (멈춘 것처럼 보이지 않게)
        let extra = match (self.step, self.connect_since) {
            (Step::Connect, Some(t)) => {
                let s = t.elapsed().as_secs_f32();
                (1.0 - (-s * 0.6).exp()) * 0.9
            }
            _ => 0.0,
        };
        ((base + extra) / steps).clamp(0.0, 1.0)
    }

    /// 화면 전체를 덮어 그린다 (걷히는 중이면 옅게)
    pub fn draw(&mut self, out: &mut Overlay, (w, h): (f32, f32)) {
        let target = self.progress();
        self.shown += (target - self.shown) * 0.25;
        if self.step == Step::Done {
            self.shown = 1.0;
        }
        let a = match self.finished {
            Some(t) => {
                let k = (t.elapsed().as_secs_f32() / FADE.as_secs_f32()).clamp(0.0, 1.0);
                1.0 - k * k * (3.0 - 2.0 * k)
            }
            None => 1.0,
        };
        if a <= 0.0 {
            return;
        }
        let time = self.started.elapsed().as_secs_f32();

        // 바탕: 짙은 밤하늘, 아래로 갈수록 새벽빛
        out.panels
            .push(Panel::new(0.0, 0.0, w, h, [0.003, 0.005, 0.012, a]));
        // 정수 픽셀 경계로 이어 붙인 띠 (겹치면 이음매가 줄처럼 보인다)
        let strips = 32;
        let top = (h * 0.45).floor();
        for i in 0..strips {
            let t = i as f32 / (strips - 1) as f32;
            let glow = t.powf(2.4);
            let y0 = (top + (h - top) * i as f32 / strips as f32).floor();
            let y1 = (top + (h - top) * (i + 1) as f32 / strips as f32).floor();
            out.panels.push(Panel::new(
                0.0,
                y0,
                w,
                y1 - y0,
                [0.09, 0.045, 0.02, glow * 0.55 * a],
            ));
        }
        // 별: 정해진 자리에서 반짝인다
        for k in 0..70u32 {
            let hx = hash(k * 2 + 1);
            let hy = hash(k * 2 + 2);
            let tw = 0.5 + 0.5 * (time * (0.8 + hash(k + 99) * 1.6) + hx * 30.0).sin();
            out.shapes.push(Shape {
                kind: ShapeKind::Dot,
                x: hx * w,
                y: hy * h * 0.6,
                size: 0.8 + hash(k + 7) * 1.3,
                direction: (0.0, -1.0),
                color: [0.9, 0.85, 0.7, (0.25 + 0.6 * tw) * a * (1.0 - hy * 0.6)],
            });
        }

        // 가운데: 이름과 장식
        let cy = h * 0.4;
        let mut title = terrive_render::Text::new(
            "Terrive",
            terrive_render::Anchor::Screen { x: w / 2.0, y: cy },
            64.0,
            ui::alpha(ui::CREAM, a),
        );
        title.pivot = (0.5, 0.5);
        title.shadow = Some([0.0, 0.0, 0.0, 0.6 * a]);
        out.texts.push(title);
        ui::ornament(
            out,
            w / 2.0 - 170.0,
            cy + 46.0,
            340.0,
            ui::alpha(ui::GOLD, 0.7 * a),
        );
        ui::label_at(
            out,
            "작은 마을의 하루",
            w / 2.0,
            cy + 72.0,
            15.0,
            ui::alpha(ui::DIM, a),
            (0.5, 0.5),
        );

        // 진행 막대
        let bw = (w * 0.36).clamp(280.0, 520.0);
        let (bx, by) = (w / 2.0 - bw / 2.0, h * 0.72);
        // 돌아가는 점 (불러오는 중 표시)
        let (sx, sy) = (bx - 22.0, by + 3.0);
        for k in 0..10 {
            let ang = k as f32 / 10.0 * std::f32::consts::TAU;
            let phase = ((time * 1.4 - k as f32 / 10.0).rem_euclid(1.0) - 0.0).powf(2.0);
            out.shapes.push(Shape {
                kind: ShapeKind::Dot,
                x: sx + ang.sin() * 8.0,
                y: sy - ang.cos() * 8.0,
                size: 1.9,
                direction: (0.0, -1.0),
                color: ui::alpha(ui::GOLD, (1.0 - phase) * a),
            });
        }
        let label = self.step.label();
        let dots = ".".repeat(1 + (time * 2.5) as usize % 3);
        ui::label_at(
            out,
            if self.step == Step::Done {
                label.to_string()
            } else {
                format!("{label}{dots}")
            },
            bx,
            by - 16.0,
            14.0,
            ui::alpha(ui::CREAM, a),
            (0.0, 0.5),
        );
        ui::label_at(
            out,
            format!("{:.0}%", self.shown * 100.0),
            bx + bw,
            by - 16.0,
            13.0,
            ui::alpha(ui::GOLD, a),
            (1.0, 0.5),
        );
        out.panels.push(
            Panel::new(bx, by, bw, 6.0, [0.01, 0.012, 0.02, 0.9 * a])
                .round(3.0)
                .border(ui::alpha(ui::CREAM, 0.15 * a), 1.0),
        );
        let fill = (bw * self.shown).max(6.0);
        out.panels.push(
            Panel::new(bx, by, fill, 6.0, ui::alpha(ui::GOLD, a))
                .round(3.0)
                .shadow(0.6 * a),
        );
        // 막대 끝의 빛
        out.shapes.push(Shape {
            kind: ShapeKind::Dot,
            x: bx + fill - 2.0,
            y: by + 3.0,
            size: 5.0,
            direction: (0.0, -1.0),
            color: [1.0, 0.9, 0.6, 0.8 * a],
        });

        // 도움말
        let tip = TIPS[(time / TIP_EVERY) as usize % TIPS.len()];
        let fade_in = if time < TIP_EVERY {
            1.0
        } else {
            ((time % TIP_EVERY) / 0.4).clamp(0.0, 1.0)
        };
        ui::label_at(
            out,
            tip,
            w / 2.0,
            by + 40.0,
            13.0,
            ui::alpha(ui::DIM, a * fade_in),
            (0.5, 0.5),
        );
    }
}

fn hash(i: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 / 65535.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_run_in_order_and_wait_for_the_server() {
        let mut l = Loading::new();
        assert!(!l.world_ready());
        for _ in 0..6 {
            l.advance();
        }
        assert_eq!(l.step, Step::Connect);
        assert!(l.world_ready() && l.blocking());
        l.wait_for_server(false);
        assert_eq!(l.step, Step::Connect, "아직 기다린다");
        l.wait_for_server(true);
        assert_eq!(l.step, Step::Done);
        assert!(!l.blocking());
        assert!(!l.gone(), "걷히는 중");
    }
}
