//! A user's death marker (`BasePlayer.ServerCurrentDeathNote` = `State.deathMarker`, kept per
//! user like the rest of PlayerState): set at each death, sent in `Client_ReceiveMarkers`,
//! cleared by `Server_ClearMapMarkers`. In memory only; a marker from before a replay's window
//! is unknown here.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::MapNote;
use rsf_proto::generated::unityengine::Vector3;

use crate::entity::player::Player;
use crate::entity::{Networkable, rpc};
use crate::net::Outbox;

/// StringPool id of `Client_AddNewDeathMarker`.
const CLIENT_ADD_NEW_DEATH_MARKER: u32 = 1_090_824_565;

#[derive(Resource, Debug, Default)]
pub struct DeathMarkers(HashMap<u64, MapNote>);

fn userid(world: &World, e: Entity) -> Option<u64> {
    world.get::<Player>(e).map(|p| p.userid)
}

/// The player's `ServerCurrentDeathNote`.
pub fn death_note(world: &World, e: Entity) -> Option<MapNote> {
    let id = userid(world, e)?;
    world.get_resource::<DeathMarkers>()?.0.get(&id).cloned()
}

/// port: BasePlayer.Server_LogDeathMarker — the note (type 0) moved to `position` and sent
/// (`Client_AddNewDeathMarker`). NPCs have no `Player` here.
#[crate::probe::hit]
pub fn log_death_marker(world: &mut World, e: Entity, position: rsf_physics::Vec3) {
    let Some(id) = userid(world, e) else { return };
    let note = {
        let mut markers = world.get_resource_or_insert_with(DeathMarkers::default);
        // Pool.Get<MapNote>: a recycled note's ResetToPool left `label = ""`, which serializes
        let note = markers.0.entry(id).or_insert_with(|| MapNote { label: Some(String::new()), ..Default::default() });
        note.world_position = Vector3 { x: position.x, y: position.y, z: position.z };
        note.clone()
    };
    let (Some(conn), Some(net)) = (
        world.get::<Player>(e).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let args = match note.to_bytes() {
        Ok(b) => b,
        Err(err) => return tracing::error!("encoding MapNote: {err}"),
    };
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, net, CLIENT_ADD_NEW_DEATH_MARKER, args);
}

/// port: BasePlayer.Server_ClearMapMarkers — the death note (no points of interest exist here),
/// then `TeamUpdate`.
#[crate::probe::hit]
pub fn clear(world: &mut World, e: Entity) {
    if let (Some(id), Some(mut m)) = (userid(world, e), world.get_resource_mut::<DeathMarkers>()) {
        m.0.remove(&id);
    }
    crate::teams::update::team_update(world, e, false);
}

/// port: BasePlayer.Server_ClearPointsOfInterest — the (never kept) points of interest, then
/// `TeamUpdate`.
#[crate::probe::hit]
pub fn clear_points_of_interest(world: &mut World, e: Entity) {
    crate::teams::update::team_update(world, e, false);
}
