//! 클라이언트 시스템: 입력 → (공용 이동 규칙) → 애니메이션 → 카메라 → 그리기 목록

use terrive_core::ecs::World;
use terrive_platform::Key;
use terrive_render::{Draw, DrawList};
use terrive_shared::components::{InZone, Motion, MoveInput, Pose, Transform};
use terrive_shared::map::{HOME, OUTDOOR, ZoneId, is_home};

use crate::Meshes;
use crate::camera::OrbitCamera;
use crate::character;
use crate::components::{CharacterLook, LocalPlayer, Model, NightLight, WalkAnim};
use crate::controls::Control;
use crate::input::Input;

const MOUSE_SENSITIVITY: f32 = 0.005;
const KEY_TURN_SPEED: f32 = 2.2;

/// 키보드·마우스 → 카메라 회전과 로컬 플레이어의 MoveInput
pub fn player_input(world: &mut World, dt: f32) {
    world.resource_scope(|world, input: &mut Input| {
        let camera = world.resource_mut::<OrbitCamera>();
        // 마우스가 갇혀 있으면 움직이기만 해도, 아니면 우클릭으로 끌 때 시점이 돈다
        if input.captured || input.right_mouse {
            let k = MOUSE_SENSITIVITY * input.bindings.sensitivity;
            let flip = if input.bindings.invert_y { -1.0 } else { 1.0 };
            camera.rotate(-input.mouse_delta.0 * k, input.mouse_delta.1 * k * flip);
        }
        let b = &input.bindings;
        let turn = axis(
            input,
            &[b.key(Control::TurnLeft), Key::Left],
            &[b.key(Control::TurnRight), Key::Right],
        );
        let tilt = axis(input, &[Key::Up], &[Key::Down]);
        camera.rotate(turn * KEY_TURN_SPEED * dt, tilt * KEY_TURN_SPEED * 0.5 * dt);
        camera.zoom(input.scroll);
        if input.control_pressed(Control::BigMap)
            && let Some(state) = world.try_resource_mut::<crate::minimap::MapState>()
        {
            state.big = !state.big;
        }
        if input.control_pressed(Control::Walk) {
            input.walk_mode = !input.walk_mode;
            if let Some(state) = world.try_resource_mut::<crate::actions::ActionState>() {
                state.notify(if input.walk_mode {
                    "걷기"
                } else {
                    "걷기 끄기"
                });
            }
        }
        let camera = world.resource_mut::<OrbitCamera>();

        let (forward, right) = (camera.forward(), camera.right());
        let ahead = axis(input, &[b.key(Control::Forward)], &[b.key(Control::Back)]);
        let side = axis(input, &[b.key(Control::Right)], &[b.key(Control::Left)]);
        let move_input = MoveInput {
            direction: (forward * ahead + right * side).normalize(),
            run: input.control_held(Control::Run),
            walk: input.walk_mode,
            jump: input.control_pressed(Control::Jump),
            jump_held: input.control_held(Control::Jump),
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
    let poses: Vec<(terrive_core::ecs::Entity, Pose)> = world
        .query::<WalkAnim>()
        .map(|(e, _)| (e, world.get::<Pose>(e).copied().unwrap_or_default()))
        .collect();
    for (e, pose) in poses {
        let Some(motion) = world.get::<Motion>(e).copied() else {
            continue;
        };
        let yaw = world.get::<Transform>(e).map_or(0.0, |t| t.yaw);
        // 방금 한 말의 감정은 잠깐 얼굴에 남는다
        let chat = world
            .get::<crate::components::ChatBubble>(e)
            .filter(|b| {
                b.remaining > crate::components::BUBBLE_SECS - crate::expression::CHAT_FACE_SECS
            })
            .and_then(|b| crate::expression::Expression::from_chat(&b.text));
        let Some(anim) = world.get_mut::<WalkAnim>(e) else {
            continue;
        };
        anim.clock = (anim.clock + dt) % 1000.0;
        let climbing = motion.climb != terrive_math::Vec3::ZERO;
        // 걸음은 걸은 거리에 맞춰 (발이 미끄러지지 않게), 벽 타기는 오른 높이에 맞춰
        let blend = anim.blend.get_or_insert_with(|| {
            crate::skeleton::Blend::settled(pose, motion.ground_speed, motion.on_ground)
        });
        let stride = if climbing {
            motion.vertical_speed.abs() * 2.4
        } else {
            crate::skeleton::stride_rate(motion.ground_speed, blend.speed)
        };
        if stride > 0.01 {
            anim.phase = (anim.phase + dt * stride) % (std::f32::consts::TAU * 64.0);
        }
        blend.step(pose, motion.ground_speed, motion.on_ground, dt);
        blend.step_climb(climbing, dt);
        let blend_now = *blend;
        let (phase, clock) = (anim.phase, anim.clock);
        anim.body.step(
            motion.ground_speed,
            yaw,
            if climbing { 0.0 } else { motion.vertical_speed },
            motion.on_ground || climbing,
            phase,
            clock,
            dt,
        );
        // 윗몸은 목표 자세를 늦게 따라온다 (팔뚝·손이 한 박자 늦게): 목표는 늦게 따라오기를 뺀 자세
        let target = crate::skeleton::animate(&crate::skeleton::Drive {
            blend: blend_now,
            phase,
            time: clock,
            vertical: motion.vertical_speed,
            hip_height: crate::skeleton::Bone::Hips.pivot().y,
            pivots: crate::skeleton::default_pivots(),
            dynamics: anim.body.without_follow(),
        });
        anim.body.follow_step(&target, dt);
        let situation = crate::expression::Situation {
            vertical_speed: motion.vertical_speed,
            on_ground: motion.on_ground,
            ground_speed: motion.ground_speed,
            climbing,
            chat,
        };
        let (blend, body) = (*blend, anim.body);
        anim.mood.step(&situation, &blend, &body, dt);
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

/// 지금 있는 곳 이름: 집이면 누구의 집, 바깥이면 동네 이름 (도심, 주택가...), 실내면 구역 이름
pub fn place_name(world: &World, zone: ZoneId) -> String {
    if let Some(home) = crate::home::place_name(world, zone) {
        return home;
    }
    if zone == OUTDOOR
        && let Some((_, t, _)) = world.query2::<Transform, LocalPlayer>().next()
    {
        return terrive_shared::city::district_at(t.position.x, t.position.z)
            .name()
            .to_string();
    }
    world
        .resource::<terrive_shared::map::SharedMap>()
        .zone(zone)
        .map_or("", |z| z.name)
        .to_string()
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
/// 불 켜진 창문 색
const WINDOW_LIT: [f32; 3] = [1.0, 0.82, 0.45];

/// 위치로 정하는 0~1 값 (창문마다 켜질지 정할 때)
fn position_hash(x: f32, z: f32, y: f32) -> f32 {
    let v = (x * 12.9898 + z * 78.233 + y * 37.719).sin() * 43_758.547;
    v - v.floor()
}

/// `night`: 밤인 정도 (0 낮 ~ 1 밤). 창문과 가로등 불빛에 쓴다.
/// `eye`: 카메라 위치 (먼 것은 건너뛰고, 멀리 있는 집은 간단한 모양으로)
pub fn collect_draws(
    world: &World,
    zone: ZoneId,
    night: f32,
    eye: terrive_math::Vec3,
    out: &mut DrawList,
) {
    out.clear();
    let here = |e| visible_in(world.get::<InZone>(e).copied().unwrap_or_default().0, zone);
    for (e, t, model) in world.query2::<Transform, Model>() {
        if !here(e) {
            continue;
        }
        let (dx, dz) = (t.position.x - eye.x, t.position.z - eye.z);
        let dist = (dx * dx + dz * dz).sqrt();
        if let Some(range) = world.get::<crate::components::ViewRange>(e)
            && dist > range.0
        {
            continue;
        }
        let parts = match world.get::<crate::components::Lod>(e) {
            Some(lod) if dist > lod.distance => &lod.far,
            _ => &model.parts,
        };
        let base = t.matrix();
        out.extend(parts.iter().map(|p| {
            let transform = base * p.local;
            let (color, glow) = match p.night {
                NightLight::None => (p.color, 0.0),
                NightLight::Lamp => (p.color, night),
                NightLight::Window => {
                    let at = transform.transform_point(terrive_math::Vec3::ZERO);
                    // 열에 일곱 집쯤 불이 켜져 있다
                    if night > 0.0 && position_hash(at.x, at.z, at.y) < 0.7 {
                        let c = p.color;
                        let mix = |a: f32, b: f32| a + (b - a) * night;
                        (
                            [
                                mix(c[0], WINDOW_LIT[0]),
                                mix(c[1], WINDOW_LIT[1]),
                                mix(c[2], WINDOW_LIT[2]),
                            ],
                            night * 0.85,
                        )
                    } else {
                        (p.color, 0.0)
                    }
                }
            };
            Draw {
                mesh: p.mesh,
                transform,
                color,
                outline: p.outline,
                glow,
                surface: p.surface,
                material: p.material,
                skin: None,
            }
        }));
    }
    let meshes = world.resource::<Meshes>();
    if zone == OUTDOOR
        && let Some(meadow) = world.try_resource::<crate::nature::Meadow>()
    {
        meadow.draws(eye, meshes, out);
    }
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
        let mine = world.has::<crate::components::LocalPlayer>(e);
        // 1인칭에서는 내 캐릭터를 그리지 않는다 (눈이 머리 속에 있다)
        if mine
            && world
                .try_resource::<OrbitCamera>()
                .is_some_and(|c| c.first_person)
        {
            continue;
        }
        let rig = world
            .try_resource::<crate::models::Models>()
            .and_then(|m| m.rig_for(look, mine));
        character::draw(t, look, &anim, &motion, stance, meshes, rig, out);
    }
}
