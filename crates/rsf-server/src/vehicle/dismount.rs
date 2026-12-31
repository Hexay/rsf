//! Dismounting (`BaseMountable.DismountPlayer`): on request, and when the seat is destroyed.

use bevy_ecs::prelude::*;

use super::dismount_pos::{MAX_DISMOUNT_DISTANCE, get_dismount_position, has_valid_dismount_position};
use super::dismount_seat::{refresh_seat, vehicle_dismounted};
use super::mount::{Mounted, Rider, mounted_on, move_position, update_mount_flags};
use super::pins::{Outcome, outcome};
use crate::entity::antihack::FORCE_POSITION_TO;
use crate::entity::network::send_network_update_immediate;
use crate::entity::player::Player;
use crate::entity::rpc::{client_rpc, rpc_to_group, vector_arg};
use crate::entity::{NetworkDirty, Networkable};
use crate::math::Vec3;
use crate::net::Outbox;
use crate::truth::StringPool;

/// port: BaseMountable.RPC_WantsDismount — `HasValidDismountPosition` (ours; a
/// replay takes the recording's verdict and logs where ours differs), then `AttemptDismount`.
#[crate::probe::hit]
pub(super) fn rpc_wants_dismount(world: &mut World, player: Entity, seat: Entity) {
    if world.get::<Mounted>(player).is_none_or(|m| m.seat != seat) {
        return;
    }
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let valid = has_valid_dismount_position(world, seat);
    let res = match outcome(world, userid, false) {
        Outcome::Reject => {
            tracing::debug!(target: "rsf_server::validate", "RPC_WantsDismount: no valid dismount position in the recording (ours: valid {valid})");
            return;
        }
        Outcome::Accept { pos, parent_prefab, .. } => {
            if !valid {
                tracing::debug!(target: "rsf_server::validate", "RPC_WantsDismount: ours has no valid dismount position, vanilla dismounted");
            }
            Some(super::pins::pinned_world_position(world, seat, pos, parent_prefab))
        }
        Outcome::Unpinned if !valid => {
            tracing::debug!(target: "rsf_server::validate", "RPC_WantsDismount: HasValidDismountPosition");
            return;
        }
        Outcome::Unpinned => None,
    };
    attempt_dismount(world, player, seat, res);
}

/// port: BaseMountable.AttemptDismount — not while transferring, both the seat and its vehicle
/// parent allow it, then `DismountPlayer` (the caller checked `player == _mounted`).
#[crate::probe::hit]
pub(super) fn attempt_dismount(world: &mut World, player: Entity, seat: Entity, pinned: Option<Vec3>) -> bool {
    if crate::entity::flags_port::is_transferring(world, seat) {
        return false;
    }
    let parent = crate::children::parent_of(world, seat).filter(|&p| super::prefab(world, p).is_some_and(|i| i.is("BaseVehicle")));
    if !allows_player_dismount(world, seat, player) || parent.is_some_and(|v| !allows_player_dismount(world, v, player)) {
        return false;
    }
    dismount_player(world, player, seat, pinned);
    true
}

/// `AllowPlayerInstigatedDismount` (virtual): BaseRagdoll's is false, a Parachute's for its first 1.5 s.
fn allows_player_dismount(world: &World, e: Entity, player: Entity) -> bool {
    if super::prefab(world, e).is_some_and(|i| i.is("BaseRagdoll")) {
        return false;
    }
    if super::parachute::is(world, e) && super::parachute::mount_time(world, e) < 1.5 {
        return false;
    }
    super::mountable_port::allow_player_instigated_dismount(world, e, player)
}

/// The dismount point vanilla recorded for this player now; `None` unpinned or unrecorded.
pub(super) fn pinned_point(world: &mut World, player: Entity, seat: Entity) -> Option<Vec3> {
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    match outcome(world, userid, false) {
        Outcome::Accept { pos, parent_prefab, .. } => Some(super::pins::pinned_world_position(world, seat, pos, parent_prefab)),
        Outcome::Reject | Outcome::Unpinned => None,
    }
}

