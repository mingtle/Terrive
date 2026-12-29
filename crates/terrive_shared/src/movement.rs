//! 이동 규칙. 서버가 최종 판정에 쓰고, 클라이언트는 같은 코드로 미리 예측한다.
//! 같은 입력이면 어디서 돌려도 같은 결과가 나와야 한다.

use terrive_core::ecs::World;
use terrive_math::{Vec3, lerp_angle};

use crate::components::{Action, InZone, Motion, MoveInput, Mover, Stance, Transform, Vault};
use crate::map::{
    Nearby, Rect, SEAT_REACH, SharedMap, Solid, WorldMap, ZoneDef, ZoneId, ZoneKind,
    horizontal_distance,
};

/// 올라갈 때 중력 (점프 키를 누르고 있을 때)
pub const GRAVITY: f32 = 20.0;
/// 점프 키를 일찍 떼면 더 세게 당겨 낮게 뛴다
const SHORT_HOP_GRAVITY: f32 = 48.0;
/// 내려올 때는 더 빨리 떨어진다 (둥실 뜨지 않고 시원하게 착지)
const FALL_GRAVITY: f32 = 32.0;
const MAX_FALL_SPEED: f32 = 30.0;
/// 땅에서 빨라지는 정도 (m/s²): 걷기 속력까지 약 0.2초
const GROUND_ACCEL: f32 = 28.0;
/// 손을 떼면 서는 정도: 달리다 멈추면 살짝 미끄러진다
const GROUND_DECEL: f32 = 30.0;
/// 반대쪽으로 꺾을 때 (발로 버티며 방향을 바꾼다)
const TURN_DECEL: f32 = 55.0;
/// 공중에서는 조금만 조종된다 (뛴 기세가 이어진다)
const AIR_ACCEL: f32 = 9.0;
/// 점프를 미리 눌러 둘 수 있는 시간
const JUMP_BUFFER: f32 = 0.15;

/// 구역마다 지도 밖에서 더해진 장애물 (집에 놓은 가구 등).
/// 서버와 클라이언트가 같은 내용을 가져야 예측이 서버 판정과 맞는다.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZoneObstacles(pub std::collections::HashMap<ZoneId, Vec<Rect>>);

impl ZoneObstacles {
    pub fn get(&self, zone: ZoneId) -> &[Rect] {
        self.0.get(&zone).map_or(&[], Vec::as_slice)
    }
}
/// 몸을 돌리는 빠르기 (땅, 공중)
const TURN_RATE: f32 = 14.0;
const AIR_TURN_RATE: f32 = 5.0;

/// MoveInput을 가진 모든 Mover를 한 스텝 움직인다. 지도(SharedMap) 리소스가 필요하다.
pub fn movement_system(world: &mut World, dt: f32) {
    let map: SharedMap = world.resource::<SharedMap>().clone();
    let obstacles = world
        .try_resource::<ZoneObstacles>()
        .cloned()
        .unwrap_or_default();
    let movers: Vec<_> = world
        .query2::<Mover, MoveInput>()
        .map(|(e, m, i)| (e, *m, *i))
        .collect();

    for (e, mover, input) in movers {
        let Some(mut t) = world.get::<Transform>(e).copied() else {
            continue;
        };
        let mut motion = world.get::<Motion>(e).copied().unwrap_or_default();
        let mut zone = world.get::<InZone>(e).copied().unwrap_or_default().0;
        let extra = obstacles.get(zone);
        step(
            &mut t,
            &mut motion,
            &mut zone,
            &mover,
            &input,
            &map,
            extra,
            dt,
        );
        world.insert(e, t);
        world.insert(e, motion);
        world.insert(e, InZone(zone));
    }
}

/// 한 존재의 이동 한 스텝 (순수 함수: 테스트·예측·서버 판정에 공용).
/// `extra`: 지금 구역에 더 놓인 장애물 (ZoneObstacles).
#[allow(clippy::too_many_arguments)]
pub fn step(
    t: &mut Transform,
    motion: &mut Motion,
    zone: &mut ZoneId,
    mover: &Mover,
    input: &MoveInput,
    map: &WorldMap,
    extra: &[Rect],
    dt: f32,
) {
    // 몸 둘레 장애물만 골라 본다 (고르는 그릇은 스레드마다 하나를 다시 쓴다)
    thread_local! {
        static NEAR: std::cell::RefCell<Nearby> = std::cell::RefCell::new(Nearby::default());
    }
    let mut near = NEAR.with(|n| n.take());
    if let Some(def) = map.zone(*zone) {
        let reach = mover.body_radius + motion.velocity.length() * dt + NEAR_MARGIN;
        def.nearby(t.position, reach, &mut near);
    }
    step_near(t, motion, zone, mover, input, map, extra, dt, &near);
    NEAR.with(|n| n.replace(near));
}

/// 한 틱에 몸이 움직이거나 닿을 수 있는 거리보다 넉넉하게 (벽 타기·밀어내기 포함)
const NEAR_MARGIN: f32 = 2.0;

