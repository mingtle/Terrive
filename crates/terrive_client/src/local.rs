//! 내 캐릭터 시뮬레이션: 고정 틱(60/s)으로 예측해서 움직이고, 화면에는 틱 사이를 이어서 그린다.
//!
//! - 입력은 틱마다 하나씩 순번을 붙여 기록하고(Predictor), 접속 중이면 서버로 보낸다.
//! - 서버 결과가 오면 net.rs가 재조정을 부른다. 위치가 조금 바뀌면 화면에서는
//!   그 차이를 잠깐 동안 나눠서 메워 순간이동처럼 보이지 않게 한다.

use terrive_core::FixedTimestep;
use terrive_core::ecs::World;
use terrive_math::{Vec3, lerp_angle};
use terrive_shared::components::{Collider, Motion, MoveInput, Transform};
use terrive_shared::prediction::{Body, Predictor};
use terrive_shared::protocol::{ClientMsg, MAX_INPUTS_PER_PACKET};
use terrive_shared::{TICK_DT, TICK_RATE};

use crate::components::LocalPlayer;
use crate::net::{NetClient, NetState};

/// 보정량이 이보다 크면 메우지 않고 바로 옮긴다 (멀리 순간이동 등)
const SNAP_DISTANCE: f32 = 3.0;
/// 화면 보정이 줄어드는 속도 (클수록 빨리)
const CORRECTION_DECAY: f32 = 10.0;
/// 한 프레임에 따라잡을 최대 틱 수 (멈췄다 돌아왔을 때 폭주 방지)
const MAX_TICKS_PER_FRAME: u32 = 8;

pub struct LocalSim {
    pub predictor: Predictor,
    timestep: FixedTimestep,
    /// 직전 틱의 몸 (틱 사이 보간용)
    previous: Body,
    /// 화면에 더할 보정 (재조정으로 생긴 차이를 천천히 없앤다)
    visual_offset: Vec3,
    /// 다음 틱에 쓸 점프 (프레임 사이에 눌렀다 뗀 것도 놓치지 않게)
    jump_pending: bool,
    obstacles: Option<Vec<(Vec3, f32)>>,
}

impl LocalSim {
    pub fn new(start: Vec3) -> Self {
        let body = Body::at(start);
        Self {
            predictor: Predictor::new(body),
            timestep: FixedTimestep::from_rate(TICK_RATE),
            previous: body,
            visual_offset: Vec3::ZERO,
            jump_pending: false,
            obstacles: None,
        }
    }

    pub fn obstacles(&mut self, world: &World) -> &[(Vec3, f32)] {
        // 풍경은 움직이지 않으므로 한 번만 모은다
        self.obstacles.get_or_insert_with(|| {
            world
                .query2::<Transform, Collider>()
                .map(|(_, t, c)| (t.position, c.radius))
                .collect()
        })
    }

    /// 서버 결과로 예측을 고친다
    pub fn reconcile(&mut self, world: &World, ack: u32, server: Body) {
        self.obstacles(world);
        let obstacles = self.obstacles.as_deref().unwrap_or(&[]);
        let fix = self.predictor.reconcile(ack, server, obstacles, TICK_DT);
        if fix.length() > SNAP_DISTANCE {
            self.visual_offset = Vec3::ZERO;
            self.previous = self.predictor.body;
        } else {
            // 화면 위치는 그대로 두고, 차이를 보정값으로 옮겨 나중에 천천히 없앤다
            self.visual_offset -= fix;
            self.previous.transform.position += fix;
        }
    }
}

/// 고정 틱으로 내 캐릭터를 예측해 움직이고, 입력을 서버로 보낸다
pub fn local_simulation(world: &mut World, dt: f32) {
    let Some((player, input)) = world
        .query2::<LocalPlayer, MoveInput>()
        .map(|(e, _, i)| (e, *i))
        .next()
    else {
        return;
    };
    world.resource_scope(|world, sim: &mut LocalSim| {
        sim.jump_pending |= input.jump;
        let ticks = sim.timestep.accumulate(dt as f64).min(MAX_TICKS_PER_FRAME);
        sim.obstacles(world);
        let obstacles = sim.obstacles.take().unwrap_or_default();
        for _ in 0..ticks {
            sim.previous = sim.predictor.body;
            let tick_input = MoveInput {
                jump: sim.jump_pending,
                ..input
            };
            sim.jump_pending = false;
            sim.predictor.predict(tick_input, &obstacles, TICK_DT);

            if let Some(net) = world.try_resource_mut::<NetClient>() {
                if matches!(net.state, NetState::Connected { .. }) {
                    let frames = sim.predictor.unacked(MAX_INPUTS_PER_PACKET);
                    if let Some(last) = frames.last() {
                        net.note_input_sent(last.seq);
                    }
                    net.send(&ClientMsg::Input { frames });
                }
            }
        }
        sim.obstacles = Some(obstacles);

        // 화면 표시: 직전 틱과 현재 틱 사이를 이어서 + 보정값
        sim.visual_offset = sim.visual_offset * (-CORRECTION_DECAY * dt).exp();
        let alpha = sim.timestep.alpha() as f32;
        let (a, b) = (sim.previous, sim.predictor.body);
        let mut shown = b.transform;
        shown.position = a.transform.position.lerp(b.transform.position, alpha) + sim.visual_offset;
        shown.position.y = shown.position.y.max(0.0);
        shown.yaw = lerp_angle(a.transform.yaw, b.transform.yaw, alpha);
        let motion: Motion = b.motion;
        world.insert(player, shown);
        world.insert(player, motion);
    });
}
