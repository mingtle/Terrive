//! 클라이언트 시스템: 입력 → (공용 이동 규칙) → 애니메이션 → 카메라 → 그리기 목록

use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_platform::Key;
use terrive_render::{Draw, DrawList};
use terrive_shared::components::{InZone, Look, Motion, MoveInput, Pose, Stance, Transform};
use terrive_shared::map::{HOME, OUTDOOR, ZoneId, is_home};

use crate::Meshes;
use crate::camera::{Framing, OrbitCamera};
use crate::character;
use crate::components::{CharacterLook, LocalPlayer, Model, NightLight, WalkAnim};
use crate::controls::{Control, Opt};
use crate::input::Input;

const MOUSE_SENSITIVITY: f32 = 0.005;
const KEY_TURN_SPEED: f32 = 2.2;
/// 이야기할 때 카메라가 비켜서는 정도 (어깨 시점의 배)
pub const TALK_SIDE: f32 = 1.5;

/// 키보드·마우스 → 카메라 회전과 로컬 플레이어의 MoveInput
pub fn player_input(world: &mut World, dt: f32) {
    // 이야기하는 동안에는 어깨 너머로 상대를 본다
    let talking = crate::talking::is_talking(world);
    world.resource_scope(|world, input: &mut Input| {
        // 감정 표현 바퀴: 열려 있는 동안 마우스는 고르는 데 쓴다
        if input.control_pressed(Control::Emotes) {
            input.wheel.show();
        }
        let choosing = input.wheel.open;
        if choosing {
            input.wheel.steer(input.mouse_delta, input.scroll);
            if !input.control_held(Control::Emotes) {
                input.chosen = input.wheel.close();
            }
        }
        let b = input.bindings.clone();
        let camera = world.resource_mut::<OrbitCamera>();
        // 어깨 시점: 마우스가 갇혀 있을 때만 (커서가 보일 때 오른쪽 단추는 시점 끌기)
        if b.is(Opt::Aim) {
            input.aim_on = input.captured && input.right_mouse;
        } else if input.captured && input.right_pressed() {
            input.aim_on = !input.aim_on;
        }
        let aiming = input.aim_on;
        // 마우스가 갇혀 있으면 움직이기만 해도, 아니면 우클릭으로 끌 때 시점이 돈다
        if (input.captured || input.right_mouse) && !choosing {
            let mut k = MOUSE_SENSITIVITY * b.get(Opt::Sensitivity);
            if camera.first_person {
                k *= b.get(Opt::FpSensitivity);
            }
            if aiming {
                k *= b.get(Opt::AimSensitivity);
            }
            let flip = if b.is(Opt::InvertY) { -1.0 } else { 1.0 };
            let up = k * b.get(Opt::Vertical) * flip;
            camera.rotate(-input.mouse_delta.0 * k, input.mouse_delta.1 * up);
        }
        let turn = axis(input, &[Key::Left], &[Key::Right]);
        let tilt = axis(input, &[Key::Up], &[Key::Down]);
        camera.rotate(turn * KEY_TURN_SPEED * dt, tilt * KEY_TURN_SPEED * 0.5 * dt);
        if !choosing {
            camera.zoom(input.scroll);
        }
        if input.control_pressed(Control::ViewSwitch) {
            camera.switch_view();
        }
        camera.free_look(input.control_held(Control::FreeLook));
        if input.control_pressed(Control::BigMap)
            && let Some(state) = world.try_resource_mut::<crate::minimap::MapState>()
        {
            state.big = !state.big;
        }
        let camera = world.resource_mut::<OrbitCamera>();

        let (forward, right) = (camera.forward(), camera.right());
        let ahead = axis(input, &[b.key(Control::Forward)], &[b.key(Control::Back)]);
        let side = axis(input, &[b.key(Control::Right)], &[b.key(Control::Left)]);
        // 저절로 달리기: 앞뒤 키나 같은 키를 누르면 멈춘다
        if input.control_pressed(Control::AutoRun) {
            input.auto_run = !input.auto_run;
        }
        if input.control_pressed(Control::Forward) || input.control_pressed(Control::Back) {
            input.auto_run = false;
        }
        let ahead = if input.auto_run { 1.0 } else { ahead };
        let moving = ahead != 0.0 || side != 0.0;
        input.steer = (ahead, side);
        // 뒷걸음이나 옆걸음으로 문에 들어서도 되돌아 나가지 않게, 누르던 키를 바꿀 때까지 곧장 간다
        if input.carry_on != Some(input.steer) || !moving {
            input.carry_on = None;
        }
        let (ahead, side) = match input.carry_on {
            Some(_) => (1.0, 0.0),
            None => (ahead, side),
        };
        let run_held = input.control_held(Control::Run);
        let run = if b.is(Opt::Run) {
            run_held
        } else {
            if input.control_pressed(Control::Run) {
                input.run_on = !input.run_on;
            }
            input.run_on &= moving;
            input.run_on
        };
        let run = (run || input.auto_run) && !aiming;

        let (stance, jump) = next_stance(input);
        input.stance = stance;
        input.lean = next_lean(input, run && moving);
        let (yaw, pitch) = camera.heading();
        let face_look = aiming || talking || camera.first_person || b.is(Opt::FaceLook);
        // 카메라가 등 뒤에 있으므로 보는 쪽은 그 반대
        let look = (face_look || b.is(Opt::HeadLook)).then(|| {
            Look {
                yaw: yaw + std::f32::consts::PI,
                pitch: -pitch,
            }
            .rounded()
        });
        // 자세에 맞는 눈높이
        let drop = match stance {
            Stance::Stand => 0.0,
            Stance::Crouch => 0.38,
            Stance::Prone => 0.82,
        };
        let fast = run && moving && stance == Stance::Stand && b.is(Opt::RunView);
        camera.want = Framing {
            drop,
            lean: input.lean as f32 * 0.32,
            aim: if aiming || talking { 1.0 } else { 0.0 },
            // 이야기할 때는 창이 오른쪽에 뜨므로 나를 더 왼쪽에 두어 상대가 보이게 한다
            side: match (talking, b.is(Opt::Shoulder)) {
                (true, _) => TALK_SIDE,
                (_, true) => -1.0,
                _ => 1.0,
            },
            fov: b.get(Opt::Fov) / 100.0 * if fast { 1.07 } else { 1.0 },
        };
        let move_input = MoveInput {
            direction: (forward * ahead + right * side).normalize(),
            run,
            walk: input.control_held(Control::Walk),
            jump,
            jump_held: stance == Stance::Stand && input.control_held(Control::Jump),
            stance,
            look,
            face_look,
            lean: input.lean,
            // 동작은 player_actions가 채운다
            ..Default::default()
        };

        let players: Vec<_> = world.query::<LocalPlayer>().map(|(e, _)| e).collect();
        for e in players {
            world.insert(e, move_input);
        }
    });
}