#[allow(clippy::too_many_arguments)]
fn step_near(
    t: &mut Transform,
    motion: &mut Motion,
    zone: &mut ZoneId,
    mover: &Mover,
    input: &MoveInput,
    map: &WorldMap,
    extra: &[Rect],
    dt: f32,
    near: &Nearby,
) {
    let Some(def) = map.zone(*zone) else {
        // 없는 구역: 바깥 시작 지점으로 되돌린다
        *zone = crate::map::OUTDOOR;
        t.position = Vec3::ZERO;
        return;
    };

    let dir = Vec3::new(input.direction.x, 0.0, input.direction.z);
    let dir = if dir.length() > 1.0 {
        dir.normalize()
    } else {
        dir
    };

    motion.look = input.look;
    motion.lean = input.lean;
    motion.face_look = input.face_look && input.look.is_some();

    // 장애물을 넘는 중: 끝날 때까지 다른 입력은 받지 않는다
    if let Some(v) = motion.vault {
        vault(t, motion, v, dt);
        return;
    }

    // 동작: 움직이거나 뛰면 취소. 앉기는 가까운 자리에 몸을 맞추고 이번 틱 이동을 끝낸다.
    let wants_move = dir.length() > 0.01 || input.jump;
    motion.action = if wants_move {
        Action::None
    } else {
        input.action
    };
    if let Action::Sit(index) = motion.action {
        match map.seat(index) {
            Some(seat)
                if seat.zone == *zone
                    && horizontal_distance(seat.position, t.position) <= SEAT_REACH =>
            {
                t.position = seat.position;
                t.yaw = seat.yaw;
                motion.vertical_speed = 0.0;
                motion.velocity = Vec3::ZERO;
                motion.ground_speed = 0.0;
                motion.on_ground = true;
                motion.stance = Stance::Stand;
                return;
            }
            _ => motion.action = Action::None,
        }
    }

    // 자세: 웅크리거나 엎드려 있으면 느리다. 동작을 하는 동안은 선 자세로 본다
    motion.stance = if motion.action == Action::None {
        input.stance
    } else {
        Stance::Stand
    };
    // 보는 쪽을 향한 채로는 앞으로 갈 때만 달리고, 뒷걸음은 조금 느리다
    let ahead = match (motion.face_look, input.look) {
        (true, Some(l)) => dir.dot(Vec3::new(l.yaw.sin(), 0.0, l.yaw.cos())),
        _ => dir.length(),
    };
    let run = input.run && ahead > 0.4 * dir.length();
    let mut speed = match motion.stance {
        Stance::Stand if run => mover.run_speed,
        Stance::Stand if input.walk => mover.stroll_speed,
        Stance::Stand => mover.walk_speed,
        Stance::Crouch if run => mover.crouch_run_speed,
        Stance::Crouch => mover.crouch_speed,
        Stance::Prone if run => mover.prone_run_speed,
        Stance::Prone => mover.prone_speed,
    };
    if ahead < -0.3 {
        speed *= 0.8;
    }

    let radius = mover.body_radius;
    let floor_before = floor_at(t.position, &near.solids);
    let grounded = t.position.y <= floor_before + 1e-4;

    // 벽 타기 중: 벽에 붙어 오르내리고, 옆으로 옮기고, 꼭대기에서 올라서거나 박차고 뛴다
    if motion.climb != Vec3::ZERO {
        climb(t, motion, mover, input, dir, &near.solids, dt);
        return;
    }

    // 수평: 목표 속도 쪽으로 가속한다 (땅에서는 빠르게, 공중에서는 조금만)
    let target = dir * speed;
    let rate = if !grounded {
        AIR_ACCEL
    } else if dir.length() <= 0.01 {
        GROUND_DECEL
    } else if target.dot(motion.velocity) < 0.0 {
        TURN_DECEL
    } else {
        GROUND_ACCEL
    };
    let change = target - motion.velocity;
    let most = rate * dt;
    motion.velocity = if change.length() <= most {
        target
    } else {
        motion.velocity + change.normalize() * most
    };
    motion.velocity.y = 0.0;
    if let Some(look) = input.look.filter(|_| motion.face_look) {
        if dir.length() > 0.01 {
            t.yaw = lerp_angle(t.yaw, look.yaw, (TURN_RATE * dt).min(1.0));
        } else {
            // 서 있을 때는 고개와 윗몸이 먼저 보고, 많이 돌아가면 발을 옮겨 따라 돈다
            let off = angle_between(t.yaw, look.yaw);
            let over = off.abs() - TWIST_LIMIT;
            if over > 0.0 {
                t.yaw += over.min(TURN_IN_PLACE * dt).copysign(off);
            }
        }
    } else if dir.length() > 0.01 {
        let turn = match motion.stance {
            Stance::Prone => 4.0,
            _ if grounded => TURN_RATE,
            _ => AIR_TURN_RATE,
        };
        t.yaw = lerp_angle(t.yaw, dir.x.atan2(dir.z), (turn * dt).min(1.0));
    }
    let before = t.position;
    t.position += motion.velocity * dt;

    // 점프: 미리 눌러 둔 것도 땅에 닿으면 바로 뛴다
    motion.jump_buffer = if input.jump {
        JUMP_BUFFER
    } else {
        (motion.jump_buffer - dt).max(0.0)
    };
    // 벽 앞에서 벽 쪽으로 뛰면 벽에 붙는다 (점프 대신)
    if motion.jump_buffer > 0.0
        && grounded
        && let Some(wall) = wall_ahead(t.position, radius, dir, &near.solids)
    {
        start_climb(t, motion, wall);
        return;
    }
    // 허리 높이 장애물 앞이면 뛰는 대신 짚고 넘는다
    if motion.jump_buffer > 0.0
        && grounded
        && let Some(v) = vault_ahead(t.position, radius, dir, motion.velocity, def, near, extra)
    {
        motion.vault = Some(v);
        motion.jump_buffer = 0.0;
        motion.vertical_speed = 0.0;
        motion.on_ground = false;
        let d = v.to - t.position;
        t.yaw = d.x.atan2(d.z);
        return;
    }
    if motion.jump_buffer > 0.0 && grounded {
        motion.vertical_speed = mover.jump_speed;
        motion.jump_buffer = 0.0;
    }
    let gravity = if motion.vertical_speed <= 0.0 {
        FALL_GRAVITY
    } else if input.jump_held {
        GRAVITY
    } else {
        SHORT_HOP_GRAVITY
    };
    motion.vertical_speed = (motion.vertical_speed - gravity * dt).max(-MAX_FALL_SPEED);
    let y_before = t.position.y;
    t.position.y += motion.vertical_speed * dt;

    for b in extra {
        push_out_of_box(t, radius, b);
    }
    collide(t, radius, def, near);
    push_out_of_solids(t, radius, y_before.max(t.position.y), &near.solids);

    // 바닥: 땅이나 올라설 수 있는 것의 윗면. 걷던 중 조금 낮아지면 (지붕 비탈) 붙어 내려간다
    let floor = floor_at(
        Vec3::new(t.position.x, y_before.max(t.position.y), t.position.z),
        &near.solids,
    );
    let snap = grounded && motion.vertical_speed <= 0.0 && t.position.y - floor < STEP;
    if t.position.y <= floor || snap {
        t.position.y = floor;
        motion.vertical_speed = 0.0;
    }
    motion.on_ground = t.position.y <= floor + 1e-4;

    // 공중에서 벽 쪽으로 밀면 벽을 잡는다
    if !motion.on_ground
        && let Some(wall) = wall_ahead(t.position, radius, dir, &near.solids)
    {
        start_climb(t, motion, wall);
        return;
    }

    // 벽에 막힌 만큼 속도도 잃는다 (벽에 대고 달려도 속도가 쌓이지 않고, 벽을 따라 미끄러진다)
    if dt > 0.0 {
        let mut moved = (t.position - before) * (1.0 / dt);
        moved.y = 0.0;
        if moved.length() < motion.velocity.length() {
            motion.velocity = moved;
        }
    }
    motion.ground_speed = motion.velocity.length();

    if t.position.y > 1.0 {
        return; // 지붕 위에서는 문에 들어가지 않는다
    }
    // 문: 트리거 영역에 들어가면 연결된 구역으로
    if let Some(door) = def
        .doors
        .iter()
        .find(|d| d.trigger.contains(t.position.x, t.position.z))
    {
        *zone = door.to_zone;
        t.position = door.to_position;
        t.yaw = door.to_yaw;
        motion.vertical_speed = 0.0;
        motion.velocity = Vec3::ZERO;
        motion.on_ground = true;
    }
}

