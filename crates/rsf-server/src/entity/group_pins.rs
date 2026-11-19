//! A replayed window's players' `UpdateNetworkGroup` invokes vanilla had pending at their join
//! (`rsf.pins` `group_invokes_by_user`, tools/replay group_invokes.rs): the save keeps no invokes.

use bevy_ecs::prelude::*;

use super::player::Player;
use super::network::PendingGroupUpdate;
use crate::gather::pins::SpawnPins;
use crate::sim::SimTime;

/// Once the pins' clock runs, each pinned player in game gets its pending invoke: queued before
/// any of ours (`isCallingUpdateNetworkGroup` blocked those), so the earlier run stands.
pub fn seed(world: &mut World) {
    let Some(clock) = crate::populate::pinned::clock(world) else { return };
    if world.get_resource::<SpawnPins>().is_none_or(|p| p.group_invokes.is_empty()) {
        return;
    }
    let offset = f64::from(world.resource::<SimTime>().seconds()) - clock;
    let players: Vec<(Entity, u64)> = world.query::<(Entity, &Player)>().iter(world).filter(|(_, p)| p.owner.is_some()).map(|(e, p)| (e, p.userid)).collect();
    for (e, userid) in players {
        let Some(t) = world.resource_mut::<SpawnPins>().group_invokes.remove(&userid) else { continue };
        let at = (t + offset) as f32;
        let mut ent = world.entity_mut(e);
        match ent.get_mut::<PendingGroupUpdate>() {
            Some(mut p) => p.at = p.at.min(at),
            None => {
                ent.insert(PendingGroupUpdate { at, calling: true });
            }
        }
    }
}
