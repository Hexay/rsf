//! LiquidContainer's one inventory, held twice: rsf-io's `Liquid::item` and the entity's
//! `LootInventory` slot 0. The graph's changes are written out after every graph call
//! ([`write_back`], from `flush`; a new item takes its uid there); player moves (looting,
//! drinking, jugs) reach the graph per frame ([`poll`] → `liquid::set_item`). Vanilla does both
//! inline on its one ItemContainer.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::{IoState, with_io};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

type Slot = Option<(String, i32)>;

/// port: LiquidContainerCrude.OnItemAddedOrRemoved's host part — `inventory.maxStackSize` as
/// the graph set it; `lock`: slot 0's crude `LockUnlock(true)`.
#[crate::probe::hit]
pub fn crude_request(world: &mut World, e: Entity, id: u64, lock: bool) {
    let max = rsf_io::liquid::l(&world.resource::<IoState>().io, id).max_stack;
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let c = &mut inv.0;
    c.max_stack_size = max;
    if lock && let Some(i) = c.slot(0) {
        c.items[i].flags |= crate::item::item_flags::IS_LOCKED;
    }
    c.dirty = true;
}

/// `inventory.itemList[0]` as (shortname, amount).
pub fn slot0(world: &World, e: Entity) -> Slot {
    slot0_ref(world, e).map(|(s, a)| (s.to_owned(), a))
}

/// The graph's liquid as the node is created: a loaded inventory as it stands (no callbacks);
/// a fresh one's `startingAmount` item is returned for `ServerInit`'s `AddItem`
/// ([`server_init`]).
pub fn seed(world: &World, e: Entity, kind: &mut Kind, restored: bool) -> Slot {
    let Kind::Liquid(x) = kind else { return None };
    let slot = slot0(world, e);
    if restored {
        x.item = slot.map(|(short, amount)| rsf_io::liquid::Item { short, amount, removing: false });
        // a crude tank's saved inventory.maxStackSize (2000 holding crude)
        if x.crude.is_some()
            && let Some(inv) = world.get::<LootInventory>(e).filter(|inv| inv.0.max_stack_size > 0)
        {
            x.max_stack = inv.0.max_stack_size;
        }
        return crate::loot::container_io::fields(world, e).and_then(|f| f.starting_liquid);
    }
    slot
}

/// port: LiquidContainer.ServerInit — the `startingAmount` item arrives
/// (`OnItemAddedOrRemoved`), then the autofill targets are found at once. A restored node gets
/// its saved item and flags back after (SaveRestore.Load runs `Spawn`, then `Load`).
#[crate::probe::hit]
pub fn server_init(io: &mut rsf_io::graph::Io, id: u64, start: Slot, restored: bool) {
    let loaded = restored.then(|| (rsf_io::liquid::lm(io, id).item.take(), io.n(id).flags));
    if start.is_some() {
        rsf_io::liquid::set_item(io, id, start);
    }
    if rsf_io::liquid::l(io, id).autofill_outputs && rsf_io::liquid::has_liquid_item(io, id) {
        rsf_io::liquid_push::update_push_liquid_targets(io, id);
    }
    if let Some((item, flags)) = loaded {
        rsf_io::liquid::lm(io, id).item = item;
        io.m(id).flags = flags;
    }
}

/// The liquid nodes the last graph call changed, their dirty mark cleared (`touched`: see flush.rs).
pub fn take_dirty(s: &mut IoState, touched: &[u64]) -> Vec<(Entity, Slot)> {
    let mut out = Vec::new();
    let dirty = |n: &rsf_io::graph::Node| matches!(&n.kind, Kind::Liquid(x) if x.dirty);
    let ids: Vec<u64> = touched.iter().copied().filter(|id| s.io.nodes.get(id).is_some_and(dirty)).collect();
    for id in ids {
        if let Some(Kind::Liquid(x)) = s.io.nodes.get_mut(&id).map(|n| &mut n.kind)
            && std::mem::take(&mut x.dirty)
            && let Some(&e) = s.ents.get(&id)
        {
            out.push((e, x.item.as_ref().map(|i| (i.short.clone(), i.amount))));
        }
    }
    out
}

/// Slot 0 of each container made what the graph holds.
pub fn write_back(world: &mut World, dirty: Vec<(Entity, Slot)>) {
    for (e, want) in dirty {
        if world.get_entity(e).is_err() {
            continue;
        }
        if slot0(world, e) == want {
            refresh_water_level(world, e, true);
            continue;
        }
        let itemid = want.as_ref().and_then(|(s, _)| world.resource::<ItemDefinitions>().by_name(s).map(|d| d.itemid));
        let create = {
            let Some(mut inv) = world.get_mut::<LootInventory>(e) else { continue };
            let c = &mut inv.0;
            c.dirty = true;
            let cur = c.slot(0);
            match (cur, &want, itemid) {
                (Some(i), Some((_, amount)), Some(id)) if c.items[i].itemid == id => {
                    c.items[i].amount = *amount;
                    None
                }
                _ => {
                    if let Some(i) = cur {
                        let uid = c.items[i].uid;
                        let _ = c.remove(uid);
                    }
                    want.as_ref().zip(itemid).map(|((_, amount), id)| (id, *amount))
                }
            }
        };
        if let Some((id, amount)) = create
            && let Some(mut item) = crate::item_create::create(world, id, amount)
            && let Some(mut inv) = world.get_mut::<LootInventory>(e)
        {
            item.position = 0;
            let _ = inv.0.insert(item);
        }
        super::fuse::mark_looters(world, e);
        refresh_water_level(world, e, true);
    }
}

