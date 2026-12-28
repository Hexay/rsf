//! `Handcuffs`' unlock minigame: its start, cancel and completion, and the wear of the time played.
//! Locking a victim: `handcuff_victim`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use crate::deployable::ctx::{Args, pooled};
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetIndex, Networkable, player_flags, rpc, sash};
use crate::net::Outbox;
use crate::sim::SimTime;

/// handcuffs.entity's `ConditionLossPerSecond` and `escapeEffect`.
const CONDITION_LOSS_PER_SECOND: f32 = 1.0;
const ESCAPE_EFFECT: &str = "assets/prefabs/tools/handcuffs/effects/handcuffs-break.prefab";
/// `Item.Flag.IsOn`.
const IS_ON: i32 = 2;

fn started(world: &mut World) -> &mut rustc_hash::FxHashMap<Entity, f32> {
    &mut world.resource_mut::<NetIndex>().into_inner().1.unlock_started
}

fn now(world: &World) -> f32 {
    world.resource::<SimTime>().seconds()
}

/// port: Handcuffs.RPC_ReqStartUnlockMiniGame
/// port: Handcuffs.SV_StartUnlockMiniGame
/// port: Handcuffs.StartUnlockMiniGame
#[crate::probe::hit]
pub fn req_start(world: &mut World, player: Entity, cuffs: Entity, _: &[u8]) -> Result<(), RpcError> {
    if crate::combat::state::is_dead(world, player) || crate::combat::wounded::is_wounded(world, player) {
        return Ok(());
    }
    interrupt_unlock_mini_game(world, cuffs, false);
    let at = now(world);
    started(world).insert(cuffs, at);
    to_player(world, cuffs, player, "CL_StartUnlockMiniGame", Args::new());
    Ok(())
}

/// port: Handcuffs.RPC_ReqCancelUnlockMiniGame
/// port: Handcuffs.SV_CancelUnlockMiniGame
#[crate::probe::hit]
pub fn req_cancel(world: &mut World, _: Entity, cuffs: Entity, _: &[u8]) -> Result<(), RpcError> {
    interrupt_unlock_mini_game(world, cuffs, false);
    Ok(())
}

/// port: Handcuffs.RPC_ReqCompleteUnlockMiniGame
/// port: Handcuffs.SV_ReqCompleteUnlockMiniGame
#[crate::probe::hit]
pub fn req_complete(world: &mut World, player: Entity, cuffs: Entity, _: &[u8]) -> Result<(), RpcError> {
    interrupt_unlock_mini_game(world, cuffs, false);
    crate::combat::effects::run_on(world, ESCAPE_EFFECT, player, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    Ok(())
}

/// port: Handcuffs.InterruptUnlockMiniGame
#[crate::probe::hit]
pub(super) fn interrupt_unlock_mini_game(world: &mut World, cuffs: Entity, was_pushed_or_damaged: bool) {
    if let Some(at) = started(world).remove(&cuffs)
        && !was_pushed_or_damaged
    {
        let elapsed = now(world) - at;
        modify_condition_for_elapsed_time(world, cuffs, elapsed);
    }
    if let Some(owner) = owner_player(world, cuffs) {
        let reason = if was_pushed_or_damaged { 2.0 } else { 0.0 };
        to_player(world, cuffs, owner, "CL_CancelUnlockMiniGame", Args::new().f32(reason));
    }
}

/// port: Handcuffs.RepairOnPush
#[crate::probe::hit]
pub(super) fn repair_on_push(world: &mut World, cuffs: Entity) {
    let (Some(owner), Some(uid)) = (owner_player(world, cuffs), world.get::<Held>(cuffs).map(|h| h.item_uid)) else { return };
    let max_loss = crate::conn::convars::float(world, "handcuffs.maxconditionrepairlossonpush", 0.4);
    crate::item_menu::repair_carried(world, owner, uid, max_loss);
}

/// port: Handcuffs.ModifyConditionForElapsedTime
#[crate::probe::hit]
fn modify_condition_for_elapsed_time(world: &mut World, cuffs: Entity, elapsed: f32) {
    let (Some(owner), Some(uid)) = (owner_player(world, cuffs), world.get::<Held>(cuffs).map(|h| h.item_uid)) else { return };
    let Some(mut inv) = world.get_mut::<PlayerInventory>(owner) else { return };
    let Some((c, i)) = inv.containers.find(uid) else { return };
    let item = &mut inv.containers.0[c].items[i];
    let condition = item.condition.map_or(0.0, |(c, _)| c);
    let mut loss = elapsed * CONDITION_LOSS_PER_SECOND;
    if loss + 1.0 >= condition {
        loss = condition;
    }
    if elapsed <= 0.0 || (loss <= 1.0 && loss < condition) {
        return;
    }
    let (dirty, _) = item.lose_condition(loss);
    let broken = item.is_broken();
    if dirty {
        inv.containers.0[c].dirty = true;
    }
    if broken {
        crate::emit::live::player::apply_wounded_start_time(world, owner);
        set_locked(world, cuffs, owner, uid, false);
        crate::building::pay::use_item(world, owner, uid);
    }
}

/// `GetHeldEntity() as Handcuffs`.
pub(super) fn held_cuffs(world: &World, player: Entity) -> Option<Entity> {
    crate::entity::player_held::get_held_entity(world, player).filter(|&e| crate::deployable::ctx::is(world, e, "Handcuffs"))
}

/// Whether `player` holds handcuffs that are `Locked` (their item's `IsOn`).
pub fn holds_locked(world: &World, player: Entity) -> bool {
    held_cuffs(world, player).is_some()
        && world.get::<PlayerInventory>(player).and_then(|i| i.active()).is_some_and(|i| i.flags & IS_ON != 0)
}

/// port: Handcuffs.SetLocked
#[crate::probe::hit]
pub(super) fn set_locked(world: &mut World, cuffs: Entity, owner: Entity, uid: u64, flag: bool) {
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(owner)
        && let Some((c, i)) = inv.containers.find(uid)
    {
        let flags = &mut inv.containers.0[c].items[i].flags;
        *flags = if flag { *flags | IS_ON } else { *flags & !IS_ON };
    }
    sash::set_player_flag(world, owner, player_flags::pf::IS_RESTRAINED, flag);
    let restraints = &mut world.resource_mut::<NetIndex>().into_inner().1.restraint_items;
    if flag {
        restraints.insert(owner, uid);
    } else {
        restraints.remove(&owner);
    }
    crate::notify::gesture::set_locked_by_restraint(world, owner, flag);
    to_player(world, cuffs, owner, "CL_SetLocked", Args::new().bool(flag));
}

/// `ClientRPC(RpcTarget.Player(name, player), …)`.
fn to_player(world: &mut World, cuffs: Entity, player: Entity, name: &str, args: Args) {
    let (Some(conn), Some(id)) = (world.get::<Player>(player).and_then(|p| p.owner), world.get::<Networkable>(cuffs).map(|n| n.id)) else {
        return;
    };
    let name_id = pooled(world, name);
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name_id, args.0);
}
