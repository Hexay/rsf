//! Workbenches (upgrade panel, experiments, tech tree), research tables, repair benches and
//! mixing tables. Not modelled: tech trees, workbench upgrades and recycle bins, mixing recipes,
//! repair costs and skins, and what a finished experiment or research produces.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::{Timer, timer};
use crate::base::flags::ON;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::item::container_flags::IS_LOCKED;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;

const EXPERIMENT_START: &str = "assets/prefabs/deployable/tier 1 workbench/effects/experiment-start.prefab";
const RESEARCH_START: &str = "assets/prefabs/deployable/research table/effects/research-start.prefab";
/// `ResearchTable.researchDuration` (both prefabs).
const RESEARCH_DURATION: f32 = 10.0;

/// `PlayerLoot.MarkDirty` of everyone looting `e` (an `ItemContainer.MarkDirty` on its inventory).
pub fn loot_dirty(world: &mut World, e: Entity) {
    let looters: Vec<Entity> = world
        .query::<(Entity, &Looting)>()
        .iter(world)
        .filter(|(_, l)| l.source == Some(e))
        .map(|(p, _)| p)
        .collect();
    for p in looters {
        crate::loot::panel::mark_dirty(world, p);
    }
}

/// port: ItemContainer.SetLocked — marks the container dirty even when the flag is unchanged.
#[crate::probe::hit]
fn set_locked(world: &mut World, e: Entity, locked: bool) {
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    inv.0.flags = if locked { inv.0.flags | IS_LOCKED } else { inv.0.flags & !IS_LOCKED };
    inv.0.dirty = true;
    loot_dirty(world, e);
}

fn slot_taken(world: &World, e: Entity, slot: i32) -> bool {
    world.get::<LootInventory>(e).is_some_and(|i| i.0.slot_taken(slot))
}

fn is_static(world: &World, e: Entity) -> bool {
    ctx::prefab(world, e).is_some_and(|p| p.path.to_ascii_lowercase().contains("/static/"))
}

/// `Workbench.Workbenchlevel` by prefab (the IO research table is tier 1).
fn workbench_level(world: &World, e: Entity) -> i32 {
    let path = ctx::prefab(world, e).map(|p| p.path.to_ascii_lowercase()).unwrap_or_default();
    if path.contains("workbench3") {
        3
    } else if path.contains("workbench2") {
        2
    } else {
        1
    }
}

/// Workbench.ServerInit on the live inventory: its slots raised to `RequiredInventorySlots`,
/// `canAcceptItem = ItemFilter`. TODO(exact): `originalMaxHealth` and the trigger cache are not kept
/// (only workbench upgrades read them, not modelled).
pub fn workbench_server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "Workbench") {
        return;
    }
    // `Workbench.upgradeSlotCount`'s field initializer
    let upgrades = ctx::prefab(world, e).and_then(|p| p.consts.get("upgradeSlotCount")?.as_i64()).unwrap_or(4) as i32;
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let (slots, _) = super::workbench_port::server_init(inv.0.capacity, upgrades, 0.0, &mut Default::default(), None, None);
    inv.0.capacity = slots;
    inv.0.accept = crate::item::container::Accept::Workbench;
}

/// port: Workbench.RPC_OpenUpgradeInventory — lootable, not static, `CanInteract` and
/// `CanBuild`: `PlayerOpenLoot(player, "workbench_upgrades")` (the deployed benches' own panel).
#[crate::probe::hit]
pub fn open_upgrade_inventory(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if is_static(world, rpc.target)
        || !crate::loot::pickup::can_interact(world, rpc.player)
        || !crate::privilege::lookup::can_build(world, rpc.player)
    {
        rpc.reject("static, CanInteract or CanBuild");
        return Ok(());
    }
    crate::loot::panel::player_open_loot(world, rpc.player, rpc.target);
    Ok(())
}

/// port: Workbench.RPC_SendTechTreeMultiplier — `RPC_TechTreeMultiplier(1)`: no upgrades.
#[crate::probe::hit]
pub fn send_tech_tree_multiplier(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    ctx::rpc_player(world, rpc.target, rpc.player, "RPC_TechTreeMultiplier", Args::new().f32(1.0));
    Ok(())
}