/// port: BaseMountable.DismountAllPlayers (from `DoServerDestroy`, `OnDied`, a vine's
/// `ProcessMovement`) — `DismountPlayer` (a replay compares with the point vanilla used); a
/// boat's `OnDismountAll` first (BaseVehicle's override).
#[crate::probe::hit]
pub fn dismount_all_players(world: &mut World, seat: Entity) {
    crate::spawn_group::boat_ai::kill_all_remaining_scientists(world, seat);
    let Some(player) = mounted_on(world, seat) else { return };
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let res = match outcome(world, userid, false) {
        Outcome::Accept { dies: true, .. } => return invalid_dismount(world, player, seat),
        Outcome::Accept { pos, parent_prefab, .. } => Some(super::pins::pinned_world_position(world, seat, pos, parent_prefab)),
        Outcome::Reject | Outcome::Unpinned => None,
    };
    dismount_player(world, player, seat, res);
}

/// port: BaseMountable.DismountPlayer's invalid-dismount-point branch (`GetDismountPosition`
/// failed or > 10 m, which the recording decided): off the seat where it is, `ForcePositionTo`
/// there, then `Hurt(1000, Suicide, itself)` — "Killing player due to invalid dismount point".
#[crate::probe::hit]
fn invalid_dismount(world: &mut World, player: Entity, seat: Entity) {
    let Some(res) = world.get::<crate::entity::Transform>(player).map(|t| t.position) else { return };
    let why = super::dismount_pos::explain(world, seat);
    // Validate text is a regress cause key: keep it stable, put the per-point detail aside.
    tracing::debug!(target: "rsf_server::validate", "DismountPlayer: invalid dismount point, killing the player");
    tracing::debug!(target: "rsf_server::dismount", "invalid dismount points — {why}");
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
    vehicle_dismounted(world, player, seat);
    refresh_seat(world, seat);
}

fn leave_seat(world: &mut World, player: Entity, seat: Entity) {
    if super::base_vehicle::vehicle_parent(world, seat).is_some() {
        super::base_vehicle::pre_player_dismount();
    }
    crate::deployable::games::card_rpc::pre_player_dismount(world, seat, player);
    super::engine::attack::pre_player_dismount(world, player, seat);
    world.entity_mut(player).remove::<Mounted>();
    crate::entity::colliders::refresh_player_collider(world, player);
    if let Ok(mut s) = world.get_entity_mut(seat) {
        s.remove::<Rider>();
    }
    super::ballista::on_dismounted(world, seat);
    if let Some(v) = super::base_vehicle::vehicle_parent(world, seat) {
        super::base_vehicle::player_dismounted(world, v, player);
    }
    super::engine::player_dismounted(world, seat);
    super::update::horse_dismounted(world, seat);
    super::horse_hitch::player_dismounted(world, seat);
    super::waterwheel::on_player_dismounted(world, seat);
    super::vine::ride::on_player_dismounted(world, seat, player);
    crate::deployable::electric::computer::on_player_dismounted(world, seat, player);
}

/// port: BasePlayer.StartSleeping's `EnsureDismounted` (a disconnect) — off a seat that does not
/// allow sleepers, where vanilla put the player.
#[crate::probe::hit]
pub fn on_start_sleeping(world: &mut World, player: Entity) {
    let Some(seat) = world.get::<Mounted>(player).map(|m| m.seat) else { return };
    let allowed = super::prefab(world, seat).and_then(|i| i.fields.vehicle.as_ref()).is_some_and(|v| v.allow_sleeper_mounting);
    if !allowed {
        dismount_all_players(world, seat);
    }
}

