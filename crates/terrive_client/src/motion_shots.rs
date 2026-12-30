//! 동작 확인용 그림: 동작 하나를 한 주기(또는 처음부터 끝까지) 여덟 장면으로 나눠 필름처럼 찍는다.
//! 게임과 같은 계산(걸음·용수철·섞기)을 한 동안 돌린 뒤 찍으므로, 달릴 때 옷과 꼬리가 날리는 모습까지 보인다.
//!
//! 이름: `mv_<동작>_<차림>_<방향>` (예: `--only mv_run_coat_side`). 많아서 골라야만 찍는다.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::path::Path;

use terrive_core::WorldClock;
use terrive_core::ecs::World;
use terrive_math::{Mat4, Vec3};
use terrive_render::{DrawList, Overlay, Renderer, Scene};
use terrive_shared::avatar::{Avatar, Field};
use terrive_shared::components::{Emote, InZone, Look, Motion, Pose, Stance, Transform, Vault};
use terrive_shared::map::OUTDOOR;
use terrive_shared::movement::VAULT_TIME;

use crate::camera::OrbitCamera;
use crate::components::{CharacterLook, WalkAnim};
use crate::skeleton::Bone;
use crate::{Meshes, environment, systems};

/// 한 프레임 시간. `TERRIVE_SHOT_HZ=20`처럼 느린 PC의 움직임도 볼 수 있다
fn frame_time() -> f32 {
    std::env::var("TERRIVE_SHOT_HZ")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .map_or(1.0 / 60.0, |hz| 1.0 / hz.clamp(5.0, 240.0))
}

const FRAMES: usize = 8;

/// 동작 하나: 이동 상태와, 장면 사이 시간 (초)
struct Move {
    name: &'static str,
    pose: Pose,
    motion: Motion,
    /// 도는 빠르기 (rad/s)
    turn: f32,
    step: f32,
    /// 찍기 전에 돌려 두는 시간 (초). 0이면 서 있다가 동작을 시작하는 처음부터
    warm: f32,
}

fn moves() -> Vec<Move> {
    let ground = Motion {
        on_ground: true,
        ..Default::default()
    };
    let go = |angle: f32, speed: f32, stance: Stance| Motion {
        velocity: Vec3::new(angle.sin(), 0.0, angle.cos()) * speed,
        ground_speed: speed,
        stance,
        face_look: true,
        look: Some(Look::default()),
        ..ground
    };
    use Stance::*;
    let mut v = vec![];
    let mut add = |name, pose, motion, turn, step, warm| {
        v.push(Move {
            name,
            pose,
            motion,
            turn,
            step,
            warm,
        })
    };
    let stand = Pose::Stand;
    add("idle", stand, ground, 0.0, 0.5, 1.0);
    add("fidget", stand, ground, 0.0, 6.0, 10.0);
    add("behind", stand, ground, 0.0, 0.2, 8.6);
    add("akimbo", stand, ground, 0.0, 0.2, 26.6);
    let fall = Motion {
        vertical_speed: -7.0,
        ground_speed: 4.0,
        ..Default::default()
    };
    add("fall", stand, fall, 0.0, 0.05, 0.0);
    add("walk", stand, go(0.0, 2.0, Stand), 0.0, 0.07, 1.5);
    add("jog", stand, go(0.0, 5.0, Stand), 0.0, 0.06, 1.5);
    add("run", stand, go(0.0, 9.0, Stand), 0.0, 0.043, 1.5);
    add("back", stand, go(PI, 4.0, Stand), 0.0, 0.07, 1.5);
    add("left", stand, go(FRAC_PI_2, 5.0, Stand), 0.0, 0.05, 1.5);
    add("diag", stand, go(-FRAC_PI_4, 5.0, Stand), 0.0, 0.06, 1.5);
    add("crouch", stand, go(0.0, 0.0, Crouch), 0.0, 0.5, 1.0);
    add("sneak", stand, go(0.0, 2.4, Crouch), 0.0, 0.07, 1.5);
    add("sneakrun", stand, go(0.0, 3.8, Crouch), 0.0, 0.07, 1.5);
    add("prone", stand, go(0.0, 0.0, Prone), 0.0, 0.5, 1.5);
    add("crawl", stand, go(0.0, 0.9, Prone), 0.0, 0.11, 1.5);
    add("down", stand, go(0.0, 0.0, Prone), 0.0, 0.08, 0.0);
    add("spin", stand, ground, 4.0, 0.1, 1.0);
    let lean = Motion { lean: 1, ..ground };
    add("lean", stand, lean, 0.0, 0.07, 0.0);
    let look = Motion {
        look: Some(Look {
            yaw: 0.9,
            pitch: 0.4,
        }),
        ..ground
    };
    add("look", stand, look, 0.0, 0.07, 0.0);
    let air = Motion {
        vertical_speed: 3.0,
        ground_speed: 5.0,
        ..Default::default()
    };
    add("jump", stand, air, 0.0, 0.04, 0.0);
    let over = Motion {
        vault: Some(Vault {
            to: Vec3::Z,
            over: 0.95,
            left: VAULT_TIME,
        }),
        ..Default::default()
    };
    add("vault", stand, over, 0.0, VAULT_TIME / 7.0, 0.0);
    add("sit", Pose::Sit, ground, 0.0, 0.5, 1.5);
    add("sitdown", Pose::Sit, ground, 0.0, 0.06, 0.0);
    add("ground", Pose::SitGround, ground, 0.0, 0.5, 1.5);
    add("lie", Pose::Lie, ground, 0.0, 0.4, 1.5);
    add("wave", Pose::Wave, ground, 0.0, 0.1, 0.5);
    add("clap", Pose::Clap, ground, 0.0, 0.08, 0.5);
    add("dance", Pose::Dance, ground, 0.0, 0.26, 0.5);
    add("fish", Pose::Fish, ground, 0.0, 0.5, 1.0);
    let emotes = [
        ("bow", Emote::Bow, 0.27),
        ("salute", Emote::Salute, 0.3),
        ("point", Emote::Point, 0.15),
        ("cheer", Emote::Cheer, 0.13),
        ("laugh", Emote::Laugh, 0.2),
        ("sad", Emote::Sad, 0.3),
        ("handsup", Emote::HandsUp, 0.2),
        ("thumb", Emote::ThumbsUp, 0.12),
        ("cross", Emote::CrossArms, 0.35),
        ("think", Emote::Think, 0.3),
        ("heart", Emote::Heart, 0.25),
        ("stretch", Emote::Stretch, 0.5),
        ("step", Emote::StepDance, 0.18),
        ("sway", Emote::SwayDance, 0.3),
    ];
    for (name, e, step) in emotes {
        add(name, Pose::Emote(e), ground, 0.0, step, 0.0);
    }
    v
}