/// 서서 볼 때 윗몸만 돌리는 한계 (라디안)과, 넘으면 발을 옮겨 도는 빠르기 (rad/s)
const TWIST_LIMIT: f32 = 0.95;
const TURN_IN_PLACE: f32 = 5.0;

/// a에서 b로 가는 가장 짧은 각도 (-π..π)
fn angle_between(a: f32, b: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (b - a + PI).rem_euclid(TAU) - PI
}

/// 짚고 넘을 수 있는 높이 (발에서)
const VAULT_MIN: f32 = 0.7;
const VAULT_MAX: f32 = 1.6;
/// 이만큼 앞의 장애물까지 본다 (빠를수록 조금 더)
const VAULT_REACH: f32 = 0.55;
/// 이보다 얇으면 넘어가고, 두꺼우면 위에 올라선다
const VAULT_THICK: f32 = 1.3;
/// 넘는 데 걸리는 시간 (초), 올라서는 시간
pub const VAULT_TIME: f32 = 0.6;
/// 넘는 동안의 진행 (0~1)
pub fn vault_progress(v: &Vault) -> f32 {
    (1.0 - v.left / VAULT_TIME).clamp(0.0, 1.0)
}

/// 가는 쪽 바로 앞에 넘을 수 있는 장애물이 있으면 어디로 넘을지
fn vault_ahead(
    p: Vec3,
    radius: f32,
    dir: Vec3,
    velocity: Vec3,
    zone: &ZoneDef,
    near: &Nearby,
    extra: &[Rect],
) -> Option<Vault> {
    if dir.length() < 0.3 {
        return None;
    }
    let dir = dir.normalize();
    let reach = radius + VAULT_REACH + velocity.length() * 0.06;
    let (solid, hit) = near
        .solids
        .iter()
        .filter(|s| matches!(s.roof, crate::map::Roof::Flat(_)))
        .filter(|s| (VAULT_MIN..=VAULT_MAX).contains(&(s.peak() - p.y)))
        .filter_map(|s| Some((s, enter_exit(&s.rect, p, dir)?)))
        .filter(|(_, (enter, _))| (0.0..=reach).contains(enter))
        .min_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
    let top = solid.peak();
    let clear = |q: Vec3| {
        let far = |r: &Rect| {
            let (cx, cz) = r.clamp(q.x, q.z);
            (q.x - cx).hypot(q.z - cz) >= radius - 0.02
        };
        q.x.abs() < zone.half_x - 1.0
            && q.z.abs() < zone.half_z - 1.0
            && near
                .circles
                .iter()
                .all(|(c, r)| horizontal_distance(*c, q) > r + radius)
            && near.boxes.iter().chain(extra).all(far)
            && near
                .solids
                .iter()
                .all(|s| s.peak() <= q.y + STEP || far(&s.rect))
    };
    let thick = hit.1 - hit.0;
    let over = p + dir * (hit.1 + radius + 0.1);
    let over = Vec3::new(over.x, floor_at(p, &near.solids).min(p.y), over.z);
    if thick < VAULT_THICK && clear(over) {
        return Some(Vault {
            to: over,
            over: top,
            left: VAULT_TIME,
        });
    }
    // 두꺼우면 위에 올라선다
    let on = p + dir * (hit.0 + (thick * 0.5).min(radius + 0.2));
    let on = Vec3::new(on.x, top, on.z);
    clear(on).then_some(Vault {
        to: on,
        over: top,
        left: VAULT_TIME,
    })
}

/// 반직선이 사각형에 들어가고 나오는 거리
fn enter_exit(r: &Rect, p: Vec3, dir: Vec3) -> Option<(f32, f32)> {
    let mut span = (f32::MIN, f32::MAX);
    for (o, d, lo, hi) in [
        (p.x, dir.x, r.min_x, r.max_x),
        (p.z, dir.z, r.min_z, r.max_z),
    ] {
        if d.abs() < 1e-5 {
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - o) / d, (hi - o) / d);
        span = (span.0.max(a.min(b)), span.1.min(a.max(b)));
    }
    (span.0 <= span.1).then_some(span)
}

/// 넘기 한 틱: 짚고 올라가 (앞 절반) 넘어서 내려선다. 남은 시간만큼씩 나눠 가므로 시작점이 필요 없다
fn vault(t: &mut Transform, motion: &mut Motion, mut v: Vault, dt: f32) {
    let toward = |now: f32, goal: f32, left: f32| {
        if left <= dt {
            goal
        } else {
            now + (goal - now) * (dt / left)
        }
    };
    let before = t.position;
    // 앞 45%는 올라가고, 65%부터 내려온다
    let up = v.left - VAULT_TIME * 0.55;
    if up > 0.0 {
        t.position.y = toward(t.position.y, v.over, up);
    } else if v.left < VAULT_TIME * 0.35 {
        t.position.y = toward(t.position.y, v.to.y, v.left);
    }
    t.position.x = toward(t.position.x, v.to.x, v.left);
    t.position.z = toward(t.position.z, v.to.z, v.left);
    let mut flat = v.to - before;
    flat.y = 0.0;
    motion.velocity = if v.left > dt {
        flat * (1.0 / v.left)
    } else {
        // 넘던 기세로 이어 걷는다
        motion.velocity
    };
    motion.ground_speed = motion.velocity.length();
    motion.vertical_speed = 0.0;
    v.left -= dt;
    motion.on_ground = v.left <= 0.0;
    motion.vault = (v.left > 0.0).then_some(v);
}

/// 이만큼 낮은 턱은 걸어서 올라선다
const STEP: f32 = 0.35;
/// 벽을 오르는 빠르기, 옆으로 옮기는 빠르기 (m/s)
const CLIMB_SPEED: f32 = 2.6;
const CLIMB_SIDE_SPEED: f32 = 1.5;
/// 손이 꼭대기에 닿으면 (발에서 이만큼 위) 빠르게 끌어올린다
const REACH: f32 = 1.3;
const PULL_UP_SPEED: f32 = 4.5;
/// 벽을 박차고 뛸 때 벽에서 멀어지는 빠르기
const WALL_JUMP_PUSH: f32 = 5.5;

/// 벽 하나에 닿은 정보
#[derive(Debug, Clone, Copy)]
struct Wall {
    /// 벽 밖을 향하는 방향 (수평)
    normal: Vec3,
    /// 벽 위의 가장 가까운 점
    contact: Vec3,
    solid: usize,
}