/// port: BaseMountable.DismountPlayer(BasePlayer,bool) — its `GetDismountPosition(player, out res) && Distance(res) <= 10`: ours;
/// in a replay, vanilla's recorded point (`pinned`) — see [`resolve`]. `None`: the kill branch.
#[crate::probe::hit]
fn dismount_point(world: &mut World, player: Entity, seat: Entity, pinned: Option<Vec3>) -> Option<Vec3> {
    let ours = get_dismount_position(world, seat, player)
        .filter(|&p| crate::entity::bounds::distance(world, seat, p) <= MAX_DISMOUNT_DISTANCE)
        .map(Vec3::from);
    match pinned {
        Some(v) => Some(resolve(world, seat, ours, v)),
        // Gotcha: a replay with no recorded death here means vanilla found a point ours did not.
        None if ours.is_none() && super::pins::replaying(world) => {
            let why = super::dismount_pos::explain(world, seat);
            tracing::debug!(target: "rsf_server::validate", "DismountPlayer: ours has no valid dismount point, vanilla did not kill — {why}");
            super::dismount_pos::first_point(world, seat).map(Vec3::from)
        }
        None => ours,
    }
}

/// A replayed dismount: ours when it is vanilla's point (within the recording's precision),
/// else logged and vanilla's kept — VEHICLES.md § Dismount points lists the unreproducible cases.
fn resolve(world: &mut World, seat: Entity, ours: Option<Vec3>, vanilla: Vec3) -> Vec3 {
    let off = ours.map(|o| (rsf_physics::Vec3::from(o) - rsf_physics::Vec3::from(vanilla)).length());
    if let (Some(o), Some(d)) = (ours, off) && d <= SAME_POINT {
        return o;
    }
    let why = super::dismount_pos::explain(world, seat);
    tracing::debug!(target: "rsf_server::validate", "DismountPlayer: dismount point ours {ours:?}, vanilla {vanilla:?} — {why}");
    vanilla
}

/// The recorded point's precision: snapshot positions and a vehicle's pinned pose drift by mm.
const SAME_POINT: f32 = 0.05;

/// port: BaseMountable.DismountPlayer(BasePlayer,bool) — [`pause_vehicle_noclip_at`] the point, then
/// `BasePlayer.DismountObject`'s speed and tick-distance pauses: the client's ticks from before it
/// saw the dismount must not be judged.
#[crate::probe::hit]
fn pause_antihack(world: &mut World, player: Entity, res: Vec3) {
    pause_vehicle_noclip_at(world, player, res);
    pause_dismount_object(world, player);
}

/// `TestNoClipping(res, res, overlapVehicleLayer: true)` → `PauseVehicleNoClipDetection(5)`.
pub(crate) fn pause_vehicle_noclip_at(world: &mut World, player: Entity, res: Vec3) {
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
}

/// `BasePlayer.DismountObject`'s speed and tick-distance pauses.
fn pause_dismount_object(world: &mut World, player: Entity) {
    if let Some(mut ah) = world.get_mut::<crate::entity::antihack::AntiHack>(player) {
        ah.state.pause_speedhack(5.0);
        ah.state.pause_tick_distance(5.0);
    }
}

/// `DismountPlayer(lite)`: off the seat where it is (and the seat's flags when it was its rider).
pub(super) fn leave_in_place(world: &mut World, player: Entity, m: Mounted, seat_ok: bool) {
    world.entity_mut(player).remove::<Mounted>();
    crate::entity::colliders::refresh_player_collider(world, player);
    world.entity_mut(player).insert(NetworkDirty);
    if seat_ok {
        world.entity_mut(m.seat).remove::<Rider>();
        if let Some(v) = super::base_vehicle::vehicle_parent(world, m.seat) {
            super::base_vehicle::player_dismounted(world, v, player);
        }
        vehicle_dismounted(world, player, m.seat);
        if world.get_entity(m.seat).is_ok() {
            update_mount_flags(world, m.seat);
            super::ballista::on_dismounted(world, m.seat);
        }
    }
}

