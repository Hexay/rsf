//! BiofuelGenerator's host side (docs/server/DEPLOYABLES.md § Biofuel). Its inventory is held
//! twice, rsf-io's `Biofuel::items` and the `LootInventory`: the graph's changes are written out
//! after each graph call ([`write_back`]; a new fuel item takes its uid there), players' moves
//! reach the graph per frame ([`poll`] → `biofuel_process::sync_items`). Also the StirCharge /
//! ProcessedFuel sync vars, the stir mount child (a truth children.json template) and its rider.

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_io::biofuel::BioItem;
use rsf_io::kind::Kind;

use super::{IoState, with_io};
use crate::deployable::ctx;
use crate::entity::sync_vars;
use crate::item::Item;
use crate::item::container::Accept;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

fn bio_item(defs: &ItemDefinitions, i: &Item) -> BioItem {
    let d = defs.get(i.itemid);
    BioItem {
        uid: i.uid,
        itemid: i.itemid,
        amount: i.amount,
        position: i.position,
        flags: i.flags,
        cook_time_left: i.cook_time,
        stackable: d.map_or(1, |d| d.stackable),
        food: d.map(|d| d.biofuel).unwrap_or_default(),
        removing: false,
    }
}

fn items_of(world: &World, e: Entity) -> Vec<BioItem> {
    let Some(inv) = world.get::<LootInventory>(e) else { return Vec::new() };
    let defs = world.resource::<ItemDefinitions>();
    inv.0.items.iter().map(|i| bio_item(defs, i)).collect()
}

/// StirCharge, ProcessedFuel: two floats.
fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 8).then(|| vec![0..4, 4..8])
}

fn float_at(b: &[u8], at: usize) -> f32 {
    b.get(at..at + 4).map_or(0.0, |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// port: BiofuelGenerator.ServerInit's `inventory.canAcceptItem` + AutoLoadSyncVars — the
/// prefab's waste items, lowgradefuel, a restored inventory as it stands (no callbacks) and
/// the saved StirCharge / ProcessedFuel; a fresh entity's sync vars start zeroed.
#[crate::probe::hit]
pub fn seed(world: &mut World, e: Entity, kind: &mut Kind, restored: bool, loading: bool) {
    let Kind::Biofuel(x) = kind else { return };
    let names: Vec<String> = ctx::prefab(world, e)
        .and_then(|p| p.io.as_ref()?.get("wasteItems")?.as_array().cloned())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(|s| s.trim_start_matches("item:").to_owned()))
        .collect();
    let defs = world.resource::<ItemDefinitions>();
    x.waste_items = names.iter().filter_map(|n| defs.by_name(n)).map(|d| d.itemid).collect();
    if let Some(d) = defs.by_name("lowgradefuel") {
        (x.fuel_item, x.fuel_stack) = (d.itemid, d.stackable);
    }
    x.loading = loading;
    if restored {
        x.items = items_of(world, e);
    }
    match sync_vars::bytes(world, e).filter(|b| b.len() >= 8) {
        Some(b) => (x.stir_charge, x.processed_fuel) = (float_at(b, 0), float_at(b, 4)),
        None => {
            if let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(e)
                && let Some(base) = rec.0.base_entity.as_deref_mut()
            {
                base.sync_vars = Some(vec![0; 8]);
            }
        }
    }
    let w = |k: usize| x.waste_items.get(k).copied().unwrap_or(0);
    let accept = Accept::Biofuel { waste: [w(0), w(1)], fuel: x.fuel_item };
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        inv.0.accept = accept;
    }
}

/// A generator the last graph call changed: its items (when they changed) and sync vars.
pub struct Dirty {
    e: Entity,
    id: u64,
    items: Option<Vec<BioItem>>,
    synced: u8,
    vars: [f32; 2],
    marked: bool,
    merged: u32,
}

/// The generators the last graph call changed, their marks cleared (`touched`: see flush.rs).
pub fn take_dirty(s: &mut IoState, touched: &[u64]) -> Vec<Dirty> {
    let mut out = Vec::new();
    let any = |n: &rsf_io::graph::Node| matches!(&n.kind, Kind::Biofuel(x) if x.dirty || x.synced != 0 || x.marked || x.merged != 0);
    let ids: Vec<u64> = touched.iter().copied().filter(|id| s.io.nodes.get(id).is_some_and(any)).collect();
    for id in ids {
        let Some(Kind::Biofuel(x)) = s.io.nodes.get_mut(&id).map(|n| &mut n.kind) else { continue };
        let (dirty, synced, marked) = (std::mem::take(&mut x.dirty), std::mem::take(&mut x.synced), std::mem::take(&mut x.marked));
        let merged = std::mem::take(&mut x.merged);
        let Some(&e) = s.ents.get(&id).filter(|_| dirty || synced != 0 || marked) else { continue };
        let items = dirty.then(|| x.items.iter().filter(|i| !i.removing).cloned().collect());
        out.push(Dirty { e, id, items, synced, vars: [x.stir_charge, x.processed_fuel], marked, merged });
    }
    out
}

/// The containers made what the graph holds (list order its), new items created; the sync vars
/// written and queued.
pub fn write_back(world: &mut World, dirty: Vec<Dirty>) {
    for d in dirty {
        if world.get_entity(d.e).is_err() {
            continue;
        }
        for _ in 0..d.merged {
            world.resource_mut::<crate::entity::NetIds>().take();
        }
        if let Some(items) = d.items {
            write_items(world, d.e, d.id, items);
        }
        if d.synced != 0 {
            if let Some(b) = sync_vars::bytes_mut(world, d.e).filter(|b| b.len() >= 8) {
                b[0..4].copy_from_slice(&d.vars[0].to_le_bytes());
                b[4..8].copy_from_slice(&d.vars[1].to_le_bytes());
            }
            for var in (0..2u8).filter(|v| d.synced & 1 << v != 0) {
                sync_vars::queue(world, d.e, var, layout);
            }
        }
        if d.marked {
            if let Some(mut inv) = world.get_mut::<LootInventory>(d.e) {
                inv.0.dirty = true;
            }
            super::fuse::mark_looters(world, d.e);
        }
    }
}