/// (x, z)에서 설 수 있는 가장 높은 곳: 발보다 STEP 넘게 높은 것은 바닥이 아니다
fn floor_at(p: Vec3, solids: &[Solid]) -> f32 {
    solids
        .iter()
        .filter(|s| s.rect.grow(0.12).contains(p.x, p.z))
        .map(|s| s.top_at(p.x, p.z))
        .filter(|top| *top <= p.y + STEP)
        .fold(0.0, f32::max)
}

/// 몸에 닿은, 오를 수 있는 벽 (가장 가까운 것). 벽 꼭대기가 발보다 `above` 넘게 높아야 한다
fn touching_wall(p: Vec3, radius: f32, solids: &[Solid], above: f32) -> Option<Wall> {
    let mut best: Option<(f32, Wall)> = None;
    for (i, s) in solids.iter().enumerate() {
        if !s.climbable {
            continue;
        }
        let (cx, cz) = s.rect.clamp(p.x, p.z);
        let (dx, dz) = (p.x - cx, p.z - cz);
        let d = (dx * dx + dz * dz).sqrt();
        if d < 1e-4 || d > radius + 0.12 || s.top_at(cx, cz) <= p.y + above {
            continue;
        }
        if best.is_none_or(|(bd, _)| d < bd) {
            let wall = Wall {
                normal: Vec3::new(dx / d, 0.0, dz / d),
                contact: Vec3::new(cx, 0.0, cz),
                solid: i,
            };
            best = Some((d, wall));
        }
    }
    best.map(|(_, w)| w)
}

/// 이동 방향이 벽을 똑바로 향하면 그 벽
fn wall_ahead(p: Vec3, radius: f32, dir: Vec3, solids: &[Solid]) -> Option<Wall> {
    if dir.length() < 0.3 {
        return None;
    }
    touching_wall(p, radius, solids, STEP).filter(|w| dir.normalize().dot(w.normal) < -0.6)
}

fn start_climb(t: &mut Transform, motion: &mut Motion, wall: Wall) {
    motion.climb = wall.normal;
    motion.stance = Stance::Stand;
    motion.velocity = Vec3::ZERO;
    motion.vertical_speed = 0.0;
    motion.jump_buffer = 0.0;
    motion.ground_speed = 0.0;
    motion.on_ground = false;
    t.yaw = (-wall.normal.x).atan2(-wall.normal.z);
}

/// 벽 타기 한 틱
fn climb(
    t: &mut Transform,
    motion: &mut Motion,
    mover: &Mover,
    input: &MoveInput,
    dir: Vec3,
    solids: &[Solid],
    dt: f32,
) {
    let radius = mover.body_radius;
    let n = motion.climb;
    let let_go = |motion: &mut Motion| {
        motion.climb = Vec3::ZERO;
        motion.vertical_speed = 0.0;
    };
    // 벽을 박차고 뒤로 뛴다
    if input.jump {
        motion.climb = Vec3::ZERO;
        motion.velocity = n * WALL_JUMP_PUSH;
        motion.vertical_speed = mover.jump_speed * 0.9;
        motion.jump_buffer = 0.0;
        t.yaw = n.x.atan2(n.z);
        return;
    }
    // 벽 안쪽 방향과 벽을 따라가는 방향으로 입력을 나눈다
    let into = dir.dot(-n);
    let along = Vec3::new(-n.z, 0.0, n.x);
    let side = dir.dot(along);
    if into < -0.5 {
        // 벽 반대로 밀면 놓는다
        let_go(motion);
        motion.velocity = n * 1.5;
        return;
    }
    // 꼭대기에 올라설 때까지는 벽을 놓지 않는다 (발이 꼭대기 바로 아래여도)
    let Some(wall) = touching_wall(t.position, radius, solids, -1.0)
        .or_else(|| {
            // 붙어 있던 벽이 몸에서 살짝 멀어졌으면 다시 붙인다
            let back = t.position - n * 0.1;
            touching_wall(back, radius, solids, -1.0)
        })
        .filter(|w| w.normal.dot(n) > 0.7)
    else {
        // 벽 모서리를 지나쳤다
        let_go(motion);
        return;
    };
    let top = solids[wall.solid].top_at(wall.contact.x, wall.contact.z);
    let pulling = t.position.y + REACH >= top;
    let up = if into > 0.3 {
        if pulling { PULL_UP_SPEED } else { CLIMB_SPEED }
    } else if into < -0.2 {
        -CLIMB_SPEED
    } else {
        0.0 // 매달려 있다
    };
    motion.vertical_speed = up;
    t.position.y = (t.position.y + up * dt).max(0.0);
    let slide = if into.abs() < 0.9 {
        side * CLIMB_SIDE_SPEED
    } else {
        0.0
    };
    // 벽에 몸을 붙인다 (벽을 따라 옆으로 옮긴 뒤)
    let p = wall.contact + along * (slide * dt) + n * (radius + 0.02);
    t.position.x = p.x;
    t.position.z = p.z;
    t.yaw = (-n.x).atan2(-n.z);
    motion.climb = wall.normal;
    motion.ground_speed = 0.0;
    motion.on_ground = false;
    if t.position.y <= 0.0 && up < 0.0 {
        // 땅까지 내려왔다
        let_go(motion);
        motion.on_ground = true;
        return;
    }
    if t.position.y >= top - 0.05 {
        // 꼭대기: 위로 올라선다
        let inside = wall.contact - n * (radius + 0.15);
        t.position.x = inside.x;
        t.position.z = inside.z;
        t.position.y = solids[wall.solid].top_at(inside.x, inside.z);
        motion.climb = Vec3::ZERO;
        motion.vertical_speed = 0.0;
        motion.on_ground = true;
    }
}

/// 발보다 STEP 넘게 높은 장애물에서 밀어낸다 (윗면에 서 있으면 밀지 않는다)
fn push_out_of_solids(t: &mut Transform, radius: f32, feet: f32, solids: &[Solid]) {
    for s in solids {
        let (cx, cz) = s.rect.clamp(t.position.x, t.position.z);
        if s.top_at(cx, cz) <= feet + STEP {
            continue;
        }
        if s.rect.contains(t.position.x, t.position.z)
            && s.top_at(t.position.x, t.position.z) <= feet + STEP
        {
            continue;
        }
        push_out_of_box(t, radius, &s.rect);
    }
}

