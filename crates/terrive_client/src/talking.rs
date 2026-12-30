//! 말을 건 상대: 점원이나 주민과 이야기하는 동안 카메라가 어깨 너머로 상대를 본다.

use terrive_core::ecs::{Entity, World};
use terrive_math::Vec3;
use terrive_shared::components::Transform;

use crate::actions::{ActionState, Window};
use crate::camera::OrbitCamera;
use crate::components::{Keeper, LocalPlayer, NetId};

/// 이야기하는 상대와 그 자리
pub fn partner(world: &World, window: Window) -> Option<(Entity, Vec3)> {
    let e = match window {
        Window::Shop(i) => world
            .query::<Keeper>()
            .find(|(_, k)| k.shop == i)
            .map(|(e, _)| e)?,
        Window::Talk(id) => world
            .query::<NetId>()
            .find(|(_, n)| n.0 == id)
            .map(|(e, _)| e)?,
        Window::None | Window::Homes => return None,
    };
    Some((e, world.get::<Transform>(e)?.position))
}

/// 지금 누군가와 이야기하는 중인지
pub fn is_talking(world: &World) -> bool {
    world
        .try_resource::<ActionState>()
        .is_some_and(|a| matches!(a.window, Window::Shop(_) | Window::Talk(_)))
}

#[derive(Default)]
struct Before(Window);

/// 말을 막 걸었으면 상대 쪽으로 시점을 돌린다. 점원은 keepers가 세우므로 그 뒤에 돈다
pub fn look_at_partner(world: &mut World, _dt: f32) {
    let window = world.resource::<ActionState>().window;
    if world.try_resource::<Before>().map(|b| b.0) == Some(window) {
        return;
    }
    world.insert_resource(Before(window));
    let me = world
        .query2::<LocalPlayer, Transform>()
        .map(|(_, _, t)| t.position)
        .next();
    if let (Some((_, at)), Some(me)) = (partner(world, window), me)
        && let Some(camera) = world.try_resource_mut::<OrbitCamera>()
    {
        let to = at - me;
        camera.face(to.x.atan2(to.z));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn talking_turns_the_camera_to_the_partner_once() {
        let mut w = World::new();
        w.insert_resource(ActionState::default());
        w.insert_resource(OrbitCamera::new());
        w.spawn_with((LocalPlayer, Transform::at(Vec3::ZERO)));
        w.spawn_with((NetId(7), Transform::at(Vec3::new(2.0, 0.0, 0.0))));
        look_at_partner(&mut w, 0.0);
        assert!(!is_talking(&w));
        w.resource_mut::<ActionState>().window = Window::Talk(7);
        look_at_partner(&mut w, 0.0);
        assert!(is_talking(&w));
        let c = w.resource_mut::<OrbitCamera>();
        for _ in 0..120 {
            c.follow(Vec3::ZERO, 1.0 / 60.0);
        }
        assert!(c.forward().x > 0.99, "상대를 본다");
        // 그 뒤에 손으로 돌린 시점은 그대로 둔다
        c.rotate(1.0, 0.0);
        let yaw = c.yaw;
        look_at_partner(&mut w, 0.0);
        let c = w.resource_mut::<OrbitCamera>();
        c.follow(Vec3::ZERO, 1.0);
        assert_eq!(c.yaw, yaw);
    }
}
