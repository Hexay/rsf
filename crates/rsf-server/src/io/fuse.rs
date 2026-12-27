//! ItemBasedFlowRestrictor (fuse box): `HasPassthroughItem` from its `LootInventory`, the item
//! callbacks and the fuse's decay. Item moves have no per-container hook here: [`poll`] runs the
//! callback in the frame an answer changes (vanilla: inline in the move; a broken fuse's removal
//! waits for `ItemManager.DoRemoves`, up to a second later).

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::{IoState, with_io};
use crate::entity::saved::Restored;
use crate::entity::sync_vars;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;

fn loss_per_sec(world: &World, e: Entity) -> f32 {
    crate::deployable::ctx::prefab(world, e)
        .and_then(|p| p.io.as_ref()?.get("passthroughItemConditionLossPerSec")?.as_f64())
        .unwrap_or(0.0) as f32
}

/// port: ItemBasedFlowRestrictor.CanMoveFrom
#[crate::probe::hit]
pub fn can_move_from(world: &World, e: Entity) -> bool {
    let set = |name: &str| crate::deployable::ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(name)?.as_bool()).unwrap_or(false);
    !set("lockInventoryWhenItemPresent")
        || (set("lockOnlyWithPower") && !crate::emit::live::getters::io_is_powered(world, e))
        || !has_passthrough_item(world, e)
}

/// port: ItemBasedFlowRestrictor.HasPassthroughItem (GetPassthroughItem)
/// port: ItemBasedFlowRestrictor.GetPassthroughItem — slot 0's item, valid and not broken.
#[crate::probe::hit]
fn has_passthrough_item(world: &World, e: Entity) -> bool {
    let Some(c) = world.get::<LootInventory>(e).map(|c| &c.0) else { return false };
    let Some(item) = c.slot(0).map(|i| &c.items[i]) else { return false };
    if !c.allowed_items.contains(&item.itemid) {
        return false;
    }
    !(item.condition.is_some_and(|(cond, _)| cond <= 0.0) && loss_per_sec(world, e) > 0.0)
}

/// `PassthroughItemId`'s value: slot 0's item when it is a valid one (condition aside).
fn passthrough_item_id(world: &World, e: Entity) -> i32 {
    let Some(c) = world.get::<LootInventory>(e).map(|c| &c.0) else { return 0 };
    c.slot(0).map(|i| c.items[i].itemid).filter(|id| c.allowed_items.contains(id)).unwrap_or(0)
}

fn fuse_layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

/// port: ItemBasedFlowRestrictor.RefreshCurrentPassthroughItemId — a fuse box's var is
/// auto-saved (its `syncVars`, made at ServerInit), a gearbox's network-only (`io::gearbox`).
#[crate::probe::hit]
fn refresh_passthrough_item_id(world: &mut World, e: Entity, id: u64, gear: bool) {
    let item = passthrough_item_id(world, e);
    if gear {
        return super::gearbox::set_passthrough_item_id(world, id, item);
    }
    let held = world.get::<Restored>(e).and_then(|r| Some(r.0.base_entity.as_ref()?.sync_vars.as_ref()?.get(0..4)? == item.to_le_bytes()));
    if held == Some(true) {
        return;
    }
    let Some(b) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_mut()) else { return };
    let v = b.sync_vars.get_or_insert_with(|| vec![0; 4]);
    if v.len() < 4 || v[0..4] == item.to_le_bytes() {
        return;
    }
    v[0..4].copy_from_slice(&item.to_le_bytes());
    sync_vars::queue(world, e, 0, fuse_layout);
}

/// Per frame, before the IO queues: each restrictor's `PassthroughItemId` refreshed, and the
/// ones whose answer changed run `OnItemAddedOrRemoved`.
pub fn poll(world: &mut World) {
    let boxes: Vec<(u64, Entity, bool, bool)> = {
        let s = world.resource::<IoState>();
        s.io.nodes
            .of(|k| matches!(k, Kind::FlowRestrictor { .. }))
            .filter_map(|n| match &n.kind {
                Kind::FlowRestrictor { has_item, gear } => Some((n.id, *s.ents.get(&n.id)?, *has_item, gear.is_some())),
                _ => None,
            })
            .collect()
    };
    for (id, e, had, gear) in boxes {
        refresh_passthrough_item_id(world, e, id, gear);
        let has = has_passthrough_item(world, e);
        if has != had {
            with_io(world, |io| rsf_io::monument::restrictor_on_item_added_or_removed(io, id, has));
            if gear && !has {
                gear_removed(world, id);
            }
        }
    }
}

