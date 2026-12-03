//! 이동 규칙. 서버가 최종 판정에 쓰고, 클라이언트는 같은 코드로 미리 예측한다.
//! 같은 입력이면 어디서 돌려도 같은 결과가 나와야 한다.

use terrive_core::ecs::World;
use terrive_math::{Vec3, lerp_angle};

use crate::WORLD_HALF;
use crate::components::{Collider, Motion, MoveInput, Mover, Transform};

pub const GRAVITY: f32 = 20.0;
const TURN_RATE: f32 = 12.0;

/// MoveInput을 가진 모든 Mover를 한 스텝 움직인다.
pub fn movement_system(world: &mut World, dt: f32) {
    let obstacles: Vec<(Vec3, f32)> = world
        .query2::<Transform, Collider>()
        .map(|(_, t, c)| (t.position, c.radius))
        .collect();

    let movers: Vec<_> = world
        .query2::<Mover, MoveInput>()
        .map(|(e, m, i)| (e, *m, *i))
        .collect();

    for (e, mover, input) in movers {
        let Some(mut t) = world.get::<Transform>(e).copied() else {
            continue;
        };
        let mut motion = world.get::<Motion>(e).copied().unwrap_or_default();
        step(&mut t, &mut motion, &mover, &input, &obstacles, dt);
        world.insert(e, t);
        world.insert(e, motion);
    }
}

/// 한 존재의 이동 한 스텝 (순수 함수: 테스트·예측·서버 판정에 공용)
pub fn step(
    t: &mut Transform,
    motion: &mut Motion,
    mover: &Mover,
    input: &MoveInput,
    obstacles: &[(Vec3, f32)],
    dt: f32,
) {
    let dir = Vec3::new(input.direction.x, 0.0, input.direction.z);
    let dir = if dir.length() > 1.0 {
        dir.normalize()
    } else {
        dir
    };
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

    // 원기둥 장애물에서 밀어내기
    for (center, radius) in obstacles {
        let dx = t.position.x - center.x;
        let dz = t.position.z - center.z;
        let min = radius + mover.body_radius;
        let dist_sq = dx * dx + dz * dz;
        if dist_sq < min * min && dist_sq > 1e-8 {
            let dist = dist_sq.sqrt();
            let push = (min - dist) / dist;
            t.position.x += dx * push;
            t.position.z += dz * push;
        }
    }

    let limit = WORLD_HALF - 1.0;
    t.position.x = t.position.x.clamp(-limit, limit);
    t.position.z = t.position.z.clamp(-limit, limit);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walker(world: &mut World, input: MoveInput) -> terrive_core::ecs::Entity {
        world.spawn_with((Transform::default(), Mover::default(), input))
    }

    #[test]
    fn walks_forward() {
        let mut w = World::new();
        let e = walker(
            &mut w,
            MoveInput {
                direction: Vec3::Z,
                ..Default::default()
            },
        );
        for _ in 0..20 {
            movement_system(&mut w, 0.05);
        }
        let t = w.get::<Transform>(e).unwrap();
        assert!((t.position.z - 5.0).abs() < 1e-3, "1초에 걷기 속도만큼");
        assert!(w.get::<Motion>(e).unwrap().on_ground);
    }

    #[test]
    fn blocked_by_collider() {
        let mut w = World::new();
        w.spawn_with((
            Transform::at(Vec3::new(0.0, 0.0, 3.0)),
            Collider { radius: 1.0 },
        ));
        let e = walker(
            &mut w,
            MoveInput {
                direction: Vec3::Z,
                ..Default::default()
            },
        );
        for _ in 0..40 {
            movement_system(&mut w, 0.05);
        }
        let z = w.get::<Transform>(e).unwrap().position.z;
        assert!(z < 3.0 - 1.0 - 0.4 + 1e-3, "장애물 앞에서 멈춤: z={z}");
    }

    #[test]
    fn jump_lands_again() {
        let mut w = World::new();
        let e = walker(
            &mut w,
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
        let mut w = World::new();
        let e = walker(
            &mut w,
            MoveInput {
                direction: Vec3::X,
                run: true,
                jump: false,
            },
        );
        for _ in 0..400 {
            movement_system(&mut w, 0.05);
        }
        assert!(w.get::<Transform>(e).unwrap().position.x <= WORLD_HALF - 1.0);
    }
}
