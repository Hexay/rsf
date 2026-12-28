//! Cuffing another player: `Handcuffs.RPC_ReqLock` and a hit with the cuffs.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::prisoner_hood::{drop_and_toss_upwards, move_to_belt, move_to_main, take};
use crate::deployable::ctx::{self, Args};
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, player_flags, player_stall, sash};
use crate::item::item_flags::IS_ON;
use crate::item::moves::BELT;
use crate::notify::gesture;

/// handcuffs.entity's `UseDistance` and `lockEffect`.
const USE_DISTANCE: f32 = 1.8;
const LOCK_EFFECT: &str = "assets/prefabs/tools/handcuffs/effects/handcuffs-lock.prefab";

/// port: Handcuffs.RPC_ReqLock
#[crate::probe::hit]
pub fn req_lock(world: &mut World, player: Entity, cuffs: Entity, args: &[u8]) -> Result<(), RpcError> {
    let id = rsf_net::NetReader::new(args).u64()?;
    let victim = world.resource::<NetIndex>().0.get(&NetId(id)).copied();
    if let Some(victim) = victim.filter(|&v| world.get::<Player>(v).is_some()) {
        handcuff_victim(world, cuffs, victim, player);
    }
    Ok(())
}

/// port: Handcuffs.DoAttackShared — no damage, effects, condition loss or attack cooldown.
#[crate::probe::hit]
pub fn attack_shared(world: &mut World, cuffs: Entity, hit: Option<Entity>) {
    let victim = hit.filter(|&t| world.get::<Player>(t).is_some());
    if let (Some(victim), Some(owner)) = (victim, owner_player(world, cuffs)) {
        handcuff_victim(world, cuffs, victim, owner);
    }
}

/// port: Handcuffs.SV_HandcuffVictim
/// TODO(exact): a bot victim's `Inventory.EquipItemInSlot(victim, 0)`.
#[crate::probe::hit]
fn handcuff_victim(world: &mut World, cuffs: Entity, victim: Entity, handcuffer: Entity) {
    let may = player_stall::current_gesture_is_surrendering(world, victim) || crate::combat::wounded::is_wounded(world, victim);
    if player_flags::is_restrained(world, victim) || !may || !within_reach(world, victim, handcuffer) {
        return;
    }
    let Some(uid) = world.get::<Held>(cuffs).map(|h| h.item_uid) else { return };
    let Some(owner) = owner_player(world, cuffs).filter(|&o| set_on(world, o, uid, true)) else { return };
    sash::set_player_flag(world, victim, player_flags::pf::IS_RESTRAINED, true);
    ctx::update_now(world, victim);
    if !move_to_belt(world, owner, victim, uid) && !(make_room(world, victim) && move_to_belt(world, owner, victim, uid)) {
        set_on(world, owner, uid, false);
        sash::set_player_flag(world, victim, player_flags::pf::IS_RESTRAINED, false);
        return;
    }
    gesture::cancel(world, victim);
    let slot = world.get::<PlayerInventory>(victim).and_then(|i| i.containers.item(uid)).map_or(0, |i| i.position);
    ctx::rpc_player(world, victim, victim, "SetActiveBeltSlot", Args::new().i32(slot).u64(uid));
    super::handcuffs::set_locked(world, cuffs, victim, uid, true);
    crate::combat::effects::run_on(world, LOCK_EFFECT, victim, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
}

fn within_reach(world: &World, a: Entity, b: Entity) -> bool {
    let at = |e| crate::entity::bounds::position(world, e);
    matches!((at(a), at(b)), (Some(a), Some(b)) if crate::math::unity::distance_v(a, b) <= USE_DISTANCE)
}

/// `item.SetFlag(IsOn, on)` with `MarkDirty`; `false` when the player has no such item.
fn set_on(world: &mut World, player: Entity, uid: u64, on: bool) -> bool {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return false };
    let Some((c, i)) = inv.containers.find(uid) else { return false };
    let flags = &mut inv.containers.0[c].items[i].flags;
    *flags = if on { *flags | IS_ON } else { *flags & !IS_ON };
    inv.containers.0[c].dirty = true;
    true
}

/// Belt slot 0's item goes to main, or onto the ground; `false` when that slot is empty.
fn make_room(world: &mut World, victim: Entity) -> bool {
    let first = world.get::<PlayerInventory>(victim).and_then(|inv| {
        let belt = &inv.containers.0[BELT];
        belt.slot(0).map(|i| belt.items[i].uid)
    });
    let Some(first) = first else { return false };
    if !move_to_main(world, victim, first)
        && let Some(mut item) = take(world, victim, first)
    {
        if let Some(contents) = item.contents.as_deref_mut() {
            gesture::lock_with_sub_items(contents, false);
        }
        drop_and_toss_upwards(world, item, victim);
    }
    true
}
