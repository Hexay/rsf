//! StorageMonitor's host side: its parent container's `onItemAddedRemoved` /
//! `onItemAddedToStack` / `onItemRemovedFromStack`, detected per frame from the contents.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::{IoState, with_io};
use crate::loot::LootInventory;

/// port: StorageMonitor.GetInventory — the parent's inventory, as (uid, amount) by uid.
#[crate::probe::hit]
fn contents(world: &World, e: Entity) -> Option<Vec<(u64, i32)>> {
    let parent = crate::children::parent_of(world, e)?;
    let inv = world.get::<LootInventory>(parent)?;
    let mut v: Vec<(u64, i32)> = inv.0.items.iter().map(|it| (it.uid, it.amount)).collect();
    v.sort_unstable();
    Some(v)
}

/// port: StorageMonitor.OnItemAddedRemoved — a
/// changed contents list since the last frame runs `OnContainerChanged` once. Moves within the
/// container fire none of them, so positions are left out; a monitor's first look only records.
/// port: StorageMonitor.OnItemAddedToStack
/// port: StorageMonitor.OnItemRemovedFromStack
#[crate::probe::hit]
pub fn poll(world: &mut World) {
    let list: Vec<(u64, Entity)> = {
        let s = world.resource::<IoState>();
        s.io.nodes.values().filter(|n| matches!(n.kind, Kind::StorageMonitor)).filter_map(|n| Some((n.id, *s.ents.get(&n.id)?))).collect()
    };
    world.resource_mut::<IoState>().monitors.retain(|id, _| list.iter().any(|(m, _)| m == id));
    for (id, e) in list {
        let Some(now) = contents(world, e) else { continue };
        let before = world.resource_mut::<IoState>().monitors.insert(id, now.clone());
        if before.is_some_and(|b| b != now) {
            with_io(world, |io| rsf_io::storage_monitor::on_container_changed(io, id));
        }
    }
}
