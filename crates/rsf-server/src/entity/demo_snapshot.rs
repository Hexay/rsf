//! An admin's client starting a demo recording: everything it knows again, so the demo opens with the full state.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;

use super::groups::{Subscriber, enter_visibility};
use super::rpc_server::RpcError;

const GLOBAL_NETWORK_GROUP: u32 = 0;

/// port: BasePlayer.Server_OnClientDemoRecordingStateChanged
// TODO: `RpcTarget`'s readers of playersRecordingClientDemos (other players' RPCs to a recording admin) are not ported
#[crate::probe::hit]
pub fn on_client_demo_recording_state_changed(world: &mut World, player: Entity, args: &[u8]) -> Result<(), RpcError> {
    let Some(was) = world.get::<Subscriber>(player).map(|s| s.recording_demo) else { return Ok(()) };
    let recording = super::player_flags::is_admin(world, player)
        && NetReader::new(args).bool().map_err(|_| RpcError::InHandler("Server_OnClientDemoRecordingStateChanged"))?;
    if let Some(mut s) = world.get_mut::<Subscriber>(player) {
        s.recording_demo = recording;
    }
    if recording && !was {
        send_complete_snapshot(world, player);
    }
    Ok(())
}

/// port: BasePlayer.SendCompleteSnapshot
/// inlines: BasePlayer.SendGlobalSnapshot, BasePlayer.SendSubscribedGroupsSnapshot
#[crate::probe::hit]
pub fn send_complete_snapshot(world: &mut World, player: Entity) {
    super::network::send_network_update_immediate(world, player);
    enter_visibility(world, player, GLOBAL_NETWORK_GROUP);
    let Some((conn, groups)) = world.get::<Subscriber>(player).map(|s| (s.conn, s.subscribed.clone())) else { return };
    for g in groups.into_iter().filter(|&g| g != GLOBAL_NETWORK_GROUP) {
        enter_visibility(world, player, g);
    }
    super::entity_updates::send_entity_update(world, player);
    super::trees::send_snapshot(world, player);
    crate::conn::ready::send_replicated_vars(world, conn);
}
