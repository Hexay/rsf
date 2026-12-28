//! What one player does to a cuffed other one: takes the cuffs back. The hood: `prisoner_hood`.

use bevy_ecs::prelude::*;

use super::handcuffs;
use crate::combat::state::is_dead;
use crate::entity::held::Held;
use crate::entity::player_flags::is_restrained;
use crate::gather::give::{GiveReason, give_item};

/// port: BasePlayer.RPC_ReqRemoveCuffs
#[crate::probe::hit]
pub fn rpc_req_remove_cuffs(world: &mut World, player: Entity, target: Entity) {
    if is_dead(world, target) || !is_restrained(world, target) || player == target {
        return;
    }
    if let Some(cuffs) = handcuffs::held_cuffs(world, target) {
        unlock_and_return_to_player(world, cuffs, target, player);
    }
}

/// port: Handcuffs.UnlockAndReturnToPlayer
#[crate::probe::hit]
fn unlock_and_return_to_player(world: &mut World, cuffs: Entity, owner: Entity, return_to: Entity) {
    let Some(uid) = world.get::<Held>(cuffs).map(|h| h.item_uid) else { return };
    handcuffs::set_locked(world, cuffs, owner, uid, false);
    if let Some(item) = super::prisoner_hood::take(world, owner, uid) {
        give_item(world, return_to, item, GiveReason::Generic);
    }
}
