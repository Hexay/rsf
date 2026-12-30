//! A user's pings (`State.pings`): placed and removed by RPC, expired by `TickPings`; the
//! owner hears `Client_ReceivePings`, the team a full `TeamUpdate` (`teamPings`).

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{MapNote, MapNoteList};

use super::death_marker::{PlayerNotes, take_label, userid};
use crate::entity::rpc_server::RpcError;
use crate::entity::{Networkable, player_flags, player_held};
use crate::persist::player_states;
use crate::truth::Prefabs;

/// `ConVar.Server.maximumPings` / `pingDuration`.
// TODO(exact): both are settable convars.
const MAXIMUM_PINGS: usize = 5;
const PING_DURATION: f32 = 10.0;
/// `GetPingStyle`: (icon, colour) by `PingType` (Hostile, GoTo, Dollar, Loot, Node, Gun, Build).
const STYLES: [(i32, i32); 7] = [(4, 3), (0, 2), (1, 1), (11, 0), (10, 4), (9, 5), (12, 5)];

/// `State.pings` of `userid`, in the order they were added.
pub fn pings(world: &World, userid: u64) -> &[MapNote] {
    player_states::cached(world, userid).map_or(&[], |s| &s.pings)
}

fn is(world: &World, e: Entity, class: &str) -> bool {
    let prefab = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id));
    prefab.is_some_and(|p| p.is(class))
}

/// port: ComputerStation.AllowPings — the controlled `IRemoteControllable.CanPing`: a camera or a drone.
#[crate::probe::hit]
fn allow_pings(world: &World, station: Entity) -> bool {
    let controlled = world.get::<crate::deployable::electric::computer::Station>(station).and_then(|s| s.controlling);
    controlled.is_some_and(|e| is(world, e, "CCTV_RC") || is(world, e, "RemoteControlEntity"))
}

/// port: BasePlayer.CanPing — `disregardHeldEntity` false.
// TODO(exact): the active game mode's `allowPings`; no mode runs here.
#[crate::probe::hit]
fn can_ping(world: &mut World, player: Entity) -> bool {
    let held = player_held::get_held_entity(world, player);
    let through = held.is_some_and(|h| is(world, h, "Binocular"))
        || player_flags::get_mounted(world, player).is_some_and(|m| allow_pings(world, m))
        || held.is_some_and(|h| is(world, h, "BaseProjectile") && crate::guns::attachments::allows_ping_usage(world, h));
    through
        && super::health_port::is_alive(world, player)
        && !super::wounded::is_wounded(world, player)
        && !player_flags::is_spectating(world, player)
}

/// port: BasePlayer.Server_AddPing — a ping of the same icon close by refuses it; the oldest makes room.
#[crate::probe::hit]
pub fn add_ping(world: &mut World, player: Entity, read: &mut NetReader) -> Result<(), RpcError> {
    let Some(id) = userid(world, player) else { return Ok(()) };
    if !can_ping(world, player) {
        return Ok(());
    }
    let at = read.vector3()?;
    let kind = read.i32()?.clamp(0, 6);
    let _was_via_wheel = read.bool()?;
    let (icon, colour_index) = STYLES[kind.unsigned_abs() as usize];
    let near = |p: &MapNote| {
        let w = &p.world_position;
        rsf_unity::unity::sqr_magnitude(rsf_physics::Vec3 { x: w.x - at.x, y: w.y - at.y, z: w.z - at.z }) < 0.75
    };
    if pings(world, id).iter().any(|p| p.icon == icon && near(p)) {
        return Ok(());
    }
    let ping = MapNote {
        label: take_label(world),
        world_position: at,
        is_ping: true,
        time_remaining: PING_DURATION,
        total_duration: PING_DURATION,
        icon,
        colour_index,
        ..Default::default()
    };
    player_states::change(world, id, |s| {
        if s.pings.len() >= MAXIMUM_PINGS {
            s.pings.remove(0);
        }
        s.pings.push(ping);
    });
    changed(world, player);
    Ok(())
}

/// port: BasePlayer.Server_RemovePing — an index out of range is ignored.
#[crate::probe::hit]
pub fn remove_ping(world: &mut World, player: Entity, read: &mut NetReader) -> Result<(), RpcError> {
    let Some(id) = userid(world, player) else { return Ok(()) };
    let num = read.i32()?;
    if let Ok(i) = usize::try_from(num)
        && i < pings(world, id).len()
    {
        player_states::change(world, id, |s| s.pings.remove(i));
        changed(world, player);
    }
    Ok(())
}

/// What add, remove and expiry end with: `SendPingsToClient`, a full `TeamUpdate`.
fn changed(world: &mut World, player: Entity) {
    send_pings_to_client(world, player);
    crate::teams::update::team_update(world, player, true);
}

/// port: BasePlayer.SendPingsToClient
#[crate::probe::hit]
pub fn send_pings_to_client(world: &mut World, player: Entity) {
    let Some(id) = userid(world, player) else { return };
    match (MapNoteList { notes: pings(world, id).to_vec() }).to_bytes() {
        Ok(args) => crate::notify::rpc_to_player(world, player, player, "Client_ReceivePings", args),
        Err(e) => tracing::error!("encoding MapNoteList: {e}"),
    }
}

/// `BasePlayer.EndSleeping`'s `TotalPingCount > 0`: the client hears its pings again.
pub fn on_end_sleeping(world: &mut World, player: Entity) {
    if userid(world, player).is_some_and(|id| !pings(world, id).is_empty()) {
        send_pings_to_client(world, player);
    }
}

/// port: BasePlayer.TickPings — every 0.5 s of the player's own `lastTick`.
// TODO(exact): BasePlayer.UpdateResourcePings (tutorial players only; no tutorial runs here).
#[crate::probe::hit]
pub fn tick_pings(world: &mut World, player: Entity) {
    let Some(id) = userid(world, player) else { return };
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let mut notes = world.get_resource_or_insert_with(PlayerNotes::default);
    let last = notes.last_ping_tick.entry(player).or_insert(0.0);
    let since = now - *last;
    if since < 0.5 {
        return;
    }
    *last = now;
    if pings(world, id).is_empty() {
        return;
    }
    let expired = player_states::with(world, id, |s| {
        let count = s.pings.len();
        s.pings.iter_mut().for_each(|p| p.time_remaining -= since);
        s.pings.retain(|p| p.time_remaining > 0.0);
        s.pings.len() < count
    });
    if expired == Some(true) {
        player_states::change(world, id, |_| {});
        changed(world, player);
    }
}
