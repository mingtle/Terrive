//! 가게 점원: 자리를 지키고 서서 손님을 바라보고, 말을 걸면 맞이한다.
//!
//! 점원은 움직이지 않으므로 서버가 보내지 않는다. 지도에 적힌 자리에 클라이언트가 세워 두고,
//! 사고파는 판정만 서버가 한다. 내가 있는 구역의 점원만 있어서 가게가 많아도 비용이 늘지 않는다.

use terrive_core::ecs::World;
use terrive_shared::components::{Emote, InZone, Look, Motion, Pose, Transform};
use terrive_shared::map::{OUTDOOR, SharedMap, horizontal_distance};

use crate::actions::{ActionState, Window};
use crate::components::{
    BUBBLE_SECS, CharacterLook, ChatBubble, DisplayName, Keeper, LocalPlayer, WalkAnim,
};

/// 바깥 가판대의 점원은 이 거리 안에서만 세워 둔다
const NEAR: f32 = 70.0;
/// 이 거리 안의 손님을 바라본다
const NOTICE: f32 = 6.0;

/// 말을 걸고 있던 가게
#[derive(Default)]
pub struct Talking(Option<u16>);

pub fn keepers(world: &mut World, dt: f32) {
    let Some((zone, me)) = world
        .query2::<LocalPlayer, Transform>()
        .map(|(e, _, t)| {
            (
                world.get::<InZone>(e).copied().unwrap_or_default().0,
                t.position,
            )
        })
        .next()
    else {
        return;
    };
    let map = world.resource::<SharedMap>().clone();
    let here = |i: u16| {
        map.shop(i).is_some_and(|s| {
            s.zone == zone && (zone != OUTDOOR || horizontal_distance(s.position, me) < NEAR)
        })
    };
    let standing: Vec<_> = world.query::<Keeper>().map(|(e, k)| (e, k.shop)).collect();
    for (e, _) in standing.iter().filter(|(_, i)| !here(*i)) {
        world.despawn(*e);
    }
    for i in (0..map.shops.len() as u16).filter(|i| here(*i)) {
        if !standing.iter().any(|(_, s)| *s == i) {
            stand(world, &map, i, zone != OUTDOOR);
        }
    }

    // 말을 걸면 인사하고, 떠나면 배웅한다
    let now = match world.resource::<ActionState>().window {
        Window::Shop(i) => Some(i),
        _ => None,
    };
    let before = world
        .try_resource::<Talking>()
        .and_then(|t| t.0)
        .filter(|i| here(*i));
    if now != before {
        if let Some(i) = before {
            act(world, i, Pose::Emote(Emote::Bow), 1.9, "또 오세요!");
        }
        if let Some(i) = now {
            let hello = map.shop(i).map_or("", |s| s.keeper.hello);
            act(world, i, Pose::Wave, 1.6, hello);
        }
    }
    world.insert_resource(Talking(now));
    // 거래가 끝나면 고개 숙여 고마워한다 (말은 창에 적힌다)
    let thanks = world
        .try_resource_mut::<crate::windows::Windows>()
        .is_some_and(|w| w.take_thanks());
    if let Some(i) = now.filter(|_| thanks) {
        act(world, i, Pose::Emote(Emote::Bow), 1.6, "고마워요!");
    }

    let all: Vec<_> = world
        .query2::<Keeper, Transform>()
        .map(|(e, k, t)| (e, *k, t.position))
        .collect();
    for (e, mut k, at) in all {
        if let Some((_, left)) = &mut k.act {
            *left -= dt;
            if *left <= 0.0 {
                k.act = None;
            }
        }
        world.insert(e, k.act.map_or(Pose::Stand, |(p, _)| p));
        world.insert(e, k);
        let to = me - at;
        world.insert(
            e,
            Motion {
                on_ground: true,
                look: (to.length() < NOTICE).then(|| Look {
                    yaw: to.x.atan2(to.z),
                    pitch: 0.0,
                }),
                ..Default::default()
            },
        );
    }
}

fn stand(world: &mut World, map: &SharedMap, shop: u16, greet: bool) {
    let Some(s) = map.shop(shop) else {
        return;
    };
    let k = &s.keeper;
    let e = world.spawn_with((
        Transform::at(k.position).with_yaw(k.yaw),
        Motion {
            on_ground: true,
            ..Default::default()
        },
        WalkAnim {
            clock: shop as f32 * 1.7,
            ..Default::default()
        },
        CharacterLook::from_avatar(k.avatar),
        InZone(s.zone),
        DisplayName(format!("점원 {}", k.name)),
    ));
    // 들어서면 손을 흔들어 맞는다
    let act = greet.then_some((Pose::Wave, 1.8));
    world.insert(e, Pose::Stand);
    world.insert(e, Keeper { shop, act });
}

fn act(world: &mut World, shop: u16, pose: Pose, seconds: f32, says: &str) {
    let Some(e) = world
        .query::<Keeper>()
        .find(|(_, k)| k.shop == shop)
        .map(|(e, _)| e)
    else {
        return;
    };
    world.insert(
        e,
        Keeper {
            shop,
            act: Some((pose, seconds)),
        },
    );
    world.insert(
        e,
        ChatBubble {
            text: says.into(),
            remaining: BUBBLE_SECS,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use terrive_shared::map::WorldMap;

    fn world_at(zone: u16, at: terrive_math::Vec3) -> (World, terrive_core::ecs::Entity) {
        let mut w = World::new();
        w.insert_resource::<SharedMap>(WorldMap::shared());
        w.insert_resource(ActionState::default());
        let me = w.spawn_with((LocalPlayer, Transform::at(at), InZone(zone)));
        (w, me)
    }

    /// 가게에 들어가면 그 가게 점원 하나만 서 있고, 말을 걸면 인사말이 뜨고, 나가면 사라진다
    #[test]
    fn a_keeper_greets_and_leaves_with_the_room() {
        let map = WorldMap::build();
        let shop = map.shops.iter().position(|s| s.outside.is_some()).unwrap() as u16;
        let s = map.shop(shop).unwrap();
        let (mut w, me) = world_at(s.zone, s.position);
        keepers(&mut w, 0.1);
        let found: Vec<_> = w.query::<Keeper>().map(|(e, k)| (e, k.shop)).collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, shop);
        assert!(!w.has::<ChatBubble>(found[0].0));
        w.resource_mut::<ActionState>().window = Window::Shop(shop);
        keepers(&mut w, 0.1);
        let says = &w.get::<ChatBubble>(found[0].0).unwrap().text;
        assert_eq!(says, s.keeper.hello);
        w.resource_mut::<ActionState>().window = Window::None;
        w.insert(me, InZone(OUTDOOR));
        w.insert(me, Transform::at(terrive_math::Vec3::new(300.0, 0.0, 0.0)));
        keepers(&mut w, 0.1);
        assert_eq!(w.query::<Keeper>().count(), 0);
    }
}
