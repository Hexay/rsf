//! Player-facing notifications that are not a gameplay system's own: gestures, mission
//! valid states, contacts (relationships).

pub mod contacts;
mod contacts_clock;
mod contacts_list;
pub mod contacts_rpc;
pub mod contacts_save;
mod contacts_seen;
pub mod contacts_wipe;
pub mod gesture;
pub mod gesture_rps;
pub mod gesture_rules;
pub mod mission_instance_port;
pub mod mission_point_port;
pub mod mission_positions;
pub mod mission_provider_port;
pub mod mission_state;
pub(crate) mod mission_vectors;
pub mod missions;
pub mod mugshots;
pub mod pins;
pub mod relationship_port;
pub mod server_emoji;
pub mod world_position_generator;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::net::Outbox;

/// The player RPCs of this module (`FromOwner`: the target is the sender's player); `false` when
/// not one of them.
pub fn on_player_rpc(world: &mut World, player: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    match msg.name_id {
        gesture::SERVER_START_GESTURE => gesture::rpc_start(world, player, &msg.args)?,
        gesture::SERVER_CANCEL_GESTURE => gesture::rpc_cancel(world, player),
        gesture_rps::SELECTED_RPS_OPTION => gesture_rps::rpc_selected(world, player, &msg.args)?,
        missions::SERVER_REQUEST_VALID_MISSIONS_UPDATE => missions::rpc_request(world, player),
        _ => return Ok(false),
    }
    Ok(true)
}

/// `entity.ClientRPC(RpcTarget.Player(name, player), args)`: to `player`'s connection, if any.
pub(crate) fn rpc_to_player(world: &mut World, entity: Entity, player: Entity, name: &str, args: Vec<u8>) {
    let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(entity).map(|n| n.id),
    ) else {
        return;
    };
    let name_id = world.resource::<crate::truth::StringPool>().get(name);
    crate::entity::rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name_id, args);
}
