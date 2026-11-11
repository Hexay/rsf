//! `BasePlayer` gestures, the cancel side only: nothing starts one yet (`Server_StartGesture`
//! needs `GestureCollection`, not in the truth dump), so `currentGesture` is always null and
//! `InGesture` false — the calls guarded by it (`Die`, mounting) never cancel.

use bevy_ecs::prelude::*;

use crate::entity::rpc_server::calls_per_second;

/// `Server_CancelGesture` (`RPC_Server.FromOwner`, `CallsPerSecond(10)`).
pub const SERVER_CANCEL_GESTURE: u32 = 1_005_040_107;

/// The RPC: rate-limited on the player's history, then [`cancel`].
pub fn rpc_cancel(world: &mut World, player: Entity) {
    if calls_per_second(world, player, SERVER_CANCEL_GESTURE, 10) {
        cancel(world, player);
    }
}

/// port: BasePlayer.Server_CancelGesture — `Client_RemoteCancelledGesture` to the network group,
/// whether or not a gesture runs. The `WaitingForGestureInteraction` flag it clears is never set
/// here, and there is no surrender restraint to lift.
#[crate::probe::hit]
pub fn cancel(world: &mut World, player: Entity) {
    let id = world
        .resource::<crate::truth::StringPool>()
        .get("Client_RemoteCancelledGesture");
    crate::entity::rpc::rpc_to_group(world, player, id, Vec::new());
}