fn water_layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (!b.is_empty()).then(|| std::iter::once(0..1).collect())
}

/// port: LiquidContainer.RefreshWaterLevel — `WaterLevel`, the auto-saved sync var 0 every
/// LiquidContainer writes (0 unless `replicateWaterLevel`); `queue`: QueueSyncVar on a change.
#[crate::probe::hit]
pub fn refresh_water_level(world: &mut World, e: Entity, queue: bool) {
    let field = |n: &str| crate::deployable::ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(n).cloned());
    let replicate = field("replicateWaterLevel").and_then(|v| v.as_bool()).unwrap_or(false);
    let max = field("maxStackSize").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let count = slot0(world, e).map_or(0, |(_, n)| n);
    let Some(b) = crate::entity::sync_vars::bytes_mut(world, e).filter(|b| !b.is_empty()) else {
        if let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(e)
            && let Some(base) = rec.0.base_entity.as_deref_mut()
        {
            base.sync_vars = Some(vec![0]);
            return refresh_water_level(world, e, queue);
        }
        return;
    };
    if !replicate || max <= 0 {
        return;
    }
    let level = if count > 0 { crate::math::mathf::ceil_to_int(count as f32 / max as f32 * 255.0).clamp(1, 255) as u8 } else { 0 };
    if b[0] == level {
        return;
    }
    b[0] = level;
    if queue {
        crate::entity::sync_vars::queue(world, e, 0, water_layout);
    }
}

/// The graph's liquid set to slot 0 as it stands, no callbacks (a vector's pre state).
pub fn mirror(world: &mut World, e: Entity) {
    let Some(id) = super::node_id(world, e) else { return };
    let slot = slot0(world, e);
    if let Some(n) = world.resource_mut::<IoState>().io.nodes.get_mut(&id)
        && let Kind::Liquid(x) = &mut n.kind
    {
        x.item = slot.map(|(short, amount)| rsf_io::liquid::Item { short, amount, removing: false });
    }
}

/// `OnItemAddedOrRemoved` now, not at the next [`poll`]: `e`'s slot 0 changed inside a call.
pub fn sync(world: &mut World, e: Entity) {
    let Some(id) = super::node_id(world, e) else { return };
    if slot0_ref(world, e) != node_item(world, id) {
        let has = slot0(world, e);
        with_io(world, |io| rsf_io::liquid::set_item(io, id, has));
    }
}

/// Per frame, before the IO queues: a container whose slot 0 changed outside the graph tells it.
pub fn poll(world: &mut World) {
    let nodes: Vec<(u64, Entity)> = {
        let s = world.resource::<IoState>();
        s.io.nodes
            .of(|k| matches!(k, Kind::Liquid(_)))
            .filter_map(|n| match &n.kind {
                Kind::Liquid(x) if !x.item.as_ref().is_some_and(|i| i.removing) => Some((n.id, *s.ents.get(&n.id)?)),
                _ => None,
            })
            .collect()
    };
    // the items as the poll began, copied once the first set may change them
    let mut had: Option<Vec<Slot>> = None;
    for (k, &(id, e)) in nodes.iter().enumerate() {
        let same = match &had {
            Some(h) => slot0_ref(world, e) == h[k].as_ref().map(|(s, a)| (s.as_str(), *a)),
            None => slot0_ref(world, e) == node_item(world, id),
        };
        if same {
            continue;
        }
        had.get_or_insert_with(|| nodes.iter().map(|&(id, _)| node_item(world, id).map(|(s, a)| (s.to_owned(), a))).collect());
        let has = slot0(world, e);
        with_io(world, |io| rsf_io::liquid::set_item(io, id, has));
    }
}

fn node_item(world: &World, id: u64) -> Option<(&str, i32)> {
    match &world.resource::<IoState>().io.nodes.get(&id)?.kind {
        Kind::Liquid(x) => x.item.as_ref().map(|i| (i.short.as_str(), i.amount)),
        _ => None,
    }
}

fn slot0_ref(world: &World, e: Entity) -> Option<(&str, i32)> {
    let c = &world.get::<LootInventory>(e)?.0;
    let item = c.slot(0).map(|i| &c.items[i])?;
    Some((world.resource::<ItemDefinitions>().get(item.itemid)?.shortname.as_str(), item.amount))
}
