//! 지금 가야 할 곳: 첫 안내의 다음 단계, 없으면 받은 부탁. 화면과 지도에 표시한다.

use terrive_core::WorldClock;
use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_shared::components::{InZone, Transform};
use terrive_shared::guide::Guide;
use terrive_shared::map::{SharedMap, ZoneId};
use terrive_shared::people;

use crate::components::Resident;
use crate::net::MeView;

pub struct Goal {
    /// 할 일과 설명
    pub title: String,
    pub detail: String,
    pub target: Option<(ZoneId, Vec3)>,
}

/// 주민이 지금 있는 곳: 보이면 그 자리, 안 보이면 일과로 짐작한다
fn resident_place(world: &World, index: u8) -> Option<(ZoneId, Vec3)> {
    let seen = world
        .query2::<Resident, Transform>()
        .find(|(_, r, _)| r.0 == index)
        .map(|(e, _, t)| {
            (
                world.get::<InZone>(e).copied().unwrap_or_default().0,
                t.position,
            )
        });
    seen.or_else(|| {
        let hour = world.resource::<WorldClock>().hour();
        let (spot, _) = people::plan(index as usize, hour);
        people::spot_position(spot, world.resource::<SharedMap>())
    })
}

/// 가야 할 곳. 가구를 살 때 그 가게 안이면 점원 앞을 가리킨다
fn target_here(world: &World, guide: Guide) -> Option<(ZoneId, Vec3)> {
    let map = world.resource::<SharedMap>();
    let zone = crate::systems::current_zone(world);
    let inside = map
        .shops
        .iter()
        .find(|s| guide == Guide::Buy && s.zone == zone && s.outside.is_some());
    match inside {
        Some(s) if s.stock.iter().any(|(i, _)| is_furniture(*i)) => Some((zone, s.keeper.position)),
        _ => guide.target(map),
    }
}

fn is_furniture(item: terrive_shared::items::ItemId) -> bool {
    terrive_shared::items::item(item).is_some_and(|d| d.furniture.is_some())
}

pub fn goal(world: &World) -> Option<Goal> {
    let me = world.try_resource::<MeView>().filter(|m| m.known)?;
    let p = &me.progress;
    if p.guide != Guide::Done {
        let (title, detail) = p.guide.text();
        return Some(Goal {
            title: title.into(),
            detail: detail.into(),
            target: target_here(world, p.guide),
        });
    }
    let f = p.favour?;
    let who = &people::ALL[f.to as usize % people::RESIDENTS];
    let hour = world.resource::<WorldClock>().hour();
    let (spot, doing) = people::plan(f.to as usize, hour);
    // 밤에는 집에 있어 만날 수 없다
    let asleep = matches!(spot, people::Spot::Home(_));
    Some(Goal {
        title: f.text(),
        detail: if asleep {
            format!("{}: 집에 있어요. 아침에 만나요", who.name)
        } else {
            format!("{}: {doing}", who.name)
        },
        target: (!asleep).then(|| resident_place(world, f.to)).flatten(),
    })
}
