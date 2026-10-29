//! Player-facing notifications that are not a gameplay system's own: gesture cancels, mission
//! valid states, contacts (relationships).

pub mod gesture;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

/// The player RPCs of this module (`FromOwner`: the target is the sender's player); `false` when
/// not one of them.
pub fn on_player_rpc(world: &mut World, player: Entity, msg: &RpcMessage) -> bool {
    match msg.name_id {
        gesture::SERVER_CANCEL_GESTURE => gesture::rpc_cancel(world, player),
        _ => return false,
    }
    true
}
