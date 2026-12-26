//! Workbenches (upgrade panel) and what the benches share; research tables, tech trees and
//! experiments: `blueprints`. Not modelled: workbench upgrades and recycle bins.

use bevy_ecs::prelude::*;

use super::{Timer, timer};
use crate::base::flags::ON;
use crate::deployable::ctx::{self, Args, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::item::container_flags::IS_LOCKED;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;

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
pub(crate) fn set_locked(world: &mut World, e: Entity, locked: bool) {
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    inv.0.flags = if locked { inv.0.flags | IS_LOCKED } else { inv.0.flags & !IS_LOCKED };
    inv.0.dirty = true;
    loot_dirty(world, e);
}

pub(crate) fn is_static(world: &World, e: Entity) -> bool {
    ctx::prefab(world, e).is_some_and(|p| p.path.to_ascii_lowercase().contains("/static/"))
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
    ctx::rpc_player(world, rpc.target, rpc.player, "RPC_TechTreeMultiplier", Args::new().f32(crate::blueprints::tech_tree::COST_MULTIPLIER));
    Ok(())
}

/// port: Workbench.RPC_OpenRecycleBin — needs an installed recycle-bin upgrade; upgrades are not
/// ported, so there is none.
#[crate::probe::hit]
pub fn open_recycle_bin(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    rpc.reject("no recycle bin upgrade");
    Ok(())
}

/// The benches' `PostServerLoad`: no saved state leaves an inventory locked.
pub fn post_server_load(world: &mut World, e: Entity) {
    if ctx::is(world, e, "ResearchTable") {
        research_post_server_load(world, e);
    } else if ctx::is(world, e, "Workbench") {
        workbench_post_server_load(world, e);
    } else if ctx::is(world, e, "MixingTable") {
        super::mixing::post_server_load(world, e);
    }
}

/// port: ResearchTable.PostServerLoad — a research saved in progress starts its time over.
#[crate::probe::hit]
fn research_post_server_load(world: &mut World, e: Entity) {
    if ctx::has(world, e, ON) {
        ctx::invoke(world, e, timer(Timer::ResearchFinished), crate::blueprints::research::DURATION);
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