fn collide(t: &mut Transform, radius: f32, zone: &ZoneDef, near: &Nearby) {
    // 원기둥 장애물에서 밀어내기
    for (center, r) in &near.circles {
        let dx = t.position.x - center.x;
        let dz = t.position.z - center.z;
        let min = r + radius;
        let dist_sq = dx * dx + dz * dz;
        if dist_sq < min * min && dist_sq > 1e-8 {
            let dist = dist_sq.sqrt();
            let push = (min - dist) / dist;
            t.position.x += dx * push;
            t.position.z += dz * push;
        }
    }
    for b in &near.boxes {
        push_out_of_box(t, radius, b);
    }

    // 바깥은 세상 끝에서 1m, 실내는 벽에 몸이 닿는 곳까지
    let margin = match zone.kind {
        ZoneKind::Outdoor => 1.0,
        ZoneKind::Indoor => radius,
    };
    let lx = zone.half_x - margin;
    let lz = zone.half_z - margin;
    t.position.x = t.position.x.clamp(-lx, lx);
    t.position.z = t.position.z.clamp(-lz, lz);
}

/// 원(몸)을 상자 밖으로 밀어낸다
fn push_out_of_box(t: &mut Transform, radius: f32, b: &Rect) {
    let (x, z) = (t.position.x, t.position.z);
    let cx = x.clamp(b.min_x, b.max_x);
    let cz = z.clamp(b.min_z, b.max_z);
    let (dx, dz) = (x - cx, z - cz);
    let dist_sq = dx * dx + dz * dz;
    if dist_sq > 1e-10 {
        if dist_sq < radius * radius {
            let dist = dist_sq.sqrt();
            let push = (radius - dist) / dist;
            t.position.x += dx * push;
            t.position.z += dz * push;
        }
        return;
    }
    // 중심이 상자 안: 가장 가까운 면으로 내보낸다
    let exits = [
        (x - b.min_x, -1.0, 0.0),
        (b.max_x - x, 1.0, 0.0),
        (z - b.min_z, 0.0, -1.0),
        (b.max_z - z, 0.0, 1.0),
    ];
    let (depth, sx, sz) = exits
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((0.0, 0.0, 0.0));
    t.position.x += sx * (depth + radius);
    t.position.z += sz * (depth + radius);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Door, OUTDOOR};
    use std::sync::Arc;

    fn map_with(zone: ZoneDef, extra: Vec<ZoneDef>) -> SharedMap {
        let mut zones = vec![zone];
        zones.extend(extra);
        Arc::new(WorldMap {
            zones,
            props: Vec::new(),
            fences: Vec::new(),
            buildings: Vec::new(),
            roads: Vec::new(),
            streets: Vec::new(),
            lamps: Vec::new(),
            street_items: Vec::new(),
            furniture: Vec::new(),
            seats: vec![crate::map::Seat {
                zone: OUTDOOR,
                kind: crate::map::SeatKind::Lounge,
                position: Vec3::new(3.0, 0.0, 0.0),
                yaw: 1.5,
            }],
            shops: Vec::new(),
            house_entrances: Vec::new(),
            home_exit: Vec3::ZERO,
            home_arrival: Vec3::ZERO,
        })
    }

    fn open_field() -> ZoneDef {
        ZoneDef::empty(OUTDOOR, ZoneKind::Outdoor, 100.0, 100.0)
    }

    fn world_with(map: SharedMap, input: MoveInput) -> (World, terrive_core::ecs::Entity) {
        let mut w = World::new();
        w.insert_resource(map);
        let e = w.spawn_with((Transform::default(), Mover::default(), input));
        (w, e)
    }

    fn walk(x: f32, z: f32) -> MoveInput {
        MoveInput {
            direction: Vec3::new(x, 0.0, z),
            ..Default::default()
        }
    }

    #[test]
    fn walks_forward() {
        let (mut w, e) = world_with(map_with(open_field(), vec![]), walk(0.0, 1.0));
        for _ in 0..20 {
            movement_system(&mut w, 0.05);
        }
        let t = w.get::<Transform>(e).unwrap();
        // 처음 0.2초 남짓은 빨라지는 중이라 조금 덜 간다
        assert!(t.position.z > 4.3 && t.position.z < 5.0, "{}", t.position.z);
        let m = w.get::<Motion>(e).unwrap();
        assert!(m.on_ground);
        assert!((m.ground_speed - 5.0).abs() < 1e-3, "다 빨라지면 걷기 속력");
    }

    /// 걷기를 켜면 천천히 걷고, 달리기 키가 걷기보다 먼저다.
    /// 바닥에 앉기·엎드리기는 그 자리에서 유지되고, 움직이면 풀린다
    #[test]
    fn walk_toggle_and_resting_in_place() {
        let slow = MoveInput {
            walk: true,
            ..walk(0.0, 1.0)
        };
        let (mut w, e) = world_with(map_with(open_field(), vec![]), slow);
        for _ in 0..20 {
            movement_system(&mut w, 0.05);
        }
        assert!((w.get::<Motion>(e).unwrap().ground_speed - 2.0).abs() < 1e-3);
        w.insert(e, MoveInput { run: true, ..slow });
        for _ in 0..20 {
            movement_system(&mut w, 0.05);
        }
        assert!((w.get::<Motion>(e).unwrap().ground_speed - 9.0).abs() < 1e-3);
        for action in [Action::SitGround, Action::Lie] {
            w.insert(
                e,
                MoveInput {
                    action,
                    ..Default::default()
                },
            );
            for _ in 0..30 {
                movement_system(&mut w, 0.05);
            }
            assert_eq!(w.get::<Motion>(e).unwrap().action, action);
            w.insert(
                e,
                MoveInput {
                    action,
                    ..walk(1.0, 0.0)
                },
            );
            movement_system(&mut w, 0.05);
            assert_eq!(w.get::<Motion>(e).unwrap().action, Action::None);
        }
    }

    /// 손을 떼면 바로 서지 않고 조금 미끄러지다 선다
    #[test]
    fn slows_down_with_momentum() {
        let (mut w, e) = world_with(map_with(open_field(), vec![]), walk(0.0, 1.0));
        for _ in 0..20 {
            movement_system(&mut w, 0.05);
        }
        w.insert(e, MoveInput::default());
        let z0 = w.get::<Transform>(e).unwrap().position.z;
        movement_system(&mut w, 0.05);
        let m = *w.get::<Motion>(e).unwrap();
        assert!(m.ground_speed > 0.0 && m.ground_speed < 5.0, "줄어드는 중");
        for _ in 0..10 {
            movement_system(&mut w, 0.05);
        }
        let z1 = w.get::<Transform>(e).unwrap().position.z;
        assert!(z1 > z0 + 0.2 && z1 < z0 + 1.0, "조금 미끄러짐: {}", z1 - z0);
        assert_eq!(w.get::<Motion>(e).unwrap().ground_speed, 0.0, "결국 선다");
    }

    /// 점프 키를 오래 누르면 높이, 짧게 누르면 낮게 뛴다
    #[test]
    fn held_jump_goes_higher() {
        let peak = |held: bool| {
            let (mut w, e) = world_with(
                map_with(open_field(), vec![]),
                MoveInput {
                    jump: true,
                    jump_held: true,
                    ..Default::default()
                },
            );
            movement_system(&mut w, 1.0 / 60.0);
            w.insert(
                e,
                MoveInput {
                    jump_held: held,
                    ..Default::default()
                },
            );
            let mut top: f32 = 0.0;
            for _ in 0..120 {
                movement_system(&mut w, 1.0 / 60.0);
                top = top.max(w.get::<Transform>(e).unwrap().position.y);
            }
            top
        };
        let (high, low) = (peak(true), peak(false));
        assert!(high > 1.1 && high < 1.5, "높이 뛰기: {high}");
        assert!(low < high * 0.6, "낮게 뛰기: {low} / {high}");
    }

    /// 착지 직전에 누른 점프도 땅에 닿자마자 뛴다
    #[test]
    fn buffered_jump_fires_on_landing() {
        let (mut w, e) = world_with(map_with(open_field(), vec![]), MoveInput::default());
        w.insert(e, Transform::at(Vec3::new(0.0, 0.15, 0.0)));
        w.insert(
            e,
            MoveInput {
                jump: true,
                ..Default::default()
            },
        );
        movement_system(&mut w, 1.0 / 60.0);
        w.insert(e, MoveInput::default());
        let mut jumped = false;
        let mut landed = false;
        for _ in 0..30 {
            movement_system(&mut w, 1.0 / 60.0);
            let m = *w.get::<Motion>(e).unwrap();
            landed |= m.on_ground;
            jumped |= landed && m.vertical_speed > 0.0;
        }
        assert!(jumped, "미리 누른 점프가 착지 때 나감");
    }

    #[test]
    fn blocked_by_circle() {
        let mut zone = open_field();
        zone.circles.push((Vec3::new(0.0, 0.0, 3.0), 1.0));
        let (mut w, e) = world_with(map_with(zone, vec![]), walk(0.0, 1.0));
        for _ in 0..40 {
            movement_system(&mut w, 0.05);
        }
        let z = w.get::<Transform>(e).unwrap().position.z;
        assert!(z < 3.0 - 1.0 - 0.4 + 1e-3, "장애물 앞에서 멈춤: z={z}");
    }

    #[test]
    fn blocked_by_box_and_slides_along_it() {
        let mut zone = open_field();
        zone.boxes.push(Rect::new(-5.0, 3.0, 5.0, 4.0));
        // 비스듬히 벽에 부딪히면 벽을 따라 미끄러진다
        let (mut w, e) = world_with(map_with(zone, vec![]), walk(0.6, 0.8));
        for _ in 0..20 {
            movement_system(&mut w, 0.05);
        }
        let p = w.get::<Transform>(e).unwrap().position;
        assert!(p.z <= 3.0 - 0.4 + 1e-3, "벽을 뚫음: {p:?}");
        assert!(p.x > 2.5, "벽을 따라 옆으로 가야 함: {p:?}");
    }

    #[test]
    fn box_pushes_out_when_inside() {
        let mut t = Transform::at(Vec3::new(0.0, 0.0, 0.4));
        push_out_of_box(&mut t, 0.4, &Rect::new(-1.0, -1.0, 1.0, 0.5));
        assert!((t.position.z - 0.9).abs() < 1e-5, "{:?}", t.position);
    }

    #[test]
    fn door_moves_to_other_zone() {
        let mut outside = open_field();
        outside.boxes.push(Rect::new(-5.0, -10.0, 5.0, -4.0));
        outside.doors.push(Door {
            trigger: Rect::new(-1.0, -4.0, 1.0, -3.2),
            to_zone: 7,
            to_position: Vec3::new(0.0, 0.0, 2.0),
            to_yaw: 1.0,
        });
        let inside = ZoneDef::empty(7, ZoneKind::Indoor, 5.0, 5.0);
        let (mut w, e) = world_with(map_with(outside, vec![inside]), walk(0.0, -1.0));
        for _ in 0..40 {
            movement_system(&mut w, 0.05);
        }
        assert_eq!(w.get::<InZone>(e).unwrap().0, 7, "문으로 들어감");
        // 실내 벽 안에 머문다
        let p = w.get::<Transform>(e).unwrap().position;
        assert!(p.z.abs() <= 5.0 && p.x.abs() <= 5.0);
    }

    #[test]
    fn sits_on_nearby_seat_and_stands_up_by_moving() {
        let sit = MoveInput {
            action: Action::Sit(0),
            ..Default::default()
        };
        // 너무 멀면 앉지 못한다
        let (mut w, e) = world_with(map_with(open_field(), vec![]), sit);
        w.insert(e, Transform::at(Vec3::new(-3.0, 0.0, 0.0)));
        movement_system(&mut w, 0.05);
        assert_eq!(w.get::<Motion>(e).unwrap().action, Action::None);

        // 가까우면 자리에 맞춰 앉는다
        w.insert(e, Transform::at(Vec3::new(2.0, 0.0, 0.5)));
        movement_system(&mut w, 0.05);
        let t = *w.get::<Transform>(e).unwrap();
        assert_eq!(w.get::<Motion>(e).unwrap().action, Action::Sit(0));
        assert!((t.position - Vec3::new(3.0, 0.0, 0.0)).length() < 1e-6);
        assert!((t.yaw - 1.5).abs() < 1e-6);

        // 없는 자리
        w.insert(
            e,
            MoveInput {
                action: Action::Sit(9),
                ..Default::default()
            },
        );
        movement_system(&mut w, 0.05);
        assert_eq!(w.get::<Motion>(e).unwrap().action, Action::None);

        // 움직이면 일어난다
        w.insert(
            e,
            MoveInput {
                action: Action::Sit(0),
                ..walk(1.0, 0.0)
            },
        );
        movement_system(&mut w, 0.05);
        assert_eq!(w.get::<Motion>(e).unwrap().action, Action::None);
        assert!(w.get::<Transform>(e).unwrap().position.x > 3.0);
    }

    #[test]
    fn jump_lands_again() {
        let (mut w, e) = world_with(
            map_with(open_field(), vec![]),
            MoveInput {
                jump: true,
                ..Default::default()
            },
        );
        movement_system(&mut w, 0.05);
        assert!(w.get::<Transform>(e).unwrap().position.y > 0.0);
        w.insert(e, MoveInput::default());
        for _ in 0..40 {
            movement_system(&mut w, 0.05);
        }
        assert_eq!(w.get::<Transform>(e).unwrap().position.y, 0.0);
    }

    fn run_ticks(w: &mut World, n: usize) {
        for _ in 0..n {
            movement_system(w, 1.0 / 60.0);
        }
    }

    /// 벽(4m 집)으로 뛰어 붙어 기어오르고, 꼭대기에서 지붕 위로 올라선다
    #[test]
    fn climbs_wall_and_pulls_up_onto_roof() {
        let mut zone = open_field();
        zone.solids
            .push(Solid::flat(Rect::new(-5.0, 2.0, 5.0, 8.0), 4.0, true));
        let (mut w, e) = world_with(map_with(zone, vec![]), walk(0.0, 1.0));
        run_ticks(&mut w, 60);
        assert!(
            w.get::<Transform>(e).unwrap().position.z < 2.0,
            "벽 앞에서 멈춤"
        );
        assert_eq!(
            w.get::<Motion>(e).unwrap().climb,
            Vec3::ZERO,
            "그냥 걸어서는 안 붙는다"
        );
        w.insert(
            e,
            MoveInput {
                jump: true,
                ..walk(0.0, 1.0)
            },
        );
        run_ticks(&mut w, 1);
        let m = *w.get::<Motion>(e).unwrap();
        assert!(
            (m.climb - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-3,
            "벽에 붙음: {m:?}"
        );
        // 손을 떼면 매달려 있다
        w.insert(e, MoveInput::default());
        run_ticks(&mut w, 30);
        let y = w.get::<Transform>(e).unwrap().position.y;
        assert!(y.abs() < 1e-3 && w.get::<Motion>(e).unwrap().climb != Vec3::ZERO);
        // 계속 밀면 올라가 지붕 위에 선다
        w.insert(e, walk(0.0, 1.0));
        run_ticks(&mut w, 150);
        let t = *w.get::<Transform>(e).unwrap();
        let m = *w.get::<Motion>(e).unwrap();
        assert!((t.position.y - 4.0).abs() < 1e-3, "지붕 위: {t:?}");
        assert!(t.position.z > 2.0 && m.on_ground && m.climb == Vec3::ZERO);
        // 지붕 끝에서 걸어 나가면 떨어져 땅에 내려온다
        w.insert(e, walk(0.0, -1.0));
        run_ticks(&mut w, 120);
        let t = *w.get::<Transform>(e).unwrap();
        assert!(t.position.y == 0.0 && t.position.z < 2.0, "{t:?}");
    }

    /// 벽에서 점프하면 벽을 박차고 뒤로 뛴다
    #[test]
    fn wall_jump_pushes_away() {
        let mut zone = open_field();
        zone.solids
            .push(Solid::flat(Rect::new(-5.0, 2.0, 5.0, 8.0), 10.0, true));
        let (mut w, e) = world_with(map_with(zone, vec![]), walk(0.0, 1.0));
        w.insert(e, Transform::at(Vec3::new(0.0, 0.0, 1.6)));
        w.insert(
            e,
            MoveInput {
                jump: true,
                ..walk(0.0, 1.0)
            },
        );
        run_ticks(&mut w, 1);
        w.insert(e, walk(0.0, 1.0));
        run_ticks(&mut w, 40);
        let y = w.get::<Transform>(e).unwrap().position.y;
        assert!(y > 1.0, "올라감: {y}");
        w.insert(
            e,
            MoveInput {
                jump: true,
                ..Default::default()
            },
        );
        run_ticks(&mut w, 1);
        let m = *w.get::<Motion>(e).unwrap();
        assert_eq!(m.climb, Vec3::ZERO);
        assert!(m.velocity.z < -4.0 && m.vertical_speed > 4.0, "{m:?}");
    }

    /// 낮은 울타리(오를 수 없는 것)는 뛰어넘고, 벤치 위에는 올라설 수 있다
    #[test]
    fn hops_over_fence_and_stands_on_bench() {
        let mut zone = open_field();
        zone.solids
            .push(Solid::flat(Rect::new(-5.0, 2.0, 5.0, 2.25), 0.95, false));
        let (mut w, e) = world_with(map_with(zone, vec![]), walk(0.0, 1.0));
        run_ticks(&mut w, 40);
        assert!(
            w.get::<Transform>(e).unwrap().position.z < 2.0,
            "울타리에 막힘"
        );
        assert_eq!(
            w.get::<Motion>(e).unwrap().climb,
            Vec3::ZERO,
            "울타리는 못 탄다"
        );
        // 달려와서 뛴다
        w.insert(e, Transform::at(Vec3::new(0.0, 0.0, -2.0)));
        w.insert(e, Motion::default());
        run_ticks(&mut w, 30);
        w.insert(
            e,
            MoveInput {
                jump: true,
                jump_held: true,
                ..walk(0.0, 1.0)
            },
        );
        run_ticks(&mut w, 1);
        w.insert(
            e,
            MoveInput {
                jump_held: true,
                ..walk(0.0, 1.0)
            },
        );
        run_ticks(&mut w, 90);
        let t = *w.get::<Transform>(e).unwrap();
        assert!(t.position.z > 3.0 && t.position.y == 0.0, "넘어감: {t:?}");

        let mut zone = open_field();
        zone.solids
            .push(Solid::flat(Rect::new(-2.0, 0.5, 2.0, 3.0), 0.5, false));
        let (mut w, e) = world_with(map_with(zone, vec![]), MoveInput::default());
        w.insert(
            e,
            MoveInput {
                jump: true,
                ..walk(0.0, 1.0)
            },
        );
        run_ticks(&mut w, 1);
        w.insert(e, walk(0.0, 1.0));
        run_ticks(&mut w, 15);
        w.insert(e, MoveInput::default());
        run_ticks(&mut w, 40);
        let t = *w.get::<Transform>(e).unwrap();
        assert!((t.position.y - 0.5).abs() < 1e-3, "벤치 위: {t:?}");
        assert!(w.get::<Motion>(e).unwrap().on_ground);
    }

    /// 울타리 앞에서 점프하면 짚고 넘고, 차 앞에서는 위에 올라선다. 예측을 중간부터 다시 해도 같다
    #[test]
    fn vaults_over_thin_and_onto_thick() {
        let run = |solid: Solid| {
            let mut zone = open_field();
            zone.solids.push(solid);
            let jump = MoveInput {
                jump: true,
                ..walk(0.0, 1.0)
            };
            let (mut w, e) = world_with(map_with(zone, vec![]), jump);
            w.insert(
                e,
                Motion {
                    on_ground: true,
                    ..Default::default()
                },
            );
            run_ticks(&mut w, 1);
            let v = w.get::<Motion>(e).unwrap().vault.expect("넘기 시작");
            w.insert(e, walk(0.0, 1.0));
            let mut peak = 0.0f32;
            while w.get::<Motion>(e).unwrap().vault.is_some() {
                run_ticks(&mut w, 1);
                peak = peak.max(w.get::<Transform>(e).unwrap().position.y);
            }
            let p = w.get::<Transform>(e).unwrap().position;
            assert!((p - v.to).length() < 1e-3, "{p:?} {v:?}");
            assert!(peak <= solid.peak() + 1e-3);
            assert!(w.get::<Motion>(e).unwrap().ground_speed > 0.5);
            p
        };
        let p = run(Solid::flat(Rect::new(-5.0, 0.6, 5.0, 0.8), 0.95, false));
        assert!(p.z > 1.1 && p.y == 0.0, "{p:?}");
        let p = run(Solid::flat(Rect::new(-1.0, 0.6, 1.0, 5.0), 1.45, false));
        assert!((p.y - 1.45).abs() < 1e-3, "{p:?}");
    }

    /// 웅크리면 느리고, 엎드리면 더 느리다. 보는 쪽을 향하면 뒷걸음질해도 몸은 그대로다
    #[test]
    fn stances_and_facing() {
        let dist = |input: MoveInput| {
            let (mut w, e) = world_with(map_with(open_field(), vec![]), input);
            run_ticks(&mut w, 60);
            let t = *w.get::<Transform>(e).unwrap();
            (t.position.length(), t.yaw)
        };
        let with = |stance, run| MoveInput {
            stance,
            run,
            ..walk(0.0, 1.0)
        };
        let stand = dist(with(Stance::Stand, false)).0;
        let crouch = dist(with(Stance::Crouch, false)).0;
        let fast = dist(with(Stance::Crouch, true)).0;
        let prone = dist(with(Stance::Prone, false)).0;
        assert!(stand > fast && fast > crouch && crouch > prone && prone > 0.5);
        let look = Some(crate::components::Look::default().rounded());
        let (back, yaw) = dist(MoveInput {
            look,
            face_look: true,
            run: true,
            ..walk(0.0, -1.0)
        });
        assert!(yaw.abs() < 1e-3 && back < stand, "뒷걸음: {back} {yaw}");
        // 서서 뒤를 보면 몸이 따라 돌되, 윗몸으로 볼 수 있는 만큼은 남긴다
        let (_, yaw) = dist(MoveInput {
            look: Some(crate::components::Look {
                yaw: 2.5,
                pitch: 0.0,
            }),
            face_look: true,
            ..Default::default()
        });
        assert!((yaw - (2.5 - TWIST_LIMIT)).abs() < 0.02, "{yaw}");
    }

    /// 박공지붕 위를 걸으면 비탈을 따라 오르내린다
    #[test]
    fn walks_along_gable_roof() {
        let mut zone = open_field();
        zone.solids.push(Solid {
            rect: Rect::new(-5.0, -4.0, 5.0, 4.0),
            roof: crate::map::Roof::Gable {
                eave: 4.0,
                rise: 2.0,
                ridge_z: 0.0,
            },
            climbable: true,
        });
        let (mut w, e) = world_with(map_with(zone, vec![]), walk(0.0, 1.0));
        w.insert(e, Transform::at(Vec3::new(0.0, 4.0, -3.8)));
        let mut top: f32 = 0.0;
        for _ in 0..50 {
            run_ticks(&mut w, 1);
            top = top.max(w.get::<Transform>(e).unwrap().position.y);
            assert!(
                w.get::<Motion>(e).unwrap().on_ground,
                "비탈에서 붕 뜨지 않는다"
            );
        }
        assert!((top - 6.0).abs() < 0.15, "용마루: {top}");
    }

    #[test]
    fn stays_inside_world() {
        let (mut w, e) = world_with(
            map_with(open_field(), vec![]),
            MoveInput {
                direction: Vec3::X,
                run: true,
                ..Default::default()
            },
        );
        for _ in 0..400 {
            movement_system(&mut w, 0.05);
        }
        assert!(w.get::<Transform>(e).unwrap().position.x <= 99.0);
    }
}

