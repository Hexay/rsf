//! A user's map markers (`State.pointsOfInterest`, kept beside the death note in [`PlayerNotes`]):
//! `Server_AddMarker` / `UpdateMarker` / `RemovePointOfInterest`, each answered with
//! `Client_ReceiveMarkers` and a `TeamUpdate` (a leader's markers are `leaderMapNotes`).

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_proto::generated::protobuf::{MapNote, MapNoteList};
use rsf_proto::{Limits, Message};

use super::death_marker::{PlayerNotes, death_note, userid};
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::entity::{Networkable, rpc};
use crate::net::Outbox;

/// `ConVar.Server.maximumMapMarkers`.
const MAXIMUM_MAP_MARKERS: usize = 5;
/// `GameTip.Styles.Blue_Short`.
const BLUE_SHORT: i32 = 3;
const MARKER_LIMIT: (&str, &str) = ("map.marker.limited", "Cannot place more than {0} markers.");
const MAX_LABEL: usize = 10;

/// `State.pointsOfInterest` of `userid`, in the order they were added.
pub fn points_of_interest(world: &World, userid: u64) -> &[MapNote] {
    world.get_resource::<PlayerNotes>().map_or(&[], |n| n.points(userid))
}

/// port: BasePlayer.Server_AddMarker
/// TODO(exact): `CanUseMapMarkers` is the active game mode's `mapMarkers`; no mode runs here.
#[crate::probe::hit]
pub fn add_marker(world: &mut World, e: Entity, args: &[u8]) -> Result<(), RpcError> {
    let Some(id) = userid(world, e) else { return Ok(()) };
    if points_of_interest(world, id).len() >= MAXIMUM_MAP_MARKERS {
        crate::base::toast_args(world, e, BLUE_SHORT, MARKER_LIMIT, &[MAXIMUM_MAP_MARKERS.to_string()]);
        return Ok(());
    }
    let mut note = read_note(world, &mut NetReader::new(args))?;
    let points = points_of_interest(world, id);
    if note.label.as_deref() == Some("auto-name")
        && let Some(n) = find_unused_number_name(points, 100)
    {
        note.label = Some(n.to_string());
    }
    validate_map_note(&mut note);
    if note.colour_index == -1 {
        note.colour_index = find_unused_point_of_interest_colour(points);
    }
    world.get_resource_or_insert_with(PlayerNotes::default).points_mut(id).push(note);
    changed(world, e);
    Ok(())
}

/// port: BasePlayer.Server_UpdateMarker — an index past the end is ignored; a negative one throws.
#[crate::probe::hit]
pub fn update_marker(world: &mut World, e: Entity, args: &[u8]) -> Result<(), RpcError> {
    let Some(id) = userid(world, e) else { return Ok(()) };
    let mut r = NetReader::new(args);
    let index = r.i32()?;
    if (points_of_interest(world, id).len() as i32) <= index {
        return Ok(());
    }
    let mut note = read_note(world, &mut r)?;
    validate_map_note(&mut note);
    // the message's own note (`using`), disposed on the throw below too
    let mut notes = world.get_resource_or_insert_with(PlayerNotes::default);
    notes.give_back(1);
    let i = usize::try_from(index).map_err(|_| RpcError::Read)?;
    notes.points_mut(id)[i] = note;
    changed(world, e);
    Ok(())
}

/// `msg.read.Proto<MapNote>()`: read into a note of the pool, which a malformed message never gives back.
fn read_note(world: &mut World, r: &mut NetReader) -> Result<MapNote, RpcError> {
    let label = world.get_resource_or_insert_with(PlayerNotes::default).take_label();
    let mut note: MapNote = r.game_proto(Limits::rpc())?;
    note.label = note.label.or(label);
    Ok(note)
}

/// port: BasePlayer.Server_RemovePointOfInterest
#[crate::probe::hit]
pub fn remove_point_of_interest(world: &mut World, e: Entity, args: &[u8]) -> Result<(), RpcError> {
    let Some(id) = userid(world, e) else { return Ok(()) };
    let index = NetReader::new(args).i32()?;
    let Ok(i) = usize::try_from(index) else { return Ok(()) };
    if i < points_of_interest(world, id).len() {
        let mut notes = world.get_resource_or_insert_with(PlayerNotes::default);
        notes.points_mut(id).remove(i);
        notes.give_back(1);
        changed(world, e);
    }
    Ok(())
}

/// What the three handlers end with: `SendMarkersToClient`, `TeamUpdate`.
fn changed(world: &mut World, e: Entity) {
    send_markers_to_client(world, e);
    crate::teams::update::team_update(world, e, false);
}

/// port: BasePlayer.SendMarkersToClient — the death note, then the points of interest.
#[crate::probe::hit]
pub fn send_markers_to_client(world: &mut World, e: Entity) {
    let (Some(conn), Some(net), Some(id)) = (
        world.get::<Player>(e).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
        userid(world, e),
    ) else {
        return;
    };
    let notes = death_note(world, e).into_iter().chain(points_of_interest(world, id).iter().cloned()).collect();
    match (MapNoteList { notes }).to_bytes() {
        Ok(args) => rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, net, rpc::CLIENT_RECEIVE_MARKERS, args),
        Err(err) => tracing::error!("encoding MapNoteList: {err}"),
    }
}

/// port: BasePlayer.FindUnusedNumberName — the first of 1..`max_to_check` no marker is named; `None` is -1.
#[crate::probe::hit]
pub fn find_unused_number_name(points: &[MapNote], max_to_check: i32) -> Option<i32> {
    (1..max_to_check).find(|i| !points.iter().any(|p| p.label.as_deref() == Some(i.to_string().as_str())))
}

/// port: BasePlayer.FindUnusedPointOfInterestColour — 6 when all six are taken.
#[crate::probe::hit]
pub fn find_unused_point_of_interest_colour(points: &[MapNote]) -> i32 {
    let mut colour = 0;
    for _ in 0..6 {
        if points.iter().any(|p| p.colour_index == colour) {
            colour += 1;
        }
    }
    colour
}

/// port: BasePlayer.ValidateMapNote — `Truncate(10).ToUpperInvariant()`, both by UTF-16 unit.
#[crate::probe::hit]
pub fn validate_map_note(note: &mut MapNote) {
    let Some(label) = &note.label else { return };
    let cut = String::from_utf16_lossy(&label.encode_utf16().take(MAX_LABEL).collect::<Vec<_>>());
    note.label = Some(cut.chars().map(to_upper_invariant).collect());
}

/// `char.ToUpperInvariant`: one unit to one unit, so multi-char mappings (ß) and the
/// supplementary planes stay, as does the dotless ı.
fn to_upper_invariant(c: char) -> char {
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) if u.len_utf16() == 1 && c.len_utf16() == 1 && c != 'ı' => u,
        _ => c,
    }
}