/// port: Workbench.RPC_TechTreeUnlock — reads its arguments; the tech trees are not baked, so
/// `GetTechTreeForLevel` finds none (TODO).
#[crate::probe::hit]
pub fn tech_tree_unlock(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    r.i32().or_kick(rpc)?;
    r.i32().or_kick(rpc)?;
    r.bool().or_kick(rpc)?;
    rpc.reject("tech trees not ported");
    Ok(())
}

/// port: Workbench.RPC_OpenRecycleBin — needs an installed recycle-bin upgrade; upgrades are not
/// ported, so there is none.
#[crate::probe::hit]
pub fn open_recycle_bin(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    rpc.reject("no recycle bin upgrade");
    Ok(())
}

/// `Workbench_Experiment_Tier_<n>.subSpawn.Length` (loot.json `experimentalItems`).
fn experiment_entries(level: i32) -> i32 {
    match level {
        2 => 114,
        3 => 18,
        _ => 94,
    }
}

/// port: Workbench.RPC_BeginExperiment — not working: the `Random.Range` start into the tier's
/// experiment list, the start effect, `On` (local), the inventory locked, `ExperimentComplete`
/// in 5 s, SendNetworkUpdate. Assumes the player has something left to unlock (unlocked items
/// are not tracked) and leaves an item in slot 0 where it is (TODO: hand it back).
#[crate::probe::hit]
pub fn begin_experiment(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if ctx::has(world, e, ON) {
        return Ok(());
    }
    let n = experiment_entries(workbench_level(world, e));
    crate::rand::range_int(world, "Workbench.RPC_BeginExperiment", 0, n);
    let zero = PVec3::ZERO;
    crate::combat::effects::run_on(world, EXPERIMENT_START, e, 0, zero, zero, 0, 0);
    ctx::set_local(world, e, ON, true);
    set_locked(world, e, true);
    ctx::invoke(world, e, timer(Timer::ExperimentComplete), 5.0);
    ctx::update(world, e);
    Ok(())
}

/// port: Workbench.ExperimentComplete — without the scrap and blueprint step (TODO): `On` off,
/// unlocked, SendNetworkUpdate.
#[crate::probe::hit]
pub fn experiment_complete(world: &mut World, e: Entity) {
    ctx::set_local(world, e, ON, false);
    set_locked(world, e, false);
    ctx::update(world, e);
}

/// port: ResearchTable.DoResearch — not researching, an item alone in slot 0 with a blueprint:
/// `ResearchAttemptFinished` in 10 s, the inventory locked, `On` (local), SendNetworkUpdate, the
/// looter's panel sent, the start effect. `isResearchable` is approximated by a user-craftable
/// blueprint; `onlyOneUser` tables (static ones) need the player looting this one.
#[crate::probe::hit]
pub fn do_research(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if ctx::has(world, e, ON) || crate::plugins::interact_hooks::can_research(world, e, rpc.player) {
        return Ok(());
    }
    let target = world.get::<LootInventory>(e).and_then(|i| {
        let ix = i.0.slot(0)?;
        Some((i.0.items[ix].itemid, i.0.items[ix].amount))
    });
    let Some((itemid, amount)) = target else {
        rpc.reject("no item in slot 0");
        return Ok(());
    };
    let researchable = world
        .resource::<crate::truth::blueprints::Blueprints>()
        .get(itemid)
        .is_some_and(|b| b.user_craftable);
    let looting = world.get::<Looting>(rpc.player).and_then(|l| l.source) == Some(e);
    if amount > 1 || !researchable || (is_static(world, e) && !looting) {
        rpc.reject("not researchable");
        return Ok(());
    }
    if rsf_plugins::subscribed(rsf_plugins::Hook::OnItemResearch)
        && let Some(it) = world.get::<LootInventory>(e).and_then(|i| i.0.slot(0).map(|ix| i.0.items[ix].clone()))
    {
        let h = rsf_plugins::HookItem { item_id: it.itemid, amount: it.amount, skin: it.skin };
        crate::plugins::interact_hooks::item_research(world, e, rpc.player, h, it.uid);
    }
    super::bench_save::set_research_finish(world, e, Some(RESEARCH_DURATION));
    ctx::invoke(world, e, timer(Timer::ResearchFinished), RESEARCH_DURATION);
    set_locked(world, e, true);
    ctx::set_local(world, e, ON, true);
    ctx::update(world, e);
    if looting {
        crate::loot::panel::send_update(world, rpc.player);
    }
    let zero = PVec3::ZERO;
    crate::combat::effects::run_on(world, RESEARCH_START, e, 0, zero, zero, 0, 0);
    Ok(())
}