fn write_items(world: &mut World, e: Entity, id: u64, items: Vec<BioItem>) {
    let mut old: Vec<Item> = match world.get_mut::<LootInventory>(e) {
        Some(mut inv) => std::mem::take(&mut inv.0.items),
        None => return,
    };
    let mut list = Vec::with_capacity(items.len());
    let mut made = Vec::new();
    for (k, m) in items.iter().enumerate() {
        let found = old.iter().position(|i| i.uid == m.uid && m.uid != 0).map(|at| old.swap_remove(at));
        let Some(mut i) = found.or_else(|| crate::item_create::create(world, m.itemid, m.amount)) else { continue };
        if m.uid == 0 {
            made.push((k, i.uid));
        }
        (i.amount, i.position, i.flags, i.cook_time) = (m.amount, m.position, m.flags, m.cook_time_left);
        list.push(i);
    }
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        inv.0.items = list;
        inv.0.dirty = true;
    }
    if let Some(Kind::Biofuel(x)) = world.get_resource_mut::<IoState>().and_then(|s| s.into_inner().io.nodes.get_mut(&id)).map(|n| &mut n.kind) {
        let mut live: Vec<&mut BioItem> = x.items.iter_mut().filter(|i| !i.removing).collect();
        for (k, uid) in made {
            if let Some(i) = live.get_mut(k) {
                i.uid = uid;
            }
        }
    }
}

/// Per frame, before the IO queues and the invokes: the stir mount and its rider, and a
/// container whose items changed outside the graph tells it.
pub fn poll(world: &mut World) {
    let nodes: Vec<(u64, Entity, Shape)> = {
        let Some(s) = world.get_resource::<IoState>() else { return };
        s.io.nodes
            .of(|k| matches!(k, Kind::Biofuel(_)))
            .filter_map(|n| match &n.kind {
                Kind::Biofuel(x) => Some((n.id, *s.ents.get(&n.id)?, shape(x.items.iter().filter(|i| !i.removing)))),
                _ => None,
            })
            .collect()
    };
    for (id, e, had) in nodes {
        link_mount(world, e, id);
        let now = items_of(world, e);
        if shape(now.iter()) != had {
            with_io(world, |io| rsf_io::biofuel_process::sync_items(io, id, now));
        }
    }
}

/// `(uid, amount, position)` per item, sorted.
type Shape = Vec<(u64, i32, i32)>;

fn shape<'a>(items: impl Iterator<Item = &'a BioItem>) -> Shape {
    let mut v: Shape = items.map(|i| (i.uid, i.amount, i.position)).collect();
    v.sort_unstable();
    v
}

pub fn stir_mount(world: &mut World, e: Entity) -> Option<Entity> {
    crate::children::children_of(world, e).into_iter().find(|&c| ctx::is(world, c, "BiofuelStirMount"))
}

/// port: BiofuelGenerator.PlayerOpenLoot's UpdateProcessingProgress (before the base gates).
#[crate::probe::hit]
pub fn player_open_loot(world: &mut World, e: Entity) {
    let Some(id) = super::node_id(world, e) else { return };
    if matches!(world.resource::<IoState>().io.n(id).kind, Kind::Biofuel(_)) {
        with_io(world, |io| rsf_io::biofuel::update_processing_progress(io, id));
    }
}

/// port: BiofuelGenerator.OnChildAdded — `StirMount` = the mountable child; its rider.
#[crate::probe::hit]
fn link_mount(world: &mut World, e: Entity, id: u64) {
    let mount = stir_mount(world, e);
    let rider = mount.and_then(|m| crate::vehicle::mount::mounted_on(world, m)).map(|p| ctx::net_id(world, p));
    let mount = mount.map(|m| ctx::net_id(world, m));
    if let Some(mut s) = world.get_resource_mut::<IoState>()
        && let Some(Kind::Biofuel(x)) = s.io.nodes.get_mut(&id).map(|n| &mut n.kind)
    {
        (x.stir_mount, x.mounted) = (mount, rider);
    }
}

/// `StirMount.DismountAllPlayers()` (food arrived while stirring).
pub fn dismount_all(world: &mut World, e: Entity) {
    if let Some(m) = stir_mount(world, e) {
        crate::vehicle::dismount::dismount_all_players(world, m);
    }
}

/// port: BiofuelGenerator.PostServerLoad, after the graph's own (`spawn::post_server_load`).
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let ids = world.resource::<IoState>().io.nodes.ids_of(|k| matches!(k, Kind::Biofuel(_)));
    for id in ids {
        with_io(world, |io| {
            rsf_io::biofuel::bm(io, id).loading = false;
            rsf_io::biofuel_items::post_server_load(io, id);
        });
    }
}

/// `rsf.set` of a generator's `processInterval` / `fuelPerStir`.
pub fn scenario_set(world: &mut World, e: Entity, field: &str, value: &str) -> Option<bool> {
    let id = super::node_id(world, e)?;
    let mut s = world.resource_mut::<IoState>();
    let Kind::Biofuel(x) = &mut s.io.m(id).kind else { return None };
    match field {
        "processInterval" => x.process_interval = value.parse().ok()?,
        "fuelPerStir" => x.fuel_per_stir = value.parse().ok()?,
        _ => return None,
    }
    Some(true)
}
