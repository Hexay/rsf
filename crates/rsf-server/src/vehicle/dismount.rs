//! Dismounting (`BaseMountable.DismountPlayer`): on request, and when the seat is destroyed.

use bevy_ecs::prelude::*;

use super::mount::{Mounted, Rider, mounted_on, move_position, seat_frame, seat_position, update_mount_flags};
use super::pins::{Outcome, outcome};
use crate::entity::antihack::FORCE_POSITION_TO;
use crate::entity::network::send_network_update_immediate;
use crate::entity::player::Player;
use crate::entity::rpc::{client_rpc, rpc_to_group, vector_arg};
use crate::entity::{NetworkDirty, Networkable};
use crate::math::Vec3;
use crate::net::Outbox;
use crate::truth::StringPool;

/// port: BaseMountable.RPC_WantsDismount + AttemptDismount — `HasValidDismountPosition` is the
/// recording's call.
pub(super) fn rpc_wants_dismount(world: &mut World, player: Entity, seat: Entity) {
    if world.get::<Mounted>(player).is_none_or(|m| m.seat != seat) {
        return;
    }
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let res = match outcome(world, userid, false) {
        Outcome::Reject => {
            tracing::debug!(target: "rsf_server::validate", "RPC_WantsDismount: no valid dismount position in the recording");
            return;
        }
        Outcome::Accept { pos, .. } => Some(Vec3::new(pos[0], pos[1], pos[2])),
        Outcome::Unpinned => None,
    };
    dismount_player(world, player, seat, res);
}

/// The dismount point vanilla recorded for this player now; `None` unpinned or unrecorded.
pub(super) fn pinned_point(world: &mut World, player: Entity) -> Option<Vec3> {
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    match outcome(world, userid, false) {
        Outcome::Accept { pos, .. } => Some(Vec3::new(pos[0], pos[1], pos[2])),
        Outcome::Reject | Outcome::Unpinned => None,
    }
}

/// port: BaseMountable.DismountAllPlayers (from `DoServerDestroy`, `OnDied`, a vine's
/// `ProcessMovement`) — the rider is put off at the dismount point vanilla used (unpinned or
/// unrecorded: the default point).
pub fn dismount_all_players(world: &mut World, seat: Entity) {
    let Some(player) = mounted_on(world, seat) else { return };
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let res = match outcome(world, userid, false) {
        Outcome::Accept { dies: true, .. } => return invalid_dismount(world, player, seat),
        Outcome::Accept { pos, .. } => Some(Vec3::new(pos[0], pos[1], pos[2])),
        Outcome::Reject | Outcome::Unpinned => None,
    };
    dismount_player(world, player, seat, res);
}

/// port: BaseMountable.DismountPlayer's invalid-dismount-point branch (`GetDismountPosition`
/// failed or > 10 m, which the recording decided): off the seat where it is, `ForcePositionTo`
/// there, then `Hurt(1000, Suicide, itself)` — "Killing player due to invalid dismount point".
fn invalid_dismount(world: &mut World, player: Entity, seat: Entity) {
    let Some(res) = world.get::<crate::entity::Transform>(player).map(|t| t.position) else { return };
    tracing::debug!(target: "rsf_server::validate", "DismountPlayer: invalid dismount point, killing the player");
    leave_seat(world, player, seat);
    pause_dismount_object(world, player);
    move_position(world, player, res);
    if let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(player).map(|n| n.id),
    ) {
        client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, FORCE_POSITION_TO, vector_arg(res));
    }
    crate::combat::commands::suicide(world, player);
    update_mount_flags(world, seat);
    world.entity_mut(seat).insert(NetworkDirty);
}

fn leave_seat(world: &mut World, player: Entity, seat: Entity) {
    world.entity_mut(player).remove::<Mounted>();
    if let Ok(mut s) = world.get_entity_mut(seat) {
        s.remove::<Rider>();
    }
    super::ballista::on_dismounted(world, seat);
}

