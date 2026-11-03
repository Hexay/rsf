//! `BasePlayer.RPC_Assist`: picking a downed player back up.

use bevy_ecs::prelude::*;

use super::wounded::{WOUNDED, stop_wounded};
use crate::entity::guards::is_visible;
use crate::entity::player::Player;
use crate::loot::pickup::can_interact;

/// `StringPool.Get("RPC_Assist")`.
pub const RPC_ASSIST: u32 = 970_468_557;

/// port: BasePlayer.RPC_Assist (guard IsVisible(3)) — someone else who can interact stops the
/// target's wounding (no stats). `false`: the target is not a player.
#[crate::probe::port(this = target)]
pub fn rpc_assist(world: &mut World, helper: Entity, target: Entity) -> bool {
    let Some(p) = world.get::<Player>(target) else {
        return false;
    };
    let wounded = p.has(WOUNDED);
    if !is_visible(world, target, helper, 3.0) {
        tracing::debug!(target: "rsf_server::validate", "RPC_Assist: IsVisible(3)");
        return true;
    }
    if can_interact(world, helper) && helper != target && wounded {
        stop_wounded(world, target);
    }
    true
}
