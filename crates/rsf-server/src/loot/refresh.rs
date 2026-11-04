//! `LootContainer`'s refresh countdown (`minSecondsBetweenRefresh`..`maxSecondsBetweenRefresh`):
//! started by `SpawnLoot` or a loaded record, `SpawnLoot` again when it runs out, saved as what is
//! left of it. The countdown is the pending `SpawnLoot` invoke itself (`isLootCountdownRunning` =
//! `IsInvoking`): no component of its own, since a new archetype on every loot container reorders
//! other queries (bevy-query-order gotcha, `entity::net_cached`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LootContainer as ProtoLootContainer};

use super::LootInventory;
use crate::entity::Networkable;
use crate::entity::invoke::{self, Invoke};
use crate::entity::save::SaveInfo;
use crate::truth::loot::{LootTable, LootTables};

fn table(world: &World, e: Entity) -> Option<LootTable> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<LootTables>().0.get(&prefab).cloned()
}

/// `shouldRefreshContents`
fn refreshes(t: &LootTable) -> bool {
    t.min_refresh > 0.0 && t.max_refresh > 0.0
}

/// port: LootContainer.StartLootRefreshCountdown — `length` or a fresh `Random.Range(min, max)`.
fn start(world: &mut World, e: Entity, t: &LootTable, length: Option<f32>) {
    let length = length.unwrap_or_else(|| {
        let r = crate::rand::range_after_recorded(world, t.min_refresh, t.max_refresh);
        // Unity's Range lerps the bounds: equal ones (a hackable crate's ∞) come back as they are.
        if t.min_refresh == t.max_refresh { t.min_refresh } else { r }
    });
    invoke::schedule(world, e, Invoke::SpawnLoot, length);
}

/// port: LootContainer.Load (fromDisk) — a refreshing container resumes its saved countdown, else
/// (`initialLootSpawn`) starts one. A running server's save (`SpawnPins::live_save`) without one had
/// none running.
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    let Some(t) = table(world, e).filter(refreshes) else {
        return;
    };
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|s| s.live_save);
    match disk.loot_container.as_deref() {
        Some(lc) => start(world, e, &t, Some(lc.countdown_time_remaining)),
        None if t.initial_loot_spawn && !live => start(world, e, &t, None),
        None => {}
    }
}

/// The countdown `SpawnLoot` starts after populating a new container (`LootContainer.ServerInit`).
pub fn after_spawn_loot(world: &mut World, e: Entity) {
    if let Some(t) = table(world, e).filter(refreshes) {
        start(world, e, &t, None);
    }
}

/// port: LootContainer.SpawnLoot (the countdown's invoke) — the inventory cleared and its items
/// removed, `PopulateLoot`, the countdown restarted.
pub fn spawn_loot(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else {
        return;
    };
    let Some(LootInventory(mut c)) = world.entity_mut(e).take::<LootInventory>() else {
        return;
    };
    for item in std::mem::take(&mut c.items) {
        crate::building::pay::remove_item(world, &item);
    }
    c.dirty = true;
    super::spawn_loot(world, prefab, &mut c);
    world.entity_mut(e).insert(LootInventory(c));
    after_spawn_loot(world, e);
}

/// port: LootContainer.Save (forDisk) — the countdown's remaining time while it runs.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if world.get::<LootInventory>(e).is_none() {
        return;
    }
    msg.loot_container = invoke::due_at(world, e, Invoke::SpawnLoot).map(|at| {
        Box::new(ProtoLootContainer {
            countdown_time_remaining: at - info.time,
            ..Default::default()
        })
    });
}
