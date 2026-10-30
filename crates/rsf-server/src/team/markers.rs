//! A player's map notes (`PlayerState.pointsOfInterest`, `deathMarker`, `pings`): the marker and
//! ping RPCs, the death marker, ping expiry (`TickPings`), and what the team sees of them (the
//! leader's notes, the other members' pings in `TeamUpdate`). Kept per user for the server's run
//! (vanilla's PlayerState database is not ported).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_proto::generated::protobuf::{MapNote, MapNoteList};
use rsf_proto::{Limits, Message};

use super::update::team_update;
use crate::entity::player::{Player, life};
use crate::entity::rpc_server::ids::SERVER_REQUEST_MARKERS;
use crate::entity::rpc_server::{RpcError, calls_per_second};
use crate::entity::Transform;
use crate::notify::rpc_to_player;
use crate::sim::SimTime;

pub const SERVER_ADD_MARKER: u32 = 3_047_177_092;
pub const SERVER_UPDATE_MARKER: u32 = 1_180_369_886;
pub const SERVER_REMOVE_POINT_OF_INTEREST: u32 = 31_713_840;
pub const SERVER_CLEAR_MAP_MARKERS: u32 = 706_157_120;
pub const SERVER_CLEAR_POINTS_OF_INTEREST: u32 = 310_453_544;
pub const SERVER_ADD_PING: u32 = 3_618_659_425;
pub const SERVER_REMOVE_PING: u32 = 1_032_755_717;

/// `BasePlayer.PingStyle` (icon, colour) per `PingType` 0..=6.
const PING_STYLES: [(i32, i32); 7] = [(4, 3), (0, 2), (1, 1), (11, 0), (10, 4), (9, 5), (12, 5)];

#[derive(Debug, Clone, Default)]
struct Notes {
    points: Vec<MapNote>,
    pings: Vec<MapNote>,
    death: Option<MapNote>,
    /// `lastTick` (TickPings), sim seconds.
    last_tick: f32,
}

#[derive(Resource, Debug, Default)]
pub struct MapNotes(HashMap<u64, Notes>);

fn userid(world: &World, e: Entity) -> u64 {
    world.get::<Player>(e).map_or(0, |p| p.userid)
}

fn notes(world: &mut World, userid: u64) -> &mut Notes {
    world.get_resource_or_insert_with(MapNotes::default).into_inner().0.entry(userid).or_default()
}

/// The user's pings (`State.pings`).
pub fn pings_of(world: &World, userid: u64) -> Vec<MapNote> {
    world.get_resource::<MapNotes>().and_then(|m| m.0.get(&userid)).map(|n| n.pings.clone()).unwrap_or_default()
}

/// The user's points of interest (`State.pointsOfInterest`).
pub fn points_of(world: &World, userid: u64) -> Vec<MapNote> {
    world.get_resource::<MapNotes>().and_then(|m| m.0.get(&userid)).map(|n| n.points.clone()).unwrap_or_default()
}

fn convar_int(world: &World, name: &str, def: i32) -> i32 {
    world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get(name)?.parse().ok()).unwrap_or(def)
}

/// port: BasePlayer.Server_LogDeathMarker (OnDied) — the death note moved here and sent.
pub fn log_death_marker(world: &mut World, e: Entity) {
    let pos = world.get::<Transform>(e).map(|t| t.position.proto()).unwrap_or_default();
    let u = userid(world, e);
    let note = notes(world, u).death.get_or_insert_with(MapNote::default);
    note.world_position = pos;
    let note = note.clone();
    send(world, e, "Client_AddNewDeathMarker", &note);
}

fn send<M: Message>(world: &mut World, e: Entity, rpc: &str, msg: &M) {
    match msg.to_bytes() {
        Ok(args) => rpc_to_player(world, e, e, rpc, args),
        Err(err) => tracing::error!("encoding {rpc}: {err}"),
    }
}

/// port: BasePlayer.SendMarkersToClient — the death note first, then the points of interest.
pub fn send_markers_to_client(world: &mut World, e: Entity) {
    let u = userid(world, e);
    let n = notes(world, u);
    let list = MapNoteList { notes: n.death.iter().chain(&n.points).cloned().collect() };
    send(world, e, "Client_ReceiveMarkers", &list);
}