/// port: ItemRestrictedWheelSwitch.OnItemAddedOrRemoved — a removal while someone rotates the
/// wheel scores for their clan.
#[crate::probe::hit]
fn gear_removed(world: &mut World, id: u64) {
    let Kind::FlowRestrictor { gear: Some(g), .. } = &world.resource::<IoState>().io.n(id).kind else { return };
    let player = g.rotator.and_then(|r| world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(r)).copied());
    if let Some(p) = player {
        crate::clans::score::add_clan_score(world, p, crate::clans::score::ENABLE_WATER_TREATMENT_PLANT);
    }
}

/// ServerInit's `RefreshCurrentPassthroughItemId`, and `HasPassthroughItem` as the node starts.
pub fn server_init(world: &mut World, e: Entity, kind: &mut Kind) {
    let Kind::FlowRestrictor { has_item, gear } = kind else { return };
    *has_item = has_passthrough_item(world, e);
    match gear {
        Some(g) => {
            let item = passthrough_item_id(world, e);
            if g.passthrough_item_id != item {
                (g.passthrough_item_id, g.synced) = (item, g.synced | 1);
            }
        }
        None => refresh_passthrough_item_id(world, e, 0, false),
    }
}

/// port: ItemBasedFlowRestrictor.TickPassthroughItemDecay (+ DecayPassthroughItem) — a broken
/// fuse (not repairable) leaves the container at once.
#[crate::probe::hit]
pub fn tick_decay(world: &mut World, e: Entity) {
    let loss = loss_per_sec(world, e);
    if loss <= 0.0 || !crate::base::flags::has(world, e, crate::base::flags::ON) {
        return;
    }
    let Some(uid) = world.get::<LootInventory>(e).and_then(|inv| inv.0.slot(0).map(|i| inv.0.items[i].uid)) else { return };
    let loss = crate::plugins::item_hooks::lose_condition(world, e, uid, loss);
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
/// the `OnItemAddedOrRemoved`, so [`poll`] sees no change); a used-up item's second callback
/// waits for `DoRemoves` ([`item_removed`]).
#[crate::probe::hit]
pub fn destroy_passthrough_item(world: &mut World, e: Entity) {
    let Some(uid) = world.get::<LootInventory>(e).and_then(|inv| inv.0.slot(0).map(|i| inv.0.items[i].uid)) else { return };
    let n = crate::plugins::item_hooks::item_use_in(world, e, uid, 1);
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let Some(i) = inv.0.find(uid) else { return };
    let gone = crate::item::take::use_item(&mut inv.0.items[i], n);
    if gone {
        inv.0.items[i].set_removed();
    }
    inv.0.dirty = true;
    mark_looters(world, e);
    if gone {
        world.get_resource_or_init::<crate::item::removes::ItemRemoves>().0.push(crate::item::removes::Removal::Restrictor(e));
    }
}

/// port: Item.DoRemove → ItemBasedFlowRestrictor.OnItemAddedOrRemoved — the container's second
/// callback: refresh, Reserved1, MarkDirty.
#[crate::probe::hit]
pub fn item_removed(world: &mut World, e: Entity) {
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        inv.0.items.retain(|i| i.is_valid());
    }
    let Some(id) = super::node_id(world, e) else { return };
    let gear = matches!(world.resource::<IoState>().io.n(id).kind, Kind::FlowRestrictor { gear: Some(_), .. });
    refresh_passthrough_item_id(world, e, id, gear);
    let has = has_passthrough_item(world, e);
    with_io(world, |io| rsf_io::monument::restrictor_on_item_added_or_removed(io, id, has));
    if gear {
        gear_removed(world, id);
    }
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        inv.0.dirty = true;
    }
}

pub(super) fn mark_looters(world: &mut World, e: Entity) {
    let looters: Vec<Entity> = world.query::<(Entity, &Looting)>().iter(world).filter(|(_, l)| l.source == Some(e)).map(|(p, _)| p).collect();
    for p in looters {
        crate::loot::panel::mark_dirty(world, p);
    }
}

/// Lockstep's boot list now runs the existing restrictors' decay and gearboxes' destroy tick
/// (`determinism::start`).
pub fn hand_decay_to_lockstep(world: &mut World) {
    if let Some(mut s) = world.get_resource_mut::<IoState>() {
        let ids = s.io.nodes.ids_of(|k| matches!(k, Kind::FlowRestrictor { .. }));
        for id in ids {
            s.io.cancel_invoke(id, rsf_io::tick::DECAY);
            s.io.cancel_invoke(id, rsf_io::gearbox::TICK_DESTROY);
        }
    }
}

/// Lockstep's boot-list run of a gearbox's `TickDestroyPassthroughItem`.
pub fn lockstep_tick_destroy(world: &mut World, e: Entity) {
    if let Some(id) = super::node_id(world, e) {
        with_io(world, |io| rsf_io::gearbox::tick_destroy_passthrough_item(io, id));
    }
}
