//! `Workbench`: an experiment draws a blueprint the player lacks and makes it for scrap.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::player::info;
use crate::base::flags::ON;
use crate::building::pay::remove_item;
use crate::deployable::ctx::{self, Rpc};
use crate::deployable::farm::bench::{loot_dirty, set_locked};
use crate::deployable::farm::{Timer, timer};
use crate::deployable::racks::env::WorldEnv;
use crate::entity::rpc_server::RpcError;
use crate::item::moves::MAIN;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprints;
use crate::truth::loot::LootTables;

const START: &str = "assets/prefabs/deployable/tier 1 workbench/effects/experiment-start.prefab";
const SUCCESS: &str = "assets/prefabs/deployable/research table/effects/research-success.prefab";
const ALL_UNLOCKED: &str = "You have already unlocked everything for this workbench tier.";
const DURATION: f32 = 5.0;

/// port: Workbench.GetScrapForExperiment
#[crate::probe::hit]
fn scrap_for_experiment(world: &World, e: Entity) -> i32 {
    match crate::craft::workbench::workbench_level(world, e) {
        Some(1) => 75,
        Some(2) => 300,
        Some(3) => 1000,
        _ => 0,
    }
}

fn can_draw(world: &World, itemid: i32, unlocked: &[i32]) -> bool {
    let bps = world.resource::<Blueprints>();
    let learnable = bps.learn(itemid).is_some_and(|l| !l.default_blueprint && l.researchable);
    let free = bps.get(itemid).is_some_and(|b| b.user_craftable && !b.needs_steam_item);
    let dlc = world.resource::<ItemDefinitions>().get(itemid).is_none_or(|d| d.steam_dlc);
    learnable && free && !dlc && !unlocked.contains(&itemid)
}

/// `experimentalItems.subSpawn[n].category.items[0]` of the bench.
fn entries(world: &World, e: Entity) -> Vec<i32> {
    let Some(id) = ctx::prefab(world, e).map(|p| p.id) else { return Vec::new() };
    let defs = world.resource::<ItemDefinitions>();
    let names = world.resource::<LootTables>().0.get(&id).map(|t| &t.experimental[..]).unwrap_or_default();
    names.iter().map(|n| defs.by_name(n).map_or(0, |d| d.itemid)).collect()
}

/// The item in slot 0 to the player's main container, else dropped.
fn hand_back(world: &mut World, e: Entity, player: Entity) {
    let taken = world.get_mut::<LootInventory>(e).and_then(|mut inv| {
        let i = inv.0.slot(0)?;
        let uid = inv.0.items[i].uid;
        inv.0.dirty = true;
        inv.0.remove(uid)
    });
    let Some(item) = taken else { return };
    loot_dirty(world, e);
    let mut env = WorldEnv::new(world);
    if let Err(item) = env.give(item, player, MAIN, -1) {
        env.drop_from(e, item);
    }
    crate::loot::player_loot::send_immediate(world, player);
}

/// port: Workbench.RPC_BeginExperiment — the scrap is not looked at yet.
#[crate::probe::hit]
pub fn begin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if ctx::has(world, e, ON) {
        return Ok(());
    }
    let unlocked = info(world, rpc.player).unlocked_items;
    let list = entries(world, e);
    let n = i32::try_from(list.len()).unwrap_or(i32::MAX);
    let first = usize::try_from(crate::rand::range_int(world, "Workbench.RPC_BeginExperiment", 0, n)).unwrap_or(0);
    let drawn = list.iter().cycle().skip(first).take(list.len()).find(|&&i| can_draw(world, i, &unlocked)).copied();
    if drawn.is_some() {
        super::edit_bench(world, e, |b| b.pending = drawn);
    } else if super::bench(world, e).and_then(|b| b.pending).is_none() {
        crate::conn::chat::chat_add(world, rpc.player, ALL_UNLOCKED.into());
        return Ok(());
    }
    hand_back(world, e, rpc.player);
    crate::combat::effects::run_on(world, START, e, 0, PVec3::ZERO, PVec3::ZERO, 0, 0);
    ctx::set_local(world, e, ON, true);
    set_locked(world, e, true);
    ctx::invoke(world, e, timer(Timer::ExperimentComplete), DURATION);
    ctx::update(world, e);
    Ok(())
}

/// The scrap in slot 1 used and the blueprint made; `ItemFilter` refuses every slot but the
/// upgrades', so it drops at the bench.
fn produce(world: &mut World, e: Entity, target: i32) {
    let cost = scrap_for_experiment(world, e);
    let scrap = world.get::<LootInventory>(e).and_then(|i| i.0.slot(1).map(|s| i.0.items[s].clone()));
    let Some(scrap) = scrap.filter(|s| s.amount >= cost) else { return };
    let mut used_up = None;
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        if scrap.amount == cost {
            used_up = inv.0.remove(scrap.uid);
        } else if let Some(i) = inv.0.find(scrap.uid) {
            inv.0.items[i].amount -= cost;
        }
        inv.0.dirty = true;
    }
    loot_dirty(world, e);
    if let Some(item) = used_up {
        remove_item(world, &item);
    }
    let Some(base) = world.resource::<ItemDefinitions>().by_name("blueprintbase").map(|d| d.itemid) else { return };
    let Some(mut item) = crate::item_create::create(world, base, 1) else { return };
    item.instance_data.get_or_insert_with(Default::default).blueprint_target = target;
    let mut env = WorldEnv::new(world);
    if let Err(item) = env.put(item, e, 0) {
        env.drop_from(e, item);
    }
    crate::combat::effects::run_on(world, SUCCESS, e, 0, PVec3::ZERO, PVec3::ZERO, 0, 0);
}

/// port: Workbench.ExperimentComplete
#[crate::probe::hit]
pub fn complete(world: &mut World, e: Entity) {
    if let Some(target) = super::bench(world, e).and_then(|b| b.pending) {
        produce(world, e, target);
    }
    ctx::set_local(world, e, ON, false);
    super::edit_bench(world, e, |b| b.pending = None);
    set_locked(world, e, false);
    ctx::update(world, e);
}
