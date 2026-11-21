//! Refreshes of loot containers no save carries (a SpawnGroup's, `populate::pinned::unsave`):
//! vanilla started their countdowns before the capture, so a replay with recorded clocks
//! refreshes them at vanilla's `loot` ticks (the countdown restart `SpawnLoot` ends with) instead
//! of on a countdown of ours. A missed refresh would also hand its pinned loot draws to the next
//! container that refreshes.

use bevy_ecs::prelude::*;

use super::{LOOT_REACH, entity, now};
use crate::gather::pins::SpawnPins;
use crate::loot::LootInventory;
use crate::persist::save_list::SaveList;

/// Whether `e`'s refreshes are vanilla's recorded ones (see the module doc).
pub fn by_ticks(world: &World, e: Entity) -> bool {
    world.get_resource::<SpawnPins>().is_some_and(|p| p.clocks.recorded) && !world.resource::<SaveList>().contains(e)
}

/// port: LootContainer.SpawnLoot (the countdown's invoke) of those containers whose recorded
/// restart is due, in `Time.time` order.
#[crate::probe::hit]
pub fn refreshes(world: &mut World) {
    let now = now(world);
    let Some(p) = world.get_resource::<SpawnPins>().filter(|p| p.clocks.recorded) else {
        return;
    };
    let mut due: Vec<(f32, u64)> = p
        .clocks
        .loot
        .iter()
        .filter_map(|(id, q)| Some((f32::from_bits(q.front()?.tt?), id)))
        .filter(|&(at, _)| at > now.loaded && at <= now.game && at >= now.game - LOOT_REACH)
        .filter_map(|(at, id)| Some((at, id.parse().ok()?)))
        .collect();
    due.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, id) in due {
        let Some(e) = entity(world, id).filter(|&e| world.get::<LootInventory>(e).is_some() && by_ticks(world, e)) else {
            continue;
        };
        crate::loot::refresh::spawn_loot(world, e);
    }
}