/// port: BasePlayer.OnDied's `EnsureDismounted` for an NPC, which is killed right after: lite.
#[crate::probe::hit]
pub fn dismount_dying_npc(world: &mut World, npc: Entity) {
    if let Some(m) = world.get::<Mounted>(npc).copied() {
        super::mount::rider_pose::send_unparented(world, npc);
        let seat_ok = world.get::<Rider>(m.seat).is_some_and(|r| r.0 == npc);
        leave_in_place(world, npc, m, seat_ok);
    }
}

/// port: BaseMountable.DismountPlayer with `lite` (plugins only): off the seat where the player
/// is, no dismount point, move or ForcePositionTo.
#[crate::probe::hit]
pub fn dismount_player_lite(world: &mut World, player: Entity, seat: Entity) {
    if crate::plugins::action_hooks::can_dismount(world, player, seat) {
        return;
    }
    super::mount::rider_pose::send_unparented(world, player);
    leave_seat(world, player, seat);
    pause_dismount_object(world, player);
    world.entity_mut(player).insert(NetworkDirty);
    vehicle_dismounted(world, player, seat);
    refresh_seat(world, seat);
    crate::plugins::action_hooks::dismounted(world, seat, player);
    crate::deployable::games::on_player_dismounted(world, seat, player);
}

/// port: BaseMountable.DismountPlayer — to the dismount point (`dismount_point`; none: killed in
/// place), an immediate update, `ForcePositionTo` the owner and `ForceResetRotation` its group,
/// then the mount flags.
#[crate::probe::hit]
pub fn dismount_player(world: &mut World, player: Entity, seat: Entity, pinned: Option<Vec3>) {
    if crate::plugins::action_hooks::can_dismount(world, player, seat) {
        return;
    }
    super::mount::rider_pose::send_unparented(world, player);
    let Some(res) = dismount_point(world, player, seat, pinned) else {
        invalid_dismount(world, player, seat);
        crate::plugins::action_hooks::dismounted(world, seat, player);
        super::ragdoll::on_player_dismounted(world, seat, player);
        super::zipline::ride::on_player_dismounted(world, seat);
        return crate::deployable::games::on_player_dismounted(world, seat, player);
    };
    pause_antihack(world, player, res);
    leave_seat(world, player, seat);
    world.entity_mut(player).insert(NetworkDirty);
    crate::parent::rotation::reset(world, player);
    crate::entity::player_pins::override_view_angles(world, player, Vec3::ZERO);
    move_position(world, player, res);
    // `MovePosition`'s own, and DismountPlayer's after it
    for _ in 0..2 {
        crate::entity::force_triggers::force_update_triggers(world, player, true, true, true);
    }
    send_network_update_immediate(world, player);
    crate::entity::player_model::send_model_state(world, player, true);
    vehicle_dismounted(world, player, seat);
    if let (Some(conn), Some(id)) = (world.get::<Player>(player).and_then(|p| p.owner), world.get::<Networkable>(player).map(|n| n.id)) {
        if let Some(par) = crate::parent::of(world, player) {
            let to = crate::parent::to_local(world, par.entity, res.into());
            crate::entity::antihack::force_to_parent_offset(world, player, to);
        } else {
            client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, FORCE_POSITION_TO, vector_arg(res));
            let reset = world.resource::<StringPool>().get("ForceResetRotation");
            rpc_to_group(world, player, reset, Vec::new());
        }
    }
    // a bot without a connection still leaves the vehicle's flags right
    refresh_seat(world, seat);
    crate::plugins::action_hooks::dismounted(world, seat, player);
    // vanilla's OnPlayerDismounted runs after ForcePositionTo; these overrides kill the seat
    super::ragdoll::on_player_dismounted(world, seat, player);
    super::zipline::ride::on_player_dismounted(world, seat);
    crate::deployable::games::on_player_dismounted(world, seat, player);
}
