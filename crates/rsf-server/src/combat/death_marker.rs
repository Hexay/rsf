//! A user's map notes, in their PlayerState (`persist::player_states`): the death marker
//! (`BasePlayer.ServerCurrentDeathNote` = `State.deathMarker`), set at each death and cleared by
//! `Server_ClearMapMarkers`, and the points of interest (`map_markers`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::MapNote;
use rsf_proto::generated::unityengine::Vector3;

use crate::entity::player::Player;
use crate::entity::{Networkable, rpc};
use crate::net::Outbox;
use crate::persist::player_states;

/// StringPool id of `Client_AddNewDeathMarker`.
const CLIENT_ADD_NEW_DEATH_MARKER: u32 = 1_090_824_565;

#[derive(Resource, Debug, Default)]
pub struct PlayerNotes {
    /// `BasePlayer.lastTick` (`pings::tick_pings`), as the `Time.time` it was set at.
    pub last_ping_tick: HashMap<Entity, f32>,
    /// `Pool<MapNote>.Collection.ItemsInStack`: 0 at a replay's start, whatever vanilla's held.
    // TODO(exact): notes read from the player state database come from the pool too.
    free: usize,
}

/// `PoolCollection.ItemsCapacity`.
const POOL_CAPACITY: usize = 512;

impl PlayerNotes {
    /// `Pool.Get<MapNote>()`'s label: "" on a used note (`MapNote.ResetToPool`), null on a new one.
    /// TODO(exact): `ClearDeathMarker` (tutorial only) frees a note with its label as it was.
    pub fn take_label(&mut self) -> Option<String> {
        let used = self.free > 0;
        self.free -= usize::from(used);
        used.then(String::new)
    }

    /// `n` notes disposed.
    pub fn give_back(&mut self, n: usize) {
        self.free = (self.free + n).min(POOL_CAPACITY);
    }
}

pub fn userid(world: &World, e: Entity) -> Option<u64> {
    world.get::<Player>(e).map(|p| p.userid)
}

pub fn take_label(world: &mut World) -> Option<String> {
    world.get_resource_or_insert_with(PlayerNotes::default).take_label()
}

pub fn give_back(world: &mut World, n: usize) {
    world.get_resource_or_insert_with(PlayerNotes::default).give_back(n);
}

/// The player's `ServerCurrentDeathNote`.
pub fn death_note(world: &World, e: Entity) -> Option<MapNote> {
    player_states::cached(world, userid(world, e)?)?.death_marker.as_deref().cloned()
}

/// port: BasePlayer.Server_LogDeathMarker — the note (type 0) moved to `position` and sent
/// (`Client_AddNewDeathMarker`). NPCs have no `Player` here.
#[crate::probe::hit]
pub fn log_death_marker(world: &mut World, e: Entity, position: rsf_physics::Vec3) {
    let Some(id) = userid(world, e) else { return };
    let fresh = if death_note(world, e).is_none() { MapNote { label: take_label(world), ..Default::default() } } else { MapNote::default() };
    let world_position = Vector3 { x: position.x, y: position.y, z: position.z };
    let note = player_states::change(world, id, |s| {
        let note = s.death_marker.get_or_insert_with(|| Box::new(fresh));
        note.world_position = world_position;
        note.as_ref().clone()
    });
    let (Some(note), Some(conn), Some(net)) = (
        note,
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

/// port: BasePlayer.Server_ClearMapMarkers — the death note and the points of interest, then
/// `TeamUpdate`.
#[crate::probe::hit]
pub fn clear(world: &mut World, e: Entity) {
    if let Some(id) = userid(world, e) {
        let freed = player_states::change(world, id, |s| usize::from(s.death_marker.take().is_some()) + s.points_of_interest.drain(..).count());
        give_back(world, freed.unwrap_or(0));
    }
    crate::teams::update::team_update(world, e, false);
}

/// port: BasePlayer.Server_ClearPointsOfInterest — then `TeamUpdate`.
#[crate::probe::hit]
pub fn clear_points_of_interest(world: &mut World, e: Entity) {
    if let Some(id) = userid(world, e) {
        let freed = player_states::change(world, id, |s| s.points_of_interest.drain(..).count());
        give_back(world, freed.unwrap_or(0));
    }
    crate::teams::update::team_update(world, e, false);
}