fn send_pings_to_client(world: &mut World, e: Entity) {
    let u = userid(world, e);
    let list = MapNoteList { notes: notes(world, u).pings.clone() };
    send(world, e, "Client_ReceivePings", &list);
}

/// port: BasePlayer.ValidateMapNote — the label cut to 10 chars, upper case.
fn validate(n: &mut MapNote) {
    if let Some(l) = n.label.as_mut() {
        *l = l.chars().take(10).collect::<String>().to_uppercase();
    }
}

/// The marker and ping RPCs on the player's own entity; `false` when not one of them.
pub fn on_player_rpc(world: &mut World, e: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let limit = match msg.name_id {
        SERVER_ADD_MARKER | SERVER_CLEAR_POINTS_OF_INTEREST => 8,
        SERVER_REMOVE_POINT_OF_INTEREST => 10,
        SERVER_UPDATE_MARKER | SERVER_REQUEST_MARKERS | SERVER_CLEAR_MAP_MARKERS => 1,
        SERVER_ADD_PING | SERVER_REMOVE_PING => 3,
        _ => return Ok(false),
    };
    if !calls_per_second(world, e, msg.name_id, limit) {
        return Ok(true);
    }
    let r = NetReader::new(&msg.args);
    let res = match msg.name_id {
        SERVER_ADD_MARKER => add_marker(world, e, r),
        SERVER_UPDATE_MARKER => update_marker(world, e, r),
        SERVER_REMOVE_POINT_OF_INTEREST => remove_point(world, e, r),
        SERVER_REQUEST_MARKERS => Ok(send_markers_to_client(world, e)),
        SERVER_CLEAR_MAP_MARKERS => Ok(clear_points(world, e, true)),
        SERVER_CLEAR_POINTS_OF_INTEREST => Ok(clear_points(world, e, false)),
        SERVER_ADD_PING => add_ping(world, e, r),
        _ => remove_ping(world, e, r),
    };
    res.map(|()| true).map_err(|_| RpcError::InHandler("MapNote"))
}

/// port: BasePlayer.Server_AddMarker — under `server.maximummapmarkers` (else a toast); an
/// "auto-name" label takes the first free number, colour -1 the first free colour.
fn add_marker(world: &mut World, e: Entity, r: NetReader) -> rsf_net::NetResult<()> {
    let max = convar_int(world, "server.maximummapmarkers", 5);
    let u = userid(world, e);
    if notes(world, u).points.len() as i32 >= max {
        let args = ["3", "map.marker.limited", "Cannot place more than {0} markers.", "False"];
        let mut a: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        a.push(max.to_string());
        crate::entity::rpc::command(world, e, "gametip.showtoast_translated", &a);
        return Ok(());
    }
    let mut note: MapNote = r.proto(Limits::rpc())?;
    let n = notes(world, u);
    if note.label.as_deref() == Some("auto-name")
        && let Some(i) = (1..100).find(|i| !n.points.iter().any(|p| p.label.as_deref() == Some(&i.to_string())))
    {
        note.label = Some(i.to_string());
    }
    validate(&mut note);
    if note.colour_index == -1 {
        let mut c = 0;
        for _ in 0..6 {
            if n.points.iter().any(|p| p.colour_index == c) {
                c += 1;
            }
        }
        note.colour_index = c;
    }
    n.points.push(note);
    send_markers_to_client(world, e);
    team_update(world, e, false);
    Ok(())
}

/// port: BasePlayer.Server_UpdateMarker
fn update_marker(world: &mut World, e: Entity, mut r: NetReader) -> rsf_net::NetResult<()> {
    let i = r.i32()?;
    let u = userid(world, e);
    if i < 0 || notes(world, u).points.len() <= i as usize {
        return Ok(());
    }
    let mut note: MapNote = r.proto(Limits::rpc())?;
    validate(&mut note);
    notes(world, u).points[i as usize] = note;
    send_markers_to_client(world, e);
    team_update(world, e, false);
    Ok(())
}