/// 웅크리기·엎드리기·점프 키 → (몸 자세, 이번에 뛰는지). 낮춘 자세에서 점프 키는 일어서기
fn next_stance(input: &Input) -> (Stance, bool) {
    let jump = input.control_pressed(Control::Jump);
    if input.stance != Stance::Stand && jump {
        return (Stance::Stand, false);
    }
    let mut stance = input.stance;
    for (c, opt, s) in [
        (Control::Crouch, Opt::Crouch, Stance::Crouch),
        (Control::Prone, Opt::Prone, Stance::Prone),
    ] {
        if input.control_pressed(c) {
            stance = if stance == s { Stance::Stand } else { s };
        } else if input.bindings.is(opt) && stance == s && !input.control_held(c) {
            // 누르는 동안만
            stance = Stance::Stand;
        }
    }
    (stance, jump && stance == Stance::Stand)
}

/// 기울이기 키 → 기울인 쪽. 달리거나 엎드리면 바로 선다
fn next_lean(input: &Input, running: bool) -> i8 {
    let keys = [(Control::LeanLeft, -1i8), (Control::LeanRight, 1)];
    if running || input.stance == Stance::Prone {
        return 0;
    }
    if input.bindings.is(Opt::Lean) {
        return keys
            .iter()
            .map(|(c, v)| if input.control_held(*c) { *v } else { 0 })
            .sum();
    }
    for (c, v) in keys {
        if input.control_pressed(c) {
            return if input.lean == v { 0 } else { v };
        }
    }
    input.lean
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
        // 손이 갈 자리는 이 사람의 몸으로 셈한다 (체형마다 어깨와 팔 길이가 다르다)
        let pivots = character::pivots_of(world, e);
        let Some(anim) = world.get_mut::<WalkAnim>(e) else {
            continue;
        };
        anim.clock = (anim.clock + dt) % 1000.0;
        let climbing = motion.climb != terrive_math::Vec3::ZERO;
        // 걸음은 걸은 거리에 맞춰 (발이 미끄러지지 않게), 벽 타기는 오른 높이에 맞춰
        let blend = anim
            .blend
            .get_or_insert_with(|| crate::skeleton::Blend::settled_with(pose, &motion, yaw));
        let stride = if climbing {
            motion.vertical_speed.abs() * 2.4
        } else if blend.prone > 0.5 {
            std::f32::consts::TAU * motion.ground_speed / crate::moves::CRAWL_CYCLE
        } else {
            crate::skeleton::stride_rate(motion.ground_speed, blend.speed, blend.heading[0].abs())
                + blend.turn * 8.0
        };
        if stride > 0.01 {
            anim.phase = (anim.phase + dt * stride) % (std::f32::consts::TAU * 64.0);
        }
        blend.step(pose, motion.ground_speed, motion.on_ground, dt);
        blend.step_climb(climbing, dt);
        blend.step_body(&motion, pose, yaw, dt);
        let blend_now = *blend;
        let (phase, clock) = (anim.phase, anim.clock);
        anim.body.step(
            motion.ground_speed,
            yaw,
            if climbing { 0.0 } else { motion.vertical_speed },
            motion.on_ground || climbing || motion.vault.is_some(),
            phase,
            clock,
            dt,
        );
        let spin = anim.body.spin;
        anim.body.tail.step(
            &blend_now,
            motion.ground_speed,
            motion.vertical_speed,
            spin,
            clock,
            dt,
        );
        // 윗몸은 목표 자세를 늦게 따라온다 (팔뚝·손이 한 박자 늦게): 목표는 늦게 따라오기를 뺀 자세
        let target = crate::skeleton::animate(&crate::skeleton::Drive {
            blend: blend_now,
            phase,
            time: clock,
            vertical: motion.vertical_speed,
            hip_height: pivots[crate::skeleton::Bone::Hips.index()].y,
            // 팔과 손만 따라가므로 키는 상관없다
            size: 1.0,
            pivots,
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
    character::cloth_animation(world, dt);
}

/// 카메라가 로컬 플레이어를 부드럽게 따라간다
pub fn camera_follow(world: &mut World, dt: f32) {
    let target = world
        .query2::<LocalPlayer, Transform>()
        .map(|(_, _, t)| t.position)
        .next();
    if let Some(p) = target {
        let zone = current_zone(world);
        let map = world.resource::<terrive_shared::map::SharedMap>().clone();
        let camera = world.resource_mut::<OrbitCamera>();
        // 문을 지나면 문을 등지고 본다 (꾸미는 중에는 그 시점을 지킨다)
        let moved = camera.zone.replace(zone).is_some_and(|z| z != zone);
        if moved && camera.focus.is_none() {
            camera.arrive(p, map.away_from_door(zone, p));
            if let Some(input) = world.try_resource_mut::<Input>() {
                input.carry_on = Some(input.steer);
            }
        }
        let camera = world.resource_mut::<OrbitCamera>();
        camera.follow(p, dt);
        // 바깥에서만: 실내는 벽이 낮아 넘겨다본다
        let solids = match map.zone(zone) {
            Some(z) if zone == OUTDOOR => &z.solids[..],
            _ => &[],
        };
        camera.avoid_walls(dt, |from, dir, far| {
            solids
                .iter()
                .filter_map(|s| ray_hit(s, from, dir, far))
                .min_by(f32::total_cmp)
        });
    }
}

/// 높은 장애물(건물)에 닿는 거리. 울타리·벤치처럼 낮은 것은 넘겨다본다
fn ray_hit(s: &terrive_shared::map::Solid, from: Vec3, dir: Vec3, far: f32) -> Option<f32> {
    let top = s.peak();
    if top < 2.2 || s.rect.contains(from.x, from.z) {
        return None;
    }
    let r = &s.rect;
    let (mut near, mut end) = (0.0f32, far);
    for (o, d, lo, hi) in [
        (from.x, dir.x, r.min_x, r.max_x),
        (from.z, dir.z, r.min_z, r.max_z),
        (from.y, dir.y, -1.0, top),
    ] {
        if d.abs() < 1e-6 {
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - o) / d, (hi - o) / d);
        near = near.max(a.min(b));
        end = end.min(a.max(b));
    }
    (near < end).then_some(near)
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
        if let Some(f) = world.get::<crate::components::Facing>(e)
            && (eye - t.position - f.at).dot(f.out) < 0.0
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
                .is_some_and(|c| c.first_person || c.too_close())
        {
            continue;
        }
        let models = world.try_resource::<crate::models::Models>();
        character::draw(t, look, &anim, &motion, stance, meshes, models, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use terrive_platform::Event;
    use terrive_shared::map::{Rect, Solid};

    fn tap(input: &mut Input, key: Key) -> bool {
        input.handle(Event::Key { key, pressed: true });
        let (s, jump) = next_stance(input);
        input.stance = s;
        input.lean = next_lean(input, false);
        input.end_frame();
        input.handle(Event::Key {
            key,
            pressed: false,
        });
        jump
    }

    #[test]
    fn stance_keys_toggle_and_jump_stands_up() {
        let mut i = Input::default();
        tap(&mut i, Key::C);
        assert_eq!(i.stance, Stance::Crouch);
        tap(&mut i, Key::Z);
        assert_eq!(i.stance, Stance::Prone);
        assert!(!tap(&mut i, Key::Space), "먼저 일어선다");
        assert_eq!(i.stance, Stance::Stand);
        assert!(tap(&mut i, Key::Space));
        // 누르는 동안만
        i.bindings.put(Opt::Crouch, 1.0);
        tap(&mut i, Key::C);
        assert_eq!(i.stance, Stance::Crouch);
        assert_eq!(next_stance(&i).0, Stance::Stand);
    }

    #[test]
    fn lean_holds_or_toggles() {
        let mut i = Input::default();
        tap(&mut i, Key::Q);
        assert_eq!(i.lean, -1);
        assert_eq!(next_lean(&i, false), 0, "놓으면 바로 선다");
        i.bindings.put(Opt::Lean, 0.0);
        i.lean = 0;
        tap(&mut i, Key::E);
        assert_eq!(next_lean(&i, false), 1);
        assert_eq!(next_lean(&i, true), 0, "달리면 바로 선다");
    }

    #[test]
    fn rays_stop_at_buildings() {
        let s = Solid::flat(Rect::centered(5.0, 0.0, 2.0, 4.0), 6.0, true);
        let x = Vec3::new(1.0, 0.0, 0.0);
        let eye = Vec3::new(0.0, 1.0, 0.0);
        assert!((ray_hit(&s, eye, x, 10.0).unwrap() - 4.0).abs() < 1e-4);
        assert!(ray_hit(&s, eye, x, 3.0).is_none());
        assert!(ray_hit(&s, eye, -x, 10.0).is_none());
        assert!(ray_hit(&s, Vec3::new(0.0, 8.0, 0.0), x, 10.0).is_none());
        let bench = Solid::flat(s.rect, 0.5, false);
        assert!(ray_hit(&bench, Vec3::new(0.0, 0.3, 0.0), x, 10.0).is_none());
    }

    /// 어떤 키로 들어서든 안쪽을 보며 걸어 들어가고, 나오면 건물을 등진다
    #[test]
    fn doors_turn_the_view_and_never_bounce_back() {
        use std::f32::consts::{FRAC_PI_2, PI};
        use terrive_shared::map::{BuildingKind, SharedMap, WorldMap};
        const DT: f32 = 1.0 / 60.0;
        let map: SharedMap = WorldMap::shared();
        for side in [1.0f32, -1.0] {
            let b = map
                .buildings
                .iter()
                .find(|b| {
                    b.kind != BuildingKind::House && b.interior.is_some() && b.door_side == side
                })
                .expect("양쪽 문이 다 있다");
            // (키, 그 키로 문을 향해 걸을 때 카메라가 도는 각)
            for (key, turn) in [(Key::W, 0.0), (Key::S, PI), (Key::A, -FRAC_PI_2)] {
                let start = Vec3::new(b.door_x, 0.0, b.door_z() + side * 4.0);
                let mut w = World::new();
                w.insert_resource::<SharedMap>(map.clone());
                w.insert_resource(Input::default());
                w.insert_resource(OrbitCamera::new());
                w.insert_resource(crate::local::LocalSim::new(start, map.clone()));
                w.spawn_with((
                    LocalPlayer,
                    Transform::at(start),
                    InZone(OUTDOOR),
                    MoveInput::default(),
                ));
                let into = if side > 0.0 { 0.0 } else { PI };
                w.resource_mut::<OrbitCamera>().yaw = into + turn;
                let step = |w: &mut World| {
                    player_input(w, DT);
                    crate::local::local_simulation(w, DT);
                    camera_follow(w, DT);
                    w.resource_mut::<Input>().end_frame();
                    let t = w
                        .query2::<LocalPlayer, Transform>()
                        .next()
                        .unwrap()
                        .2
                        .position;
                    (current_zone(w), t)
                };
                let press = |w: &mut World, key, pressed| {
                    w.resource_mut::<Input>()
                        .handle(Event::Key { key, pressed })
                };
                let what = format!("문 {side}, {key:?}");

                press(&mut w, key, true);
                assert!(
                    (0..400).any(|_| step(&mut w).0 != OUTDOOR),
                    "못 들어감: {what}"
                );
                let ahead = w.resource::<OrbitCamera>().forward();
                assert!(ahead.z < -0.99, "안쪽을 보지 않음: {what}");
                let first = step(&mut w).1;
                for _ in 0..45 {
                    let (zone, _) = step(&mut w);
                    assert_ne!(zone, OUTDOOR, "되돌아 나감: {what}");
                }
                assert!(step(&mut w).1.z < first.z - 0.5, "안으로 걷지 않음: {what}");
                // 손을 떼면 키는 다시 제 방향
                press(&mut w, key, false);
                step(&mut w);
                assert_eq!(w.resource::<Input>().carry_on, None);

                // 뒷걸음으로 나온다
                press(&mut w, Key::S, true);
                assert!(
                    (0..600).any(|_| step(&mut w).0 == OUTDOOR),
                    "못 나옴: {what}"
                );
                let ahead = w.resource::<OrbitCamera>().forward();
                assert!(ahead.z * side > 0.99, "건물을 등지지 않음: {what}");
                for _ in 0..60 {
                    assert_eq!(step(&mut w).0, OUTDOOR, "되돌아 들어감: {what}");
                }
            }
        }
    }
}
