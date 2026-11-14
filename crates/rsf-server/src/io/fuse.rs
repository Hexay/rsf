//! ItemBasedFlowRestrictor (fuse box): `HasPassthroughItem` from its `LootInventory`, the item
//! callbacks and the fuse's decay. Item moves have no per-container hook here: [`poll`] runs the
//! callback in the frame an answer changes (vanilla: inline in the move; a broken fuse's removal
//! waits for `ItemManager.DoRemoves`, up to a second later).

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::{IoState, with_io};
use crate::loot::LootInventory;
use crate::loot::panel::Looting;

fn loss_per_sec(world: &World, e: Entity) -> f32 {
    crate::deployable::ctx::prefab(world, e)
        .and_then(|p| p.io.as_ref()?.get("passthroughItemConditionLossPerSec")?.as_f64())
        .unwrap_or(0.0) as f32
}

/// port: ItemBasedFlowRestrictor.HasPassthroughItem (GetPassthroughItem)
#[crate::probe::hit]
fn has_passthrough_item(world: &World, e: Entity) -> bool {
    let Some(c) = world.get::<LootInventory>(e).map(|c| &c.0) else { return false };
    let Some(item) = c.slot(0).map(|i| &c.items[i]) else { return false };
    if !c.allowed_items.contains(&item.itemid) {
        return false;
    }
    !(loss_per_sec(world, e) > 0.0 && item.condition.is_some_and(|(cond, _)| cond <= 0.0))
}

/// Per frame, before the IO queues: each fuse box whose answer changed runs
/// `OnItemAddedOrRemoved`.
pub fn poll(world: &mut World) {
    let boxes: Vec<(u64, Entity, bool)> = {
        let s = world.resource::<IoState>();
        s.io.nodes
            .values()
            .filter_map(|n| match n.kind {
                Kind::FlowRestrictor { has_item, .. } => Some((n.id, *s.ents.get(&n.id)?, has_item)),
                _ => None,
            })
            .collect()
    };
    for (id, e, had) in boxes {
        let has = has_passthrough_item(world, e);
        if has != had {
            with_io(world, |io| rsf_io::monument::restrictor_on_item_added_or_removed(io, id, has));
        }
    }
}

/// `HasPassthroughItem` as the node starts (ServerInit's `RefreshCurrentPassthroughItemId`).
pub fn server_init(world: &World, e: Entity) -> bool {
    has_passthrough_item(world, e)
}

/// port: ItemBasedFlowRestrictor.TickPassthroughItemDecay (+ DecayPassthroughItem) — a broken
/// fuse (not repairable) leaves the container at once.
#[crate::probe::hit]
pub fn tick_decay(world: &mut World, e: Entity) {
    let loss = loss_per_sec(world, e);
    if loss <= 0.0 || !crate::base::flags::has(world, e, crate::base::flags::ON) {
        return;
    }
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let Some(i) = inv.0.slot(0) else { return };
    let (dirty, broke) = inv.0.items[i].lose_condition(loss);
    if broke {
        let uid = inv.0.items[i].uid;
        let _ = inv.0.remove(uid);
    }
    if dirty || broke {
        inv.0.dirty = true;
        mark_looters(world, e);
    }
}

/// port: ItemBasedFlowRestrictor.TickDestroyPassthroughItem's `item.UseItem()` (the graph made
/// the `OnItemAddedOrRemoved`, so [`poll`] sees no change).
// TODO: DoRemoves' second callback (a MarkDirty) a frame or more later; the rotator's clan score;
// PassthroughItemId's sync var send.
#[crate::probe::hit]
pub fn destroy_passthrough_item(world: &mut World, e: Entity) {
    let Some(uid) = world.get::<LootInventory>(e).and_then(|inv| inv.0.slot(0).map(|i| inv.0.items[i].uid)) else { return };
    let n = crate::plugins::item_hooks::item_use_in(world, e, uid, 1);
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let Some(i) = inv.0.find(uid) else { return };
    if crate::item::take::use_item(&mut inv.0.items[i], n) {
        inv.0.items.remove(i);
    }
    inv.0.dirty = true;
    mark_looters(world, e);
}

pub(super) fn mark_looters(world: &mut World, e: Entity) {
    let looters: Vec<Entity> = world.query::<(Entity, &Looting)>().iter(world).filter(|(_, l)| l.source == Some(e)).map(|(p, _)| p).collect();
    for p in looters {
        crate::loot::panel::mark_dirty(world, p);
    }
}

/// Lockstep's boot list now runs the existing fuse boxes' decay (`determinism::start`).
pub fn hand_decay_to_lockstep(world: &mut World) {
    if let Some(mut s) = world.get_resource_mut::<IoState>() {
        let ids: Vec<u64> = s.io.nodes.values().filter(|n| matches!(n.kind, Kind::FlowRestrictor { .. })).map(|n| n.id).collect();
        for id in ids {
            s.io.cancel_invoke(id, rsf_io::tick::DECAY);
        }
    }
}
