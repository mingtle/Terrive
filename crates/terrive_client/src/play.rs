//! 놀이 화면 쪽: 내 낚시 상태, 운동장 공 움직이기.
//!
//! 공은 서버가 움직이고 클라이언트는 받은 위치·속도로 사이를 이어 그린다.
//! 오프라인이면 내 컴퓨터가 같은 규칙(ball_step)으로 직접 굴린다.

use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_shared::components::{InZone, Motion, Pose, Transform};
use terrive_shared::map::OUTDOOR;
use terrive_shared::play::{Ball, ball_step};
use terrive_shared::protocol::FishState;

use crate::components::{BallMarker, FishBite, LocalPlayer};
use crate::net::NetClient;

#[derive(Default)]
pub struct FishView {
    pub state: FishState,
}

#[derive(Default)]
pub struct BallView {
    pub ball: Ball,
    /// (서쪽 팀, 동쪽 팀)
    pub score: (u16, u16),
    /// 화면에 그리는 위치 (받은 위치로 부드럽게 따라간다)
    shown: Option<Vec3>,
}

impl BallView {
    /// 서버가 보낸 공 상태
    pub fn receive(&mut self, position: Vec3, velocity: Vec3, score: (u16, u16)) {
        self.ball = Ball { position, velocity };
        self.score = score;
    }
}

pub fn ball_system(world: &mut World, dt: f32) {
    let online = world
        .try_resource::<NetClient>()
        .is_some_and(|n| n.connected());
    let kicker = world
        .query2::<LocalPlayer, Transform>()
        .map(|(e, _, t)| {
            let zone = world.get::<InZone>(e).copied().unwrap_or_default().0;
            let speed = world.get::<Motion>(e).map_or(0.0, |m| m.ground_speed);
            (zone, t.position, speed, t.yaw)
        })
        .next();
    let view = world.resource_mut::<BallView>();
    let kickers: Vec<(Vec3, f32, f32)> = match kicker {
        Some((OUTDOOR, p, s, y)) if !online => vec![(p, s, y)],
        _ => Vec::new(),
    };
    // 온라인이면 받은 속도로 앞질러 굴려 보고 (다음 소식이 오면 맞춘다)
    ball_step(&mut view.ball, &kickers, dt);
    let target = view.ball.position;
    let shown = match view.shown {
        // 골이 들어가 가운데로 돌아가는 것처럼 멀리 튀면 바로 옮긴다
        Some(s) if (s - target).length() < 3.0 => s.lerp(target, (dt * 15.0).min(1.0)),
        _ => target,
    };
    view.shown = Some(shown);
    let heading = view.ball.velocity;
    let balls: Vec<_> = world.query::<BallMarker>().map(|(e, _)| e).collect();
    for e in balls {
        let yaw = if heading.length() > 0.1 {
            heading.x.atan2(heading.z)
        } else {
            world.get::<Transform>(e).map_or(0.0, |t| t.yaw)
        };
        world.insert(e, Transform::at(shown).with_yaw(yaw));
    }
}

/// 내 낚싯대에 물고기가 물었으면 찌가 들어가게 표시한다
pub fn fishing_marker(world: &mut World, _dt: f32) {
    let bite = world.resource::<FishView>().state == FishState::Bite;
    let players: Vec<_> = world.query::<LocalPlayer>().map(|(e, _)| e).collect();
    for e in players {
        let fishing = world.get::<Pose>(e).copied() == Some(Pose::Fish);
        if bite && fishing {
            world.insert(e, FishBite);
        } else {
            world.remove::<FishBite>(e);
        }
    }
}

/// 왼쪽 위 상태 표시에 넣을 놀이 소식
pub fn status_lines(
    world: &World,
    zone: terrive_shared::map::ZoneId,
    day: u64,
    hour: f64,
) -> Vec<String> {
    use terrive_shared::play::{FESTIVAL_END_HOUR, FIELD, festival_on};
    let mut lines = Vec::new();
    if zone != OUTDOOR {
        return lines;
    }
    if let Some(line) = world.resource::<crate::race::RaceView>().status_line() {
        lines.push(line);
    }
    if festival_on(hour) {
        lines.push(format!(
            "{} ({}시까지) · 광장에서 춤추면 코인, 함께 추면 두 배",
            terrive_shared::season::Season::of(day).festival(),
            FESTIVAL_END_HOUR as u32
        ));
    }
    let near_field = world
        .query2::<LocalPlayer, Transform>()
        .any(|(_, _, t)| FIELD.grow(6.0).contains(t.position.x, t.position.z));
    if near_field {
        let (west, east) = world.resource::<BallView>().score;
        lines.push(format!("운동장 · 서쪽 {west} : {east} 동쪽"));
    }
    lines
}