#[cfg(test)]
mod bench {
    use super::*;
    use crate::map::OUTDOOR;

    /// 격자로 가까운 장애물만 봐도 전부 보는 것과 결과가 똑같다 (서버·클라이언트 판정이 어긋나지 않게)
    #[test]
    fn grid_matches_full_scan() {
        let map = WorldMap::build();
        let mut plain = map.clone();
        for z in &mut plain.zones {
            z.grid = Default::default();
        }
        let mover = Mover::default();
        // 도시 곳곳에서 출발해 달리고 뛰고 벽을 탄다
        for (k, start) in [
            (0.0, 0.0),
            (40.0, 25.0),
            (170.0, 80.0),
            (-40.0, -300.0),
            (20.0, -120.0),
        ]
        .into_iter()
        .enumerate()
        {
            let mut a = (
                Transform::at(Vec3::new(start.0, 0.0, start.1)),
                Motion::default(),
                OUTDOOR,
            );
            let mut b = a;
            for i in 0..3000 {
                let ang = i as f32 * 0.004 + k as f32;
                let input = MoveInput {
                    direction: Vec3::new(ang.sin(), 0.0, ang.cos()),
                    run: i % 300 < 200,
                    jump: i % 37 == 0,
                    jump_held: i % 37 < 20,
                    ..Default::default()
                };
                step(
                    &mut a.0,
                    &mut a.1,
                    &mut a.2,
                    &mover,
                    &input,
                    &map,
                    &[],
                    1.0 / 60.0,
                );
                step(
                    &mut b.0,
                    &mut b.1,
                    &mut b.2,
                    &mover,
                    &input,
                    &plain,
                    &[],
                    1.0 / 60.0,
                );
                assert_eq!(a, b, "{k}번 출발 {i}틱에서 달라짐");
            }
        }
    }