/// port: BasePlayer.StartSleeping's `EnsureDismounted` (a disconnect) — off a seat that does not
/// allow sleepers, where vanilla put the player.
pub fn on_start_sleeping(world: &mut World, player: Entity) {
    let Some(seat) = world.get::<Mounted>(player).map(|m| m.seat) else { return };
    let allowed = super::prefab(world, seat).and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|v| v.allow_sleeper_mounting);
    if !allowed {
        dismount_all_players(world, seat);
    }
}

/// port: BaseMountable.GetDismountPosition / BaseVehicle.GetDismountPosition without the
/// validity checks: the vehicle's first dismount point (a vehicle mount point defers to it), else
/// the seat's, else a metre and a half to the seat's side.
fn default_dismount(world: &World, seat: Entity) -> Vec3 {
    let points = |e: Entity| {
        super::prefab(world, e).and_then(|i| i.components.mount.as_ref()).and_then(|m| m.dismounts.first().copied())
    };
    let vehicle = super::vehicle_of(world, seat).filter(|&v| v != seat);
    let hit = vehicle.and_then(|v| Some((v, points(v)?))).or_else(|| Some((seat, points(seat)?)));
    match hit {
        Some((e, local)) => {
            let (p, q) = seat_frame(world, e);
            (p + q.rotate(local)).into()
        }
        None => {
            let s = seat_position(world, seat);
            Vec3::new(s.x + 1.5, s.y, s.z)
        }
    }
}

/// port: DismountPlayer's `TestNoClipping(res, res, overlapVehicleLayer)` →
/// `PauseVehicleNoClipDetection(5)`, then `BasePlayer.DismountObject`'s speed and tick-distance
/// pauses: the client's ticks from before it saw the dismount must not be judged.
fn pause_antihack(world: &mut World, player: Entity, res: Vec3) {
    use crate::entity::antihack::{AntiHack, AntiHackConfig};
    let clipping = world.get_resource::<crate::physics::Physics>().cloned().is_some_and(|phys| {
        let cfg = world.get_resource_or_init::<AntiHackConfig>().0.clone();
        let env = crate::entity::antihack_env::ServerEnv::snapshot(world);
        let p = rsf_physics::Vec3::from(res);
        rsf_antihack::noclip::test_no_clipping_vehicles(&cfg, &phys.game(), &env, p, p).is_some()
    });
    if clipping && let Some(mut ah) = world.get_mut::<AntiHack>(player) {
        ah.state.pause_vehicle_noclip(5.0);
    }
    pause_dismount_object(world, player);
}

/// `BasePlayer.DismountObject`'s speed and tick-distance pauses.
fn pause_dismount_object(world: &mut World, player: Entity) {
    if let Some(mut ah) = world.get_mut::<crate::entity::antihack::AntiHack>(player) {
        ah.state.pause_speedhack(5.0);
        ah.state.pause_tick_distance(5.0);
    }
}

/// port: BaseMountable.DismountPlayer — to the dismount point (unpinned: `default_dismount`),
/// an immediate update, `ForcePositionTo` the owner and `ForceResetRotation` its group, then the
/// mount flags.
pub fn dismount_player(world: &mut World, player: Entity, seat: Entity, res: Option<Vec3>) {
    let res = res.unwrap_or_else(|| default_dismount(world, seat));
    pause_antihack(world, player, res);
    leave_seat(world, player, seat);
    world.entity_mut(player).insert(NetworkDirty);
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.view_angles = Vec3::ZERO;
    }
    move_position(world, player, res);
    send_network_update_immediate(world, player);
    let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(player).map(|n| n.id),
    ) else {
        return;
    };
    client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, FORCE_POSITION_TO, vector_arg(res));
    let reset = world.resource::<StringPool>().get("ForceResetRotation");
    rpc_to_group(world, player, reset, Vec::new());
    update_mount_flags(world, seat);
    world.entity_mut(seat).insert(NetworkDirty);
}
