//! What one player does to a cuffed other one: takes the cuffs back, pushes them. The hood: `prisoner_hood`.

use bevy_ecs::prelude::*;

use super::handcuffs;
use crate::combat::state::is_dead;
use crate::conn::convars;
use crate::entity::held::Held;
use crate::entity::player_flags::{is_restrained, is_sleeping};
use crate::gather::give::{GiveReason, give_item};
use crate::math::Vec3;
use crate::vehicle::Mounted;

/// port: BasePlayer.RPC_ReqRemoveCuffs
#[crate::probe::hit]
pub fn rpc_req_remove_cuffs(world: &mut World, player: Entity, target: Entity) {
    if is_dead(world, target) || !is_restrained(world, target) || player == target {
        return;
    }
    if let Some(cuffs) = handcuffs::held_cuffs(world, target) {
        unlock_and_return_to_player(world, cuffs, player);
    }
}

/// port: Handcuffs.UnlockAndReturnToPlayer
#[crate::probe::hit]
fn unlock_and_return_to_player(world: &mut World, cuffs: Entity, return_to_player: Entity) {
    let Some(owner) = crate::entity::held_port::get_owner_player(world, cuffs) else { return };
    let Some(uid) = world.get::<Held>(cuffs).map(|h| h.item_uid) else { return };
    handcuffs::set_locked(world, cuffs, owner, uid, false);
    if let Some(item) = super::prisoner_hood::take(world, owner, uid) {
        give_item(world, return_to_player, item, GiveReason::Generic);
    }
}

/// port: BasePlayer.RPC_ReqDoRestrainedPush
#[crate::probe::hit]
pub fn rpc_req_do_restrained_push(world: &mut World, player: Entity, target: Entity) {
    if is_sleeping(world, target) || is_dead(world, target) || !is_restrained(world, target) || player == target {
        return;
    }
    if let Some(cuffs) = handcuffs::held_cuffs(world, target) {
        handcuffs::interrupt_unlock_mini_game(world, cuffs, true);
        handcuffs::repair_on_push(world, cuffs);
    }
    if world.get::<Mounted>(target).is_some() {
        return crate::vehicle::mount::ensure_dismounted(world, target);
    }
    let forward = crate::combat::player::body_forward(world, player) * 10.0;
    crate::entity::player_misc::do_push(world, target, Vec3::new(forward.x, 3.0, forward.z), true);
    let damage = convars::float(world, "handcuffs.restrainedpushdamage", 5.0);
    crate::combat::hurt_call::hurt_amount(world, target, damage, crate::combat::damage::GENERIC, Some(player), false);
}