fn outfits() -> [(&'static str, Avatar); 16] {
    let a = Avatar::default();
    let with = |fields: &[(Field, u8)]| fields.iter().fold(a, |a, (f, v)| a.with(*f, *v));
    [
        ("base", a),
        ("coat", with(&[(Field::Outer, 3)])),
        ("cardigan", with(&[(Field::Outer, 1)])),
        ("jacket", with(&[(Field::Body, 1), (Field::Outer, 2)])),
        ("long", with(&[(Field::BottomLength, 2)])),
        ("cape", with(&[(Field::Outer, 5)])),
        ("slim", with(&[(Field::BottomLength, 4)])),
        ("tail", with(&[(Field::Tail, 1), (Field::Ears, 1)])),
        ("boy", with(&[(Field::Body, 1)])),
        ("tee", with(&[(Field::Outfit, 3)])),
        ("tan", with(&[(Field::Body, 1), (Field::Outfit, 3)])),
        // 새 체형들
        ("giant", with(&[(Field::Body, 1), (Field::Figure, 7)])),
        ("warrior", with(&[(Field::Figure, 6)])),
        ("round", with(&[(Field::Figure, 9)])),
        ("squat", with(&[(Field::Body, 1), (Field::Figure, 10)])),
        ("thin", with(&[(Field::Body, 1), (Field::Figure, 12)])),
    ]
}

pub fn run(
    dir: &Path,
    renderer: &mut Renderer,
    source: &World,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<(), Box<dyn std::error::Error>> {
    joints(dir, renderer, source, wanted)?;
    bare_arms(dir, renderer, source, wanted)?;
    close_ups(dir, renderer, source, wanted)?;
    for m in moves() {
        for (outfit, look) in outfits() {
            for (view, yaw, pitch) in [
                ("side", 1.45f32, 0.06f32),
                ("front", 0.5, 0.06),
                ("back", 3.5, 0.2),
            ] {
                let name = format!("mv_{}_{outfit}_{view}", m.name);
                if wanted(&name) {
                    film(
                        &dir.join(name + ".png"),
                        renderer,
                        source,
                        &m,
                        look,
                        yaw,
                        pitch,
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn film(
    path: &Path,
    renderer: &mut Renderer,
    source: &World,
    m: &Move,
    look: Avatar,
    yaw: f32,
    pitch: f32,
) -> Result<(), Box<dyn std::error::Error>> {
    let meshes = *source.resource::<Meshes>();
    let mut world = World::new();
    world.insert_resource(meshes);
    world.insert_resource(source.resource::<crate::models::Models>().clone());
    world.spawn_with((
        Transform::default(),
        crate::components::Model {
            parts: vec![crate::components::Part {
                mesh: meshes.plane,
                local: Mat4::IDENTITY,
                color: [0.42, 0.55, 0.40],
                outline: false,
                night: crate::components::NightLight::None,
                surface: terrive_render::Surface::Solid,
                material: terrive_render::Material::Plain,
            }],
        },
        InZone(OUTDOOR),
    ));
    // 한 사람을 돌려 가며 장면마다 자세를 떠 둔다
    let start = Transform::default();
    let idle = Motion {
        on_ground: true,
        ..Default::default()
    };
    let e = world.spawn_with((
        start,
        idle,
        WalkAnim::default(),
        Pose::Stand,
        CharacterLook::from_avatar(look),
    ));
    let dt = frame_time();
    for _ in 0..30 {
        systems::walk_animation(&mut world, dt);
    }
    let mut turned = 0.0;
    let mut motion = m.motion;
    let mut run = |world: &mut World, seconds: f32| {
        for _ in 0..(seconds / dt).round() as usize {
            turned += m.turn * dt;
            if let Some(v) = &mut motion.vault {
                v.left = (v.left - dt).max(0.0);
            }
            world.insert(e, start.with_yaw(turned));
            world.insert(e, motion);
            world.insert(e, m.pose);
            systems::walk_animation(world, dt);
        }
    };
    run(&mut world, m.warm);
    let spacing = if m.motion.stance == Stance::Prone || m.pose == Pose::Lie {
        1.0
    } else {
        0.78
    };
    let mut frames = Vec::new();
    for _ in 0..FRAMES {
        frames.push(*world.get::<WalkAnim>(e).expect("동작"));
        run(&mut world, m.step);
    }
    world.despawn(e);
    let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
    for (f, anim) in frames.into_iter().enumerate() {
        let at = (f as f32 - (FRAMES as f32 - 1.0) / 2.0) * spacing;
        // 넘을 때는 짚는 높이에 맞춰 오르내린다
        let up = match m.motion.vault {
            Some(v) => {
                let p = f as f32 / (FRAMES - 1) as f32;
                v.over * (p / 0.45).min(1.0).min(((1.0 - p) / 0.35).min(1.0))
            }
            None => 0.0,
        };
        world.spawn_with((
            Transform::at(right * at + Vec3::Y * up),
            m.motion,
            anim,
            CharacterLook::from_avatar(look),
            InZone(OUTDOOR),
            m.pose,
        ));
    }
    shoot(
        path,
        renderer,
        &world,
        (yaw, pitch, 4.6 * spacing / 0.78),
        -0.42,
    )
}

/// 손과 팔을 가까이에서: 동작을 1초쯤 한 모습을 앞·옆·뒤에서 세 사람으로 나란히.
/// 이름: `cl_<동작>_<차림>`
fn close_ups(
    dir: &Path,
    renderer: &mut Renderer,
    source: &World,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<(), Box<dyn std::error::Error>> {
    for m in moves() {
        for (outfit, look) in outfits() {
            let name = format!("cl_{}_{outfit}", m.name);
            if !wanted(&name) {
                continue;
            }
            let mut world = World::new();
            world.insert_resource(*source.resource::<Meshes>());
            world.insert_resource(source.resource::<crate::models::Models>().clone());
            for (i, yaw) in [0.25f32, 1.35, 2.9].into_iter().enumerate() {
                let e = world.spawn_with((
                    Transform::at(Vec3::X * ((i as f32 - 1.0) * 0.86)).with_yaw(yaw),
                    m.motion,
                    WalkAnim::default(),
                    m.pose,
                    CharacterLook::from_avatar(look),
                ));
                world.insert(e, InZone(OUTDOOR));
            }
            for _ in 0..57 {
                systems::walk_animation(&mut world, 1.0 / 60.0);
            }
            shoot(
                &dir.join(name + ".png"),
                renderer,
                &world,
                (0.0, 0.05, 1.95),
                -0.05,
            )?;
        }
    }
    Ok(())
}

/// 관절 하나를 조금씩 더 꺾어 가며 다섯 사람을 나란히 세운다: 꺾인 자리가 꺼지거나 꼬이는지 본다.
/// (이름, 함께 꺾는 뼈와 끝 각도, 보는 높이)
type Bend = (&'static str, [(Bone, Vec3); 4], f32);

fn bends() -> Vec<Bend> {
    use Bone::*;
    let v = Vec3::new;
    let no = (Hair, Vec3::ZERO);
    let two = |a, x: Vec3, b| [(a, x), (b, v(x.x, -x.y, -x.z)), no, no];
    let out = |b: Bone, x: Vec3, c: Bone| {
        let mirrored = v(x.x, -x.y, -x.z);
        [
            (b, x),
            (c, mirrored),
            (ArmL, v(0.0, 0.0, 0.9)),
            (ArmR, v(0.0, 0.0, -0.9)),
        ]
    };
    vec![
        ("elbow", two(ForearmL, v(-2.4, 0.0, 0.0), ForearmR), 0.98),
        ("twist", out(HandL, v(0.0, 1.6, 0.0), HandR), 0.9),
        ("wrist", two(HandL, v(-1.2, 0.0, 0.0), HandR), 0.85),
        ("raise", two(ArmL, v(0.0, 0.0, 2.7), ArmR), 1.05),
        ("front", two(ArmL, v(-2.8, 0.0, 0.0), ArmR), 1.05),
        ("rear", two(ArmL, v(1.0, 0.0, 0.0), ArmR), 1.0),
        ("spin", two(ArmL, v(0.0, 1.5, 0.0), ArmR), 1.0),
        ("hip", [(ThighL, v(-2.0, 0.0, 0.0)), no, no, no], 0.65),
        ("seat", two(ThighL, v(-1.6, 0.0, 0.0), ThighR), 0.65),
        ("split", two(ThighL, v(0.0, 0.0, 0.8), ThighR), 0.65),
        ("knee", two(ShinL, v(2.4, 0.0, 0.0), ShinR), 0.45),
        ("ankle", two(FootL, v(0.9, 0.0, 0.0), FootR), 0.25),
        ("nod", [(Head, v(0.7, 0.0, 0.0)), no, no, no], 1.15),
        ("tilt", [(Head, v(0.0, 0.0, 0.5)), no, no, no], 1.15),
        ("turn", [(Head, v(0.0, 1.2, 0.0)), no, no, no], 1.15),
        ("waist", [(Chest, v(1.0, 0.0, 0.0)), no, no, no], 0.95),
        ("side", [(Chest, v(0.0, 0.0, 0.6)), no, no, no], 0.95),
        ("wring", [(Chest, v(0.0, 0.9, 0.0)), no, no, no], 0.95),
    ]
}

/// 이름: `jt_<관절>_<차림>_<방향>`
fn joints(
    dir: &Path,
    renderer: &mut Renderer,
    source: &World,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<(), Box<dyn std::error::Error>> {
    const STEPS: usize = 5;
    const SPACING: f32 = 0.62;
    for (name, bent, height) in bends() {
        for (outfit, look) in outfits() {
            for (view, yaw) in [("side", 1.2f32), ("front", 0.3), ("back", 3.5)] {
                let name = format!("jt_{name}_{outfit}_{view}");
                if !wanted(&name) {
                    continue;
                }
                let mut world = World::new();
                world.insert_resource(*source.resource::<Meshes>());
                world.insert_resource(source.resource::<crate::models::Models>().clone());
                let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
                for f in 0..STEPS {
                    let t = f as f32 / (STEPS - 1) as f32;
                    let mut anim = WalkAnim::default();
                    anim.body.probe = Some(bent.map(|(b, r)| {
                        (
                            b,
                            r * if b == bent[0].0 || b == bent[1].0 {
                                t
                            } else {
                                1.0
                            },
                        )
                    }));
                    world.spawn_with((
                        Transform::at(right * ((f as f32 - 2.0) * SPACING)),
                        Motion {
                            on_ground: true,
                            ..Default::default()
                        },
                        anim,
                        CharacterLook::from_avatar(look),
                        InZone(OUTDOOR),
                        Pose::Stand,
                    ));
                }
                shoot(
                    &dir.join(name + ".png"),
                    renderer,
                    &world,
                    (yaw, 0.08, 2.0),
                    height - 1.25,
                )?;
            }
        }
    }
    Ok(())
}

/// 반팔을 입고 한 팔은 펴고 한 팔은 굽힌 다섯 사람: 팔의 굵기와 살을 가까이에서 본다.
/// 이름: `fa_<몸>_<체형 묶음이나 막대>_<방향>`
fn bare_arms(
    dir: &Path,
    renderer: &mut Renderer,
    source: &World,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<(), Box<dyn std::error::Error>> {
    use terrive_shared::avatar::{REACH, at_percent};
    let percent = |i: usize| at_percent(REACH / 2 * (i as i8 - 2));
    for body in 0..2u8 {
        let base = Avatar::default()
            .with(Field::Body, body)
            .with(Field::Outfit, 3);
        let mut rows: Vec<(String, [Avatar; 5])> = vec![
            (
                "figures".into(),
                [0, 3, 6, 9, 12].map(|n| base.with(Field::Figure, n)),
            ),
            (
                "more".into(),
                [1, 5, 7, 8, 10].map(|n| base.with(Field::Figure, n)),
            ),
        ];
        // 팔 막대를 모두: 끝까지 가늘게, 근육만, 살만, 굴곡만, 끝까지 굵게
        let all = |v: i8, list: &[Field]| list.iter().fold(base, |a, f| a.with(*f, at_percent(v)));
        let thick = [
            Field::ArmWidth,
            Field::UpperArm,
            Field::ArmMuscle,
            Field::ArmFat,
            Field::ForearmWidth,
            Field::ForearmShape,
        ];
        rows.push((
            "ends".into(),
            [
                all(-REACH, &thick),
                all(REACH, &[Field::ArmMuscle, Field::ForearmShape]),
                all(REACH, &[Field::ArmFat]),
                all(REACH, &[Field::UpperArm, Field::ForearmWidth]),
                all(REACH, &thick),
            ],
        ));
        // 반팔마다, 겉옷을 걸쳤을 때, 그리고 긴소매
        let summer = [[2, 8], [2, 8]][body as usize];
        rows.push((
            "wears".into(),
            [
                base.with(Field::Outfit, summer[0]),
                base.with(Field::Outfit, summer[1]),
                base.with(Field::Outer, 1),
                base.with(Field::Outer, 6),
                base.with(Field::Outfit, 0),
            ],
        ));
        let sliders = terrive_shared::avatar::TABS
            .iter()
            .find(|t| t.1.contains(&Field::ArmWidth))
            .map_or(&[][..], |t| t.1);
        for f in sliders.iter().filter(|f| f.slides()) {
            rows.push((
                format!("{f:?}"),
                std::array::from_fn(|i| base.with(*f, percent(i))),
            ));
        }
        for (row, looks) in rows {
            for (view, yaw) in [("side", 1.2f32), ("front", 0.3), ("back", 3.5)] {
                let name = format!("fa_{body}_{row}_{view}");
                if !wanted(&name) {
                    continue;
                }
                let mut world = World::new();
                world.insert_resource(*source.resource::<Meshes>());
                world.insert_resource(source.resource::<crate::models::Models>().clone());
                let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
                for (i, look) in looks.into_iter().enumerate() {
                    let mut anim = WalkAnim::default();
                    anim.body.probe = Some([
                        (Bone::ForearmL, Vec3::new(-1.3, 0.0, 0.0)),
                        (Bone::ArmL, Vec3::new(0.0, 0.0, 0.35)),
                        (Bone::ArmR, Vec3::new(0.0, 0.0, -0.35)),
                        (Bone::Hair, Vec3::ZERO),
                    ]);
                    world.spawn_with((
                        Transform::at(right * ((i as f32 - 2.0) * 0.6)),
                        Motion {
                            on_ground: true,
                            ..Default::default()
                        },
                        anim,
                        CharacterLook::from_avatar(look),
                        InZone(OUTDOOR),
                        Pose::Stand,
                    ));
                }
                shoot(
                    &dir.join(name + ".png"),
                    renderer,
                    &world,
                    (yaw, 0.05, 1.7),
                    -0.35,
                )?;
            }
        }
    }
    Ok(())
}

/// 세워 둔 사람들을 한 장 찍는다. `view`: 카메라의 방향, 높이 각도, 거리
fn shoot(
    path: &Path,
    renderer: &mut Renderer,
    world: &World,
    (yaw, pitch, distance): (f32, f32, f32),
    lift: f32,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut draws = DrawList::default();
    let mut camera = OrbitCamera::new();
    camera.yaw = yaw;
    camera.pitch = pitch;
    camera.distance = distance;
    camera.follow(Vec3::new(0.0, lift, 0.0), 100.0);
    systems::collect_draws(world, OUTDOOR, 0.0, camera.camera().position, &mut draws);
    let mut clock = WorldClock::new(13.0, 0.0);
    clock.set(0, 13.0 * 3600.0);
    let overlay = Overlay::default();
    let scene = Scene {
        camera: camera.camera(),
        time: 12.0,
        lighting: environment::lighting(&clock),
        draws: &draws,
        bones: &draws.bones,
        overlay: &overlay,
    };
    renderer.capture(&scene)?.save_png(path)?;
    println!("[screenshot] {}", path.display());
    Ok(())
}
