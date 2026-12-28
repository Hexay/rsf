//! A user's map notes (kept per user like the rest of PlayerState): the death marker
//! (`BasePlayer.ServerCurrentDeathNote` = `State.deathMarker`), set at each death and cleared by
//! `Server_ClearMapMarkers`, and the points of interest (`map_markers`). In memory only; notes
//! from before a replay's window are unknown here.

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

#[derive(Debug, Default)]
struct Notes {
    death: Option<MapNote>,
    points: Vec<MapNote>,
    pings: Vec<MapNote>,
}

#[derive(Resource, Debug, Default)]
pub struct PlayerNotes {
    notes: HashMap<u64, Notes>,
    /// `BasePlayer.lastTick` (`pings::tick_pings`), as the `Time.time` it was set at.
    pub last_ping_tick: HashMap<Entity, f32>,
    /// `Pool<MapNote>.Collection.ItemsInStack`: 0 at a replay's start, whatever vanilla's held.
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

    pub fn pings(&self, userid: u64) -> &[MapNote] {
        self.notes.get(&userid).map_or(&[], |n| &n.pings)
    }

    pub fn pings_mut(&mut self, userid: u64) -> &mut Vec<MapNote> {
        &mut self.notes.entry(userid).or_default().pings
    }

    pub fn points(&self, userid: u64) -> &[MapNote] {
        self.notes.get(&userid).map_or(&[], |n| &n.points)
    }

    pub fn points_mut(&mut self, userid: u64) -> &mut Vec<MapNote> {
        &mut self.notes.entry(userid).or_default().points
    }
}

pub fn userid(world: &World, e: Entity) -> Option<u64> {
    world.get::<Player>(e).map(|p| p.userid)
}

/// The player's `ServerCurrentDeathNote`.
pub fn death_note(world: &World, e: Entity) -> Option<MapNote> {
    let id = userid(world, e)?;
    world.get_resource::<PlayerNotes>()?.notes.get(&id)?.death.clone()
}

/// port: BasePlayer.Server_LogDeathMarker — the note (type 0) moved to `position` and sent
/// (`Client_AddNewDeathMarker`). NPCs have no `Player` here.
#[crate::probe::hit]
pub fn log_death_marker(world: &mut World, e: Entity, position: rsf_physics::Vec3) {
    let Some(id) = userid(world, e) else { return };
    let note = {
        let mut notes = world.get_resource_or_insert_with(PlayerNotes::default);
        if notes.notes.entry(id).or_default().death.is_none() {
            let label = notes.take_label();
            notes.notes.entry(id).or_default().death = Some(MapNote { label, ..Default::default() });
        }
        let note = notes.notes.entry(id).or_default().death.get_or_insert_default();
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

/// port: BasePlayer.Server_ClearMapMarkers — the death note and the points of interest, then
/// `TeamUpdate`.
#[crate::probe::hit]
pub fn clear(world: &mut World, e: Entity) {
    if let (Some(id), Some(mut m)) = (userid(world, e), world.get_resource_mut::<PlayerNotes>()) {
        let n = m.notes.entry(id).or_default();
        let freed = usize::from(n.death.take().is_some()) + n.points.drain(..).count();
        m.give_back(freed);
    }
    crate::teams::update::team_update(world, e, false);
}

/// port: BasePlayer.Server_ClearPointsOfInterest — then `TeamUpdate`.
#[crate::probe::hit]
pub fn clear_points_of_interest(world: &mut World, e: Entity) {
    if let (Some(id), Some(mut m)) = (userid(world, e), world.get_resource_mut::<PlayerNotes>()) {
        let freed = m.points_mut(id).drain(..).count();
        m.give_back(freed);
    }
    crate::teams::update::team_update(world, e, false);
}
