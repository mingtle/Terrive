//! 달리기 경주 화면: 깃발, 다음 깃발 빛내기, 시간과 순위표.

use std::time::Instant;

use terrive_math::{Mat4, Vec3};
use terrive_render::{Draw, Rgb};
use terrive_shared::protocol::NOT_RACING;
use terrive_shared::race::{CHECKPOINTS, START, format_time};

use crate::Meshes;

const POLE: Rgb = [0.92, 0.92, 0.88];
const FLAG: Rgb = [0.95, 0.45, 0.35];
const FLAG_DONE: Rgb = [0.6, 0.6, 0.6];
const FLAG_NEXT: Rgb = [1.0, 0.85, 0.25];
const START_FLAG: [Rgb; 2] = [[0.15, 0.15, 0.15], [1.0, 1.0, 1.0]];

#[derive(Default)]
pub struct RaceView {
    /// 다음에 지날 깃발 (None이면 달리는 중이 아님)
    pub next: Option<usize>,
    elapsed_ms: u32,
    received: Option<Instant>,
    /// 순위표 (이름, 밀리초)
    pub board: Vec<(String, u32)>,
}

impl RaceView {
    pub fn receive(&mut self, next: u8, elapsed_ms: u32) {
        self.next = (next != NOT_RACING).then_some(next as usize);
        self.elapsed_ms = elapsed_ms;
        self.received = Some(Instant::now());
    }

    /// 받은 시간에 그 뒤로 흐른 시간을 더한 지금 기록
    pub fn elapsed_ms(&self) -> u32 {
        let since = self.received.map_or(0, |r| r.elapsed().as_millis() as u32);
        self.elapsed_ms.saturating_add(since)
    }

    /// 화면 위쪽 상태 줄
    pub fn status_line(&self) -> Option<String> {
        let next = self.next?;
        let goal = if next < CHECKPOINTS.len() {
            format!("깃발 {}/{}", next + 1, CHECKPOINTS.len())
        } else {
            "출발 깃발로 돌아가기".into()
        };
        Some(format!(
            "달리기 · {goal} · {}",
            format_time(self.elapsed_ms())
        ))
    }
}

fn flag(out: &mut Vec<Draw>, meshes: &Meshes, at: Vec3, color: Rgb, glow: f32, wave: f32) {
    out.push(Draw {
        mesh: meshes.cube,
        transform: Mat4::from_trs(at + Vec3::Y * 1.5, 0.0, Vec3::new(0.1, 3.0, 0.1)),
        color: POLE,
        outline: true,
        glow: 0.0,
        surface: terrive_render::Surface::Solid,
        material: terrive_render::Material::Plain,
        skin: None,
    });
    out.push(Draw {
        mesh: meshes.cube,
        transform: Mat4::from_trs(
            at + Vec3::new(0.45, 2.6, 0.0),
            wave,
            Vec3::new(0.8, 0.55, 0.05),
        ),
        color,
        outline: true,
        glow,
        surface: terrive_render::Surface::Solid,
        material: terrive_render::Material::Plain,
        skin: None,
    });
}

/// 깃발들 (바깥에서). 달리는 중이면 다음 깃발이 빛난다.
pub fn draws(view: &RaceView, time: f32, meshes: &Meshes, out: &mut Vec<Draw>) {
    let pulse = 0.5 + 0.5 * (time * 5.0).sin();
    for (i, p) in CHECKPOINTS.iter().enumerate() {
        let wave = (time * 2.0 + i as f32).sin() * 0.15;
        let (color, glow) = match view.next {
            Some(n) if n == i => (FLAG_NEXT, 0.4 + 0.5 * pulse),
            Some(n) if n > i => (FLAG_DONE, 0.0),
            _ => (FLAG, 0.0),
        };
        flag(out, meshes, *p, color, glow, wave);
    }
    // 출발 깃발: 체크무늬 두 장
    let back = view.next == Some(CHECKPOINTS.len());
    let glow = if back { 0.4 + 0.5 * pulse } else { 0.0 };
    let wave = (time * 2.0).sin() * 0.15;
    flag(out, meshes, START, START_FLAG[0], glow, wave);
    out.push(Draw {
        mesh: meshes.cube,
        transform: Mat4::from_trs(
            START + Vec3::new(0.45, 2.6, 0.0),
            wave,
            Vec3::new(0.4, 0.275, 0.06),
        ),
        color: START_FLAG[1],
        outline: false,
        glow,
        surface: terrive_render::Surface::Solid,
        material: terrive_render::Material::Plain,
        skin: None,
    });
}

/// 출발 깃발 위에 띄울 순위표 글
pub fn board_lines(view: &RaceView) -> Vec<String> {
    let mut lines = vec![String::from("달리기 경주 순위")];
    if view.board.is_empty() {
        lines.push("아직 기록이 없어요".into());
    }
    for (i, (name, ms)) in view.board.iter().enumerate() {
        lines.push(format!("{}. {name}  {}", i + 1, format_time(*ms)));
    }
    lines
}