/// port: BasePlayer.Server_RemovePointOfInterest
fn remove_point(world: &mut World, e: Entity, mut r: NetReader) -> rsf_net::NetResult<()> {
    let i = r.i32()?;
    let u = userid(world, e);
    let n = notes(world, u);
    if i < 0 || n.points.len() <= i as usize {
        return Ok(());
    }
    n.points.remove(i as usize);
    send_markers_to_client(world, e);
    team_update(world, e, false);
    Ok(())
}

/// port: BasePlayer.Server_ClearMapMarkers (the death note too) / Server_ClearPointsOfInterest.
fn clear_points(world: &mut World, e: Entity, death_too: bool) {
    let u = userid(world, e);
    let n = notes(world, u);
    n.points.clear();
    if death_too {
        n.death = None;
    }
    team_update(world, e, false);
}

/// port: BasePlayer.CanPing — alive, not wounded, holding binoculars or a weapon whose mod
/// allows pings (`AllowsPingUsage`: not ported, so never).
fn can_ping(world: &World, e: Entity) -> bool {
    let Some(p) = world.get::<Player>(e) else { return false };
    let held = crate::entity::holster::active_held(world, e)
        .and_then(|h| world.get::<crate::entity::Networkable>(h))
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|i| i.is("Binocular"));
    held && p.lifestate == life::ALIVE && !p.has(crate::combat::wounded::WOUNDED)
}

/// port: BasePlayer.Server_AddPing — none on the same icon within √0.75 m; the oldest goes past
/// `server.maximumpings`; lasts `server.pingduration`; a full team update.
fn add_ping(world: &mut World, e: Entity, mut r: NetReader) -> rsf_net::NetResult<()> {
    let max = convar_int(world, "server.maximumpings", 5);
    if max == 0 || !can_ping(world, e) {
        return Ok(());
    }
    let pos = r.vector3()?;
    let kind = r.i32()?.clamp(0, 6) as usize;
    let _via_wheel = r.bool()?;
    let (icon, colour) = PING_STYLES[kind];
    let duration = world
        .get_resource::<crate::conn::convars::ConsoleVars>()
        .and_then(|v| v.get("server.pingduration")?.parse().ok())
        .unwrap_or(10.0);
    let u = userid(world, e);
    let n = notes(world, u);
    let near = |p: &MapNote| {
        let d = [p.world_position.x - pos.x, p.world_position.y - pos.y, p.world_position.z - pos.z];
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 0.75
    };
    if n.pings.iter().any(|p| p.icon == icon && near(p)) {
        return Ok(());
    }
    if n.pings.len() as i32 >= max {
        n.pings.remove(0);
    }
    n.pings.push(MapNote {
        world_position: pos,
        is_ping: true,
        time_remaining: duration,
        total_duration: duration,
        icon,
        colour_index: colour,
        ..Default::default()
    });
    send_pings_to_client(world, e);
    team_update(world, e, true);
    Ok(())
}

/// port: BasePlayer.Server_RemovePing
fn remove_ping(world: &mut World, e: Entity, mut r: NetReader) -> rsf_net::NetResult<()> {
    let i = r.i32()?;
    let u = userid(world, e);
    let n = notes(world, u);
    if i < 0 || i as usize >= n.pings.len() {
        return Ok(());
    }
    n.pings.remove(i as usize);
    send_pings_to_client(world, e);
    team_update(world, e, true);
    Ok(())
}

/// port: BasePlayer.TickPings (every 0.5 s of a connected player's update) — expired pings go,
/// then the pings and a full team update.
pub fn tick_pings(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    for e in crate::entity::network::subscribers_in_order(world) {
        let u = userid(world, e);
        let n = notes(world, u);
        let dt = now - n.last_tick;
        if dt < 0.5 || n.pings.is_empty() {
            n.last_tick = if n.pings.is_empty() { now } else { n.last_tick };
            continue;
        }
        n.last_tick = now;
        n.pings.iter_mut().for_each(|p| p.time_remaining -= dt);
        let before = n.pings.len();
        n.pings.retain(|p| p.time_remaining > 0.0);
        if n.pings.len() != before {
            send_pings_to_client(world, e);
            team_update(world, e, true);
        }
    }
}
