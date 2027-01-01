//! `EngineStorage`, an engine module's parts container: its [`Loadout`] (`isUsable`, boosts),
//! refreshed on every add/remove (a poll of the container's items) and by `OnModuleDamaged`,
//! networked as `engineStorage`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{EngineStorage, Entity as ProtoEntity};
use rsf_vehicle::engine_storage::{Part, PartKind, Storage};
use rsf_vehicle::module_engine::EngineParts;

use super::car::ModuleEngine;
use super::env::WorldEnv;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Networkable};
use crate::entity::net_cached::with_query;
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// `isUsable`, `accelerationBoostPercent`, `topSpeedBoostPercent`, `fuelEconomyBoostPercent`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Loadout(pub EngineParts);

/// The items (itemid, amount, slot) the loadout was last refreshed from; `None`: a restored
/// storage's first look (its loadout came with the save, `Load`).
#[derive(Component, Debug, Clone, Default)]
pub struct Seen(Option<Vec<(i32, i32, i32)>>);

/// port: EngineStorage.Load — a restored storage keeps its saved loadout; a fresh one refreshes
/// at its first poll (`OnInventoryFirstCreated`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !crate::vehicle::prefab(world, e).is_some_and(|i| i.is("EngineStorage")) {
        return;
    }
    let saved = world.get::<Restored>(e).and_then(|r| r.0.engine_storage.as_deref().cloned());
    let loadout = saved.as_ref().map_or_else(EngineParts::default, |s| EngineParts {
        is_usable: s.is_usable,
        acceleration_boost: s.acceleration_boost,
        top_speed_boost: s.top_speed_boost,
        fuel_economy_boost: s.fuel_economy_boost,
    });
    // gotcha: a fresh storage has a record too, its prefab's empty one
    let fresh = loadout == EngineParts::default() && !world.contains_resource::<crate::stability::LoadingSave>();
    let seen = if fresh { Seen(Some(vec![(-1, -1, -1)])) } else { Seen(None) };
    world.entity_mut(e).insert((Loadout(loadout), seen));
}

fn signature(c: &crate::item::ItemContainer) -> Vec<(i32, i32, i32)> {
    c.items.iter().map(|i| (i.itemid, i.amount, i.position)).collect()
}

/// port: EngineStorage.OnItemAddedOrRemoved — every storage whose
/// items changed since its last refresh, in net id order.
/// port: EngineStorage.OnInventoryFirstCreated
#[crate::probe::hit]
pub fn poll(world: &mut World) {
    let mut due: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &LootInventory, &Seen), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, _, inv, s)| s.0.as_ref().is_some_and(|sig| *sig != signature(&inv.0))).map(|(e, n, _, _)| (n.id.0, e)).collect()
    });
    let first: Vec<Entity> = with_query::<(Entity, &LootInventory, &Seen), (), _>(world, |q, w| q.iter(w).filter(|(_, _, s)| s.0.is_none()).map(|(e, _, _)| e).collect());
    for e in first {
        let sig = signature(&world.get::<LootInventory>(e).unwrap_or_else(|| unreachable!("queried")).0);
        world.entity_mut(e).insert(Seen(Some(sig)));
    }
    due.sort_unstable();
    for (_, e) in due {
        refresh_loadout_data(world, e);
    }
}

/// port: EngineStorage.RefreshLoadoutData — the parts' kinds and tiers from the item definitions;
/// the parent module's `RefreshPerformanceStats` follows (its live `healthFraction`).
#[crate::probe::hit]
pub fn refresh_loadout_data(world: &mut World, e: Entity) {
    let Some(c) = world.get::<LootInventory>(e).map(|l| l.0.clone()) else { return };
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let slots = crate::vehicle::prefab(world, e).and_then(|i| i.fields.base.modular.as_ref()).map_or([0; 3], |m| m.boost_slots);
    let defs = world.resource::<ItemDefinitions>();
    let items = c
        .items
        .iter()
        .map(|i| Part {
            engine_item: defs.get(i.itemid).and_then(|d| d.engine_item.as_ref()).and_then(|(k, t)| Some((PartKind::parse(k)?, *t))),
            amount: i.amount,
            broken: i.condition.is_some_and(|(cond, max)| max > 0.0 && cond <= 0.0),
        })
        .collect();
    let loadout = world.get::<Loadout>(e).map(|l| l.0).unwrap_or_default();
    let mut s = Storage { id, capacity: c.capacity, items, boost_slots: slots, loadout };
    let module = crate::children::parent_of(world, e).filter(|&m| world.get::<ModuleEngine>(m).is_some());
    let mut engine = module.and_then(|m| super::car::module_state(world, m));
    rsf_vehicle::engine_storage::refresh_loadout_data(&mut WorldEnv::new(world, e), &mut s, engine.as_mut());
    world.entity_mut(e).insert((Loadout(s.loadout), Seen(Some(signature(&c))), NetworkDirty));
    if let (Some(m), Some(state)) = (module, engine) {
        world.entity_mut(m).insert(ModuleEngine(state));
    }
}

/// Whether `slotTypes[slot]` is the part type of `item`, per slot; empty when `item` is no engine part.
fn fitting(world: &World, e: Entity, item: &Item) -> Vec<bool> {
    let part = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.engine_item.as_ref());
    let slots = crate::vehicle::prefab(world, e).and_then(|p| p.fields.base.modular.as_ref()).map(|m| m.engine_slots.as_slice());
    part.zip(slots).map_or_else(Vec::new, |((kind, _), slots)| slots.iter().map(|s| s == kind).collect())
}

/// port: EngineStorage.GetValidSlot
/// port: EngineStorage.GetIdealSlot
#[crate::probe::hit]
pub fn ideal_slot(world: &World, e: Entity, inv: &ItemContainer, item: &Item) -> i32 {
    fitting(world, e, item).iter().zip(0..inv.capacity).find(|&(&fits, slot)| fits && !inv.slot_taken(slot)).map_or(-1, |(_, slot)| slot)
}

/// port: EngineStorage.ItemFilter — the base's `onlyAcceptCategory`, Component, is every engine part's category.
#[crate::probe::hit]
pub fn item_filter(world: &World, e: Entity, item: &Item, slot: i32) -> bool {
    usize::try_from(slot).is_ok_and(|slot| fitting(world, e, item).get(slot) == Some(&true))
}

/// port: EngineStorage.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(l) = world.get::<Loadout>(e) else { return };
    msg.engine_storage = Some(Box::new(EngineStorage {
        is_usable: l.0.is_usable,
        acceleration_boost: l.0.acceleration_boost,
        top_speed_boost: l.0.top_speed_boost,
        fuel_economy_boost: l.0.fuel_economy_boost,
    }));
}
