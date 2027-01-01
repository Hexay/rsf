//! `LootContainer.FillLoot`'s rolls, shared by loot containers, NPC corpses and the `LootFill`
//! component (deep-sea RHIBs: truth lootfill.json, the boat's storage filled 5 s after spawn).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::LootInventory;
use super::spawn::spawn_into;
use crate::entity::Networkable;
use crate::entity::invoke_handler::InvokeHandler;
use crate::item::ItemContainer;
use crate::rand;
use crate::truth::Prefabs;
use crate::truth::loot::{LootSlot, LootTable, LootTables};

/// port: LootContainer.FillLoot (static) — the slots' rolls, else `maxDefinitionsToSpawn` ×
/// the definition; `site` = the caller.
#[crate::probe::hit]
pub(crate) fn fill_loot(world: &mut World, t: &LootTable, c: &mut ItemContainer, site: &str) {
    if !t.slots.is_empty() {
        spawn_slots(world, &t.slots, c, site, "LootContainer.FillLoot");
    } else if let Some(d) = &t.definition {
        for _ in 0..t.max_definitions_to_spawn {
            spawn_into(world, d, c);
        }
    }
}

/// Each slot's `numberToSpawn` rolls against its `probability`.
fn spawn_slots(world: &mut World, slots: &[LootSlot], c: &mut ItemContainer, site: &str, key: &str) {
    for slot in slots {
        for _ in 0..slot.number_to_spawn {
            if rand::range_as(world, site, key, 0.0, 1.0) <= slot.probability {
                spawn_into(world, &slot.definition, c);
            }
        }
    }
}

/// `HumanNPC.ApplyLoot`'s draw site: the one [`apply_npc_loot`] that asks `onlyWithLoadoutNamed`.
pub(crate) const HUMAN_SITE: &str = "HumanNPC.ApplyLoot";

/// port: ScarecrowNPC.ApplyLoot (`site`, their census key) — `LootSpawnSlots`, then a
/// soul-released scarecrow's `bonusLootSlots`.
/// port: HumanNPC.ApplyLoot — a slot of another loadout than the NPC's (`loadout`) draws nothing.
/// TODO: `server.npcAmmoLootMultiplier`.
#[crate::probe::hit]
pub(crate) fn apply_npc_loot(world: &mut World, prefab: u32, c: &mut ItemContainer, site: &str, bonus: bool, loadout: Option<&str>) {
    let Some(mut t) = world.resource::<LootTables>().0.get(&prefab).cloned() else {
        return;
    };
    if site == HUMAN_SITE {
        t.slots.retain(|s| s.only_with_loadout.is_empty() || Some(s.only_with_loadout.as_str()) == loadout);
    }
    spawn_slots(world, &t.slots, c, site, site);
    if bonus {
        spawn_slots(world, &t.bonus_slots, c, site, site);
    }
}

/// `LootFill` per entity prefab: its `StorageContainer`'s prefab and its loot; and each
/// `LootContainer`'s `FirstLooterId` (looked up by entity only, never walked).
#[derive(Resource, Debug, Default)]
pub struct LootFills(HashMap<u32, (u32, LootTable)>, pub(super) HashMap<Entity, u64>);

/// Reads truth `lootfill.json`; without it no prefab has a `LootFill`.
pub fn load(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("lootfill.json");
    let fills = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| parse(&t, world.resource::<Prefabs>()));
    match fills {
        Ok(f) => world.insert_resource(f),
        Err(e) => {
            tracing::warn!("loot fills off: {}: {e}", path.display());
            world.init_resource::<LootFills>();
        }
    }
}

fn parse(json: &str, prefabs: &Prefabs) -> Result<LootFills, String> {
    let rows: Vec<Value> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut tables = LootTables::from_json(json, prefabs).map_err(|e| e.to_string())?.0;
    let id = |r: &Value, k: &str| r.get(k).and_then(Value::as_str).and_then(|p| prefabs.id_of(p));
    let fills = rows.iter().filter_map(|r| Some((id(r, "prefab")?, id(r, "storage")?)));
    Ok(LootFills(fills.filter_map(|(p, s)| Some((p, (s, tables.remove(&p)?)))).collect(), HashMap::new()))
}

/// port: LootFill.FillLoot — `Invoke(DelayFill, 5)` on an entity whose prefab has one.
#[crate::probe::hit]
pub fn fill_loot_later(world: &mut World, e: Entity) {
    let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id);
    if !prefab.is_some_and(|p| world.get_resource::<LootFills>().is_some_and(|f| f.0.contains_key(&p))) {
        return;
    }
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.queue_add(crate::spawn_group::action(e, "LootFill.DelayFill", 5.0, -1.0, 0.0));
    }
}

/// port: LootFill.DelayFill — `FillLoot` into its `StorageContainer`'s inventory (the entity's
/// child of that prefab).
#[crate::probe::hit]
pub fn delay_fill(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some((storage, table)) = world.get_resource::<LootFills>().and_then(|f| f.0.get(&prefab)).cloned() else { return };
    let kids = crate::children::children_of(world, e);
    let Some(s) = kids.into_iter().find(|&k| world.get::<Networkable>(k).is_some_and(|n| n.prefab_id == storage)) else { return };
    if crate::plugins::player_hooks::loot_fill(world, e, s) {
        return;
    }
    let Some(mut c) = world.get::<LootInventory>(s).map(|l| l.0.clone()) else { return };
    fill_loot(world, &table, &mut c, "LootFill.DelayFill");
    c.dirty = true;
    world.entity_mut(s).insert(LootInventory(c));
}

/// port: LootContainer.PopulateLoot on a spawned loot container — onto what it holds (a plugin's
/// call; `refresh::spawn_loot` clears it first). clears `HasBeenLooted` and `FirstLooterId`.
#[crate::probe::hit]
pub fn populate_loot(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(mut c) = world.get::<LootInventory>(e).map(|l| l.0.clone()) else { return };
    let rest = super::spawn_loot(world, prefab, &mut c);
    super::drop_overflow(world, e, rest);
    world.entity_mut(e).remove::<crate::base::storage::HasBeenLooted>();
    super::first_looter::clear(world, e);
    c.dirty = true;
    world.entity_mut(e).insert(LootInventory(c));
}
