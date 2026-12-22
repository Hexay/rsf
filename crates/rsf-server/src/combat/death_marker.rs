//! A user's map notes (kept per user like the rest of PlayerState): the death marker
//! (`BasePlayer.ServerCurrentDeathNote` = `State.deathMarker`), set at each death and cleared by
//! `Server_ClearMapMarkers`, and the points of interest (`map_markers`). In memory only; notes
//! from before a replay's window are unknown here, and so is what `Pool<MapNote>` held then.
//!
//! `Pool<MapNote>`: `MapNote.ResetToPool` clears every field but sets `label` to `""`, so a note taken from the pool
//! sends an empty label and a new one (null) sends none. All free notes are alike, so the pool is their number.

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
/// `Pool.PoolCollection`'s capacity; a note freed beyond it is dropped.
const POOL_CAPACITY: usize = 512;

#[derive(Debug, Default)]
struct Notes {
    death: Option<MapNote>,
    points: Vec<MapNote>,
}

#[derive(Resource, Debug, Default)]
pub struct PlayerNotes {
    users: HashMap<u64, Notes>,
    free: usize,
}

impl PlayerNotes {
    pub fn points(&self, userid: u64) -> &[MapNote] {
        self.users.get(&userid).map_or(&[], |n| &n.points)
    }

    pub fn points_mut(&mut self, userid: u64) -> &mut Vec<MapNote> {
        &mut self.users.entry(userid).or_default().points
    }

    /// `Pool.Get<MapNote>()`.
    /// TODO(exact): pings take notes too (and never return them), as does a PlayerState loaded from the database.
    pub fn take_note(&mut self) -> MapNote {
        let pooled = self.free > 0;
        self.free -= usize::from(pooled);
        MapNote { label: pooled.then(String::new), ..Default::default() }
    }

    /// `MapNote.Dispose` of `n` notes.
    pub fn free_notes(&mut self, n: usize) {
        self.free = (self.free + n).min(POOL_CAPACITY);
    }

    fn clear_points(&mut self, userid: u64) {
        let n = self.users.get_mut(&userid).map_or(0, |u| u.points.drain(..).count());
        self.free_notes(n);
    }

    fn clear_death(&mut self, userid: u64) {
        let n = self.users.get_mut(&userid).and_then(|u| u.death.take()).map_or(0, |_| 1);
        self.free_notes(n);
    }
}

pub fn userid(world: &World, e: Entity) -> Option<u64> {
    world.get::<Player>(e).map(|p| p.userid)
}

/// The player's `ServerCurrentDeathNote`.
pub fn death_note(world: &World, e: Entity) -> Option<MapNote> {
    let id = userid(world, e)?;
    world.get_resource::<PlayerNotes>()?.users.get(&id)?.death.clone()
}

/// port: BasePlayer.Server_LogDeathMarker — the note (type 0) moved to `position` and sent
/// (`Client_AddNewDeathMarker`). NPCs have no `Player` here.
#[crate::probe::hit]
pub fn log_death_marker(world: &mut World, e: Entity, position: rsf_physics::Vec3) {
    let Some(id) = userid(world, e) else { return };
    let note = {
        let mut notes = world.get_resource_or_insert_with(PlayerNotes::default);
        let kept = notes.users.get_mut(&id).and_then(|n| n.death.take());
        let mut note = kept.unwrap_or_else(|| notes.take_note());
        note.world_position = Vector3 { x: position.x, y: position.y, z: position.z };
        notes.users.entry(id).or_default().death = Some(note.clone());
        note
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
        m.clear_death(id);
        m.clear_points(id);
    }
    crate::teams::update::team_update(world, e, false);
}

/// port: BasePlayer.Server_ClearPointsOfInterest — then `TeamUpdate`.
#[crate::probe::hit]
pub fn clear_points_of_interest(world: &mut World, e: Entity) {
    if let (Some(id), Some(mut m)) = (userid(world, e), world.get_resource_mut::<PlayerNotes>()) {
        m.clear_points(id);
    }
    crate::teams::update::team_update(world, e, false);
}
