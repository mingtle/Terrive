//! 이동 규칙. 서버가 최종 판정에 쓰고, 클라이언트는 같은 코드로 미리 예측한다.
//! 같은 입력이면 어디서 돌려도 같은 결과가 나와야 한다.

use terrive_core::ecs::World;
use terrive_math::{Vec3, lerp_angle};

use crate::components::{Action, InZone, Motion, MoveInput, Mover, Transform};
use crate::map::{
    Rect, SEAT_REACH, SharedMap, WorldMap, ZoneDef, ZoneId, ZoneKind, horizontal_distance,
};

pub const GRAVITY: f32 = 20.0;

/// 구역마다 지도 밖에서 더해진 장애물 (집에 놓은 가구 등).
/// 서버와 클라이언트가 같은 내용을 가져야 예측이 서버 판정과 맞는다.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZoneObstacles(pub std::collections::HashMap<ZoneId, Vec<Rect>>);

impl ZoneObstacles {
    pub fn get(&self, zone: ZoneId) -> &[Rect] {
        self.0.get(&zone).map_or(&[], Vec::as_slice)
    }
}
const TURN_RATE: f32 = 12.0;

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
                motion.ground_speed = 0.0;
                motion.on_ground = true;
                return;
            }
            _ => motion.action = Action::None,
        }
    }

    let speed = if input.run {
        mover.run_speed
    } else {
        mover.walk_speed
    };

    if dir.length() > 0.01 {
        t.position += dir * (speed * dt);
        let target = dir.x.atan2(dir.z);
        t.yaw = lerp_angle(t.yaw, target, (TURN_RATE * dt).min(1.0));
        motion.ground_speed = speed * dir.length();
    } else {
        motion.ground_speed = 0.0;
    }

    let grounded = t.position.y <= 0.0;
    if input.jump && grounded {
        motion.vertical_speed = mover.jump_speed;
    }
    motion.vertical_speed -= GRAVITY * dt;
    t.position.y += motion.vertical_speed * dt;
    if t.position.y <= 0.0 {
        t.position.y = 0.0;
        motion.vertical_speed = 0.0;
    }
    motion.on_ground = t.position.y <= 0.0;

    for b in extra {
        push_out_of_box(t, mover.body_radius, b);
    }
    collide(t, mover.body_radius, def);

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
        motion.on_ground = true;
    }
}

fn collide(t: &mut Transform, radius: f32, zone: &ZoneDef) {
    // 원기둥 장애물에서 밀어내기
    for (center, r) in &zone.circles {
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
    for b in &zone.boxes {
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
        assert!((t.position.z - 5.0).abs() < 1e-3, "1초에 걷기 속도만큼");
        assert!(w.get::<Motion>(e).unwrap().on_ground);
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
