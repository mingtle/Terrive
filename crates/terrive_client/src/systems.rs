//! 클라이언트 시스템: 입력 → (공용 이동 규칙) → 애니메이션 → 카메라 → 그리기 목록

use terrive_core::ecs::World;
use terrive_platform::Key;
use terrive_render::Draw;
use terrive_shared::components::{InZone, Motion, MoveInput, Pose, Transform};
use terrive_shared::map::{HOME, OUTDOOR, ZoneId, is_home};

use crate::Meshes;
use crate::camera::OrbitCamera;
use crate::character;
use crate::components::{CharacterLook, LocalPlayer, Model, WalkAnim};
use crate::input::Input;

const MOUSE_SENSITIVITY: f32 = 0.005;
const KEY_TURN_SPEED: f32 = 2.2;

/// 키보드·마우스 → 카메라 회전과 로컬 플레이어의 MoveInput
pub fn player_input(world: &mut World, dt: f32) {
    world.resource_scope(|world, input: &mut Input| {
        let camera = world.resource_mut::<OrbitCamera>();
        if input.right_mouse {
            camera.rotate(
                -input.mouse_delta.0 * MOUSE_SENSITIVITY,
                input.mouse_delta.1 * MOUSE_SENSITIVITY,
            );
        }
        let turn = axis(input, &[Key::Q, Key::Left], &[Key::E, Key::Right]);
        let tilt = axis(input, &[Key::Up], &[Key::Down]);
        camera.rotate(turn * KEY_TURN_SPEED * dt, tilt * KEY_TURN_SPEED * 0.5 * dt);
        camera.zoom(input.scroll);

        let (forward, right) = (camera.forward(), camera.right());
        let ahead = axis(input, &[Key::W], &[Key::S]);
        let side = axis(input, &[Key::D], &[Key::A]);
        let move_input = MoveInput {
            direction: (forward * ahead + right * side).normalize(),
            run: input.held(Key::Shift),
            jump: input.pressed(Key::Space),
            // 동작은 player_actions가 채운다
            ..Default::default()
        };

        let players: Vec<_> = world.query::<LocalPlayer>().map(|(e, _)| e).collect();
        for e in players {
            world.insert(e, move_input);
        }
    });
}

/// 양수 키를 누르면 +1, 음수 키를 누르면 -1
fn axis(input: &Input, positive: &[Key], negative: &[Key]) -> f32 {
    let pos = positive.iter().any(|k| input.held(*k)) as i32;
    let neg = negative.iter().any(|k| input.held(*k)) as i32;
    (pos - neg) as f32
}

/// 걸음 속도에 맞춰 다리·몸 흔들림 진행
pub fn walk_animation(world: &mut World, dt: f32) {
    for (_, anim, motion) in world.query2_mut::<WalkAnim, Motion>() {
        anim.clock = (anim.clock + dt) % 1000.0;
        if motion.ground_speed > 0.01 {
            anim.phase += dt * motion.ground_speed * 2.2;
        } else {
            anim.phase = 0.0;
        }
    }
}

/// 카메라가 로컬 플레이어를 부드럽게 따라간다
pub fn camera_follow(world: &mut World, dt: f32) {
    let target = world
        .query2::<LocalPlayer, Transform>()
        .map(|(_, _, t)| t.position)
        .next();
    if let Some(p) = target {
        world.resource_mut::<OrbitCamera>().follow(p, dt);
    }
}

/// 내 캐릭터가 있는 구역 (없으면 바깥)
pub fn current_zone(world: &World) -> ZoneId {
    world
        .query2::<LocalPlayer, InZone>()
        .map(|(_, _, z)| z.0)
        .next()
        .unwrap_or(OUTDOOR)
}

/// `zone`에 있는 사람에게 `entity_zone`의 것이 보이는지. 집 안에서는 공용 방 모양(HOME 틀)도 보인다.
pub fn visible_in(entity_zone: ZoneId, zone: ZoneId) -> bool {
    entity_zone == zone || (is_home(zone) && entity_zone == HOME)
}

/// 월드 → 렌더러에 넘길 그리기 목록. `zone` 구역에 있는 것만 그린다.
pub fn collect_draws(world: &World, zone: ZoneId, out: &mut Vec<Draw>) {
    out.clear();
    let here = |e| visible_in(world.get::<InZone>(e).copied().unwrap_or_default().0, zone);
    for (e, t, model) in world.query2::<Transform, Model>() {
        if !here(e) {
            continue;
        }
        let base = t.matrix();
        out.extend(model.parts.iter().map(|p| Draw {
            mesh: p.mesh,
            transform: base * p.local,
            color: p.color,
            outline: p.outline,
            glow: 0.0,
        }));
    }
    let meshes = world.resource::<Meshes>();
    for (e, t, look) in world.query2::<Transform, CharacterLook>() {
        if !here(e) {
            continue;
        }
        let anim = world.get::<WalkAnim>(e).copied().unwrap_or_default();
        let motion = world.get::<Motion>(e).copied().unwrap_or(Motion {
            on_ground: true,
            ..Default::default()
        });
        let pose = world.get::<Pose>(e).copied().unwrap_or_default();
        let bite = world.has::<crate::components::FishBite>(e);
        let stance = character::Stance { pose, bite };
        character::draw(t, look, &anim, &motion, stance, meshes, out);
    }
}