    /// 실제 도시 지도에서 이동 한 틱이 얼마나 걸리는지 (cargo test --release -- --ignored --nocapture)
    #[test]
    #[ignore]
    fn step_cost_on_city_map() {
        let map = WorldMap::build();
        let zone = map.zone(OUTDOOR).unwrap();
        eprintln!(
            "장애물: 원 {}, 상자 {}, 높이 있는 것 {}",
            zone.circles.len(),
            zone.boxes.len(),
            zone.solids.len()
        );
        let mover = Mover::default();
        let mut t = Transform::at(Vec3::new(30.0, 0.0, 30.0));
        let mut m = Motion::default();
        let mut z = OUTDOOR;
        let n = 20_000;
        let start = std::time::Instant::now();
        for i in 0..n {
            let a = i as f32 * 0.01;
            let input = MoveInput {
                direction: Vec3::new(a.sin(), 0.0, a.cos()),
                run: true,
                jump: i % 50 == 0,
                ..Default::default()
            };
            step(
                &mut t,
                &mut m,
                &mut z,
                &mover,
                &input,
                &map,
                &[],
                1.0 / 60.0,
            );
        }
        let per = start.elapsed().as_secs_f64() / n as f64 * 1e6;
        eprintln!("한 틱: {per:.2}µs (위치 {:?})", t.position);
    }
}
