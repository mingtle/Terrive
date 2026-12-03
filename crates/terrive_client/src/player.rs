//! 플레이어: 이동, 점프, 장애물 충돌, 캐릭터 모양.
//! (3단계에서 이동 판정은 서버로 옮기고, 여기는 예측용으로 남는다.)

use terrive_math::{Mat4, Vec3, lerp_angle};
use terrive_render::{Draw, Rgb};

use crate::Meshes;
use crate::scenery::{Obstacle, WORLD_HALF};

const WALK_SPEED: f32 = 5.0;
const RUN_SPEED: f32 = 9.0;
const JUMP_SPEED: f32 = 7.0;
const GRAVITY: f32 = 20.0;
const BODY_RADIUS: f32 = 0.4;
const TURN_RATE: f32 = 12.0;

const OUTFIT: Rgb = [0.95, 0.42, 0.32];
const SKIN: Rgb = [1.00, 0.84, 0.70];
const HAT: Rgb = [0.25, 0.45, 0.95];
const EYE: Rgb = [0.08, 0.06, 0.10];
const SHADOW_BLOB: Rgb = [0.20, 0.38, 0.16];

pub struct Player {
    pub position: Vec3,
    pub facing: f32,
    vertical_speed: f32,
    walk_phase: f32,
}

impl Player {
    pub fn new() -> Self {
        Self {
            position: Vec3::ZERO,
            facing: 0.0,
            vertical_speed: 0.0,
            walk_phase: 0.0,
        }
    }

    pub fn on_ground(&self) -> bool {
        self.position.y <= 0.0
    }

    /// move_dir: 월드 기준 이동 방향 (길이 0~1)
    pub fn update(
        &mut self,
        dt: f32,
        move_dir: Vec3,
        run: bool,
        jump: bool,
        obstacles: &[Obstacle],
    ) {
        let speed = if run { RUN_SPEED } else { WALK_SPEED };
        let moving = move_dir.length() > 0.01;
        if moving {
            self.position += move_dir * (speed * dt);
            let target = move_dir.x.atan2(move_dir.z);
            self.facing = lerp_angle(self.facing, target, (TURN_RATE * dt).min(1.0));
            self.walk_phase += dt * speed * 2.2;
        } else {
            self.walk_phase = 0.0;
        }

        if jump && self.on_ground() {
            self.vertical_speed = JUMP_SPEED;
        }
        self.vertical_speed -= GRAVITY * dt;
        self.position.y += self.vertical_speed * dt;
        if self.position.y <= 0.0 {
            self.position.y = 0.0;
            self.vertical_speed = 0.0;
        }

        self.resolve_collisions(obstacles);
        let limit = WORLD_HALF - 1.0;
        self.position.x = self.position.x.clamp(-limit, limit);
        self.position.z = self.position.z.clamp(-limit, limit);
    }

    /// 원기둥 장애물에서 밀어낸다
    fn resolve_collisions(&mut self, obstacles: &[Obstacle]) {
        for o in obstacles {
            let dx = self.position.x - o.x;
            let dz = self.position.z - o.z;
            let min = o.radius + BODY_RADIUS;
            let dist_sq = dx * dx + dz * dz;
            if dist_sq < min * min && dist_sq > 1e-8 {
                let dist = dist_sq.sqrt();
                let push = (min - dist) / dist;
                self.position.x += dx * push;
                self.position.z += dz * push;
            }
        }
    }

    pub fn draws(&self, meshes: &Meshes, out: &mut Vec<Draw>) {
        let base = Mat4::from_translation(self.position) * Mat4::from_rotation_y(self.facing);
        let bob = if self.on_ground() {
            (self.walk_phase).sin().abs() * 0.08
        } else {
            0.0
        };
        let local = |pos: Vec3, scale: Vec3| base * Mat4::from_trs(pos, 0.0, scale);
        let mut add = |mesh, transform, color, outline| {
            out.push(Draw {
                mesh,
                transform,
                color,
                outline,
            })
        };

        // 땅 위 동그란 그림자 (높이 뛸수록 작아짐)
        let shadow_scale = (1.0 - self.position.y * 0.15).clamp(0.4, 1.0);
        add(
            meshes.sphere,
            Mat4::from_trs(
                Vec3::new(self.position.x, 0.01, self.position.z),
                0.0,
                Vec3::new(1.0 * shadow_scale, 0.02, 1.0 * shadow_scale),
            ),
            SHADOW_BLOB,
            false,
        );

        // 2등신 캐릭터: 몸통, 머리, 모자, 눈, 다리
        let swing = self.walk_phase.sin() * 0.12;
        add(
            meshes.cube,
            local(Vec3::new(-0.17, 0.2, swing), Vec3::new(0.2, 0.4, 0.22)),
            OUTFIT,
            true,
        );
        add(
            meshes.cube,
            local(Vec3::new(0.17, 0.2, -swing), Vec3::new(0.2, 0.4, 0.22)),
            OUTFIT,
            true,
        );
        add(
            meshes.sphere,
            local(Vec3::new(0.0, 0.7 + bob, 0.0), Vec3::new(0.75, 0.75, 0.6)),
            OUTFIT,
            true,
        );
        add(
            meshes.sphere,
            local(Vec3::new(0.0, 1.45 + bob, 0.0), Vec3::splat(0.95)),
            SKIN,
            true,
        );
        add(
            meshes.cone,
            local(Vec3::new(0.0, 1.8 + bob, -0.04), Vec3::new(0.9, 0.55, 0.9)),
            HAT,
            true,
        );
        for x in [-0.17, 0.17] {
            add(
                meshes.sphere,
                local(Vec3::new(x, 1.47 + bob, 0.43), Vec3::new(0.12, 0.17, 0.06)),
                EYE,
                false,
            );
        }
    }
}
