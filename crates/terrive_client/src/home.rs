//! 집: 서버가 보내 준 가구를 화면에 놓고, 이웃 목록을 기억한다.

use terrive_core::ecs::{Entity, World};
use terrive_shared::home::DecorPiece;
use terrive_shared::map::{ZoneId, home_zone_of, is_home};

use crate::Meshes;
use crate::net::{NetClient, NetState};

#[derive(Default)]
pub struct HomeView {
    /// 지금 가구를 받아 둔 집 구역
    pub zone: Option<ZoneId>,
    pub owner: String,
    pub pieces: Vec<DecorPiece>,
    entities: Vec<Entity>,
    /// 지금 집에 있는 이웃 (엔티티, 이름)
    pub neighbors: Vec<(u64, String)>,
}

/// 서버가 보낸 가구 목록을 반영한다. 같은 내용이면 아무것도 하지 않는다.
pub fn apply_decor(world: &mut World, zone: ZoneId, owner: String, pieces: Vec<DecorPiece>) {
    let view = world.resource_mut::<HomeView>();
    if view.zone == Some(zone) && view.pieces == pieces && view.owner == owner {
        return;
    }
    let old = std::mem::take(&mut view.entities);
    for e in old {
        world.despawn(e);
    }
    let entities = match world.try_resource::<Meshes>().copied() {
        Some(meshes) => crate::scenery::spawn_decor(world, zone, &pieces, &meshes),
        None => Vec::new(),
    };
    // 내 캐릭터 예측도 서버처럼 가구에 부딪히게
    if let Some(sim) = world.try_resource_mut::<crate::local::LocalSim>() {
        let obstacles = &mut sim.predictor.obstacles.0;
        obstacles.clear();
        obstacles.insert(zone, terrive_shared::home::decor_boxes(&pieces));
    }
    let view = world.resource_mut::<HomeView>();
    view.zone = Some(zone);
    view.owner = owner;
    view.pieces = pieces;
    view.entities = entities;
}

/// 놓아 둔 가구를 치운다 (캐릭터를 바꿀 때)
pub fn clear_decor(world: &mut World) {
    let old = std::mem::take(&mut world.resource_mut::<HomeView>().entities);
    for e in old {
        world.despawn(e);
    }
}

/// 내 계정 번호 (접속 중일 때)
pub fn my_account(world: &World) -> Option<u64> {
    match world.try_resource::<NetClient>().map(|n| &n.state) {
        Some(NetState::Connected { client_id, .. }) => Some(*client_id),
        _ => None,
    }
}

/// 이 구역이 내 집인지
pub fn is_my_home(world: &World, zone: ZoneId) -> bool {
    is_home(zone) && my_account(world).is_some_and(|a| home_zone_of(a) == zone)
}

/// 화면에 보일 장소 이름
pub fn place_name(world: &World, zone: ZoneId) -> Option<String> {
    if !is_home(zone) {
        return None;
    }
    if is_my_home(world, zone) {
        return Some("내 집".into());
    }
    let view = world.resource::<HomeView>();
    Some(match view.zone {
        Some(z) if z == zone && !view.owner.is_empty() => format!("{}님의 집", view.owner),
        _ => "이웃집".into(),
    })
}