/// port: ResearchTable.ResearchAttemptFinished — without the scrap and blueprint
/// exchange (TODO): an immediate update, unlocked, `On` off, SendNetworkUpdate.
/// port: ResearchTable.EndResearch
#[crate::probe::hit]
pub fn research_finished(world: &mut World, e: Entity) {
    ctx::update_now(world, e);
    set_locked(world, e, false);
    ctx::set_local(world, e, ON, false);
    super::bench_save::set_research_finish(world, e, None);
    ctx::update(world, e);
}

/// The benches'`PostServerLoad`: no saved state leaves an inventory locked.
pub fn post_server_load(world: &mut World, e: Entity) {
    if ctx::is(world, e, "ResearchTable") {
        research_post_server_load(world, e);
    } else if ctx::is(world, e, "Workbench") {
        workbench_post_server_load(world, e);
    }
}

/// port: ResearchTable.PostServerLoad — a research saved in progress starts its time over.
#[crate::probe::hit]
fn research_post_server_load(world: &mut World, e: Entity) {
    if ctx::has(world, e, ON) {
        ctx::invoke(world, e, timer(Timer::ResearchFinished), RESEARCH_DURATION);
    }
    set_locked(world, e, false);
}

/// port: Workbench.PostServerLoad — an experiment saved in progress is dropped.
/// TODO(exact): RebuildUpgradeCache and RefreshRuntimeUpgrades (upgrades are not modelled).
#[crate::probe::hit]
fn workbench_post_server_load(world: &mut World, e: Entity) {
    ctx::set(world, e, ON, false);
    set_locked(world, e, false);
}

/// port: RepairBench.RepairItem — only with an item in slot 0; repair costs are not ported (TODO).
#[crate::probe::hit]
pub fn repair_item(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if slot_taken(world, rpc.target, 0) {
        rpc.reject("repair not ported");
    }
    Ok(())
}

/// port: RepairBench.ChangeSkin — only with an item in slot 0; skins are not ported (TODO).
#[crate::probe::hit]
pub fn change_skin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    r.i32().or_kick(rpc)?;
    if r.remaining() > 0 {
        r.u64().or_kick(rpc)?;
    }
    if slot_taken(world, rpc.target, 0) {
        rpc.reject("skins not ported");
    }
    Ok(())
}

/// port: MixingTable.SVSwitch — off stops mixing (`On` off, immediate update); on needs a
/// matching recipe, and the recipes are not baked: an empty table matches none (TODO).
#[crate::probe::hit]
pub fn mixing_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    let e = rpc.target;
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnMixingTableToggle, e, rpc.player) || on == ctx::has(world, e, ON) {
        return Ok(());
    }
    if on {
        rpc.reject("mixing recipes not ported");
    } else {
        ctx::set_local(world, e, ON, false);
        super::bench_save::stop_mixing(world, e);
        ctx::update_now(world, e);
    }
    Ok(())
}

/// port: MixingTable.SV_FillInventoryForRecipe — reads the recipe index and amount; the recipe
/// list is not baked (TODO).
#[crate::probe::hit]
pub fn fill_for_recipe(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    r.i32().or_kick(rpc)?;
    r.i32().or_kick(rpc)?;
    rpc.reject("mixing recipes not ported");
    Ok(())
}
