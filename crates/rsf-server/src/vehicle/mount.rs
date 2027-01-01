//! Mounting (`BaseMountable`, `BaseVehicle`'s seat choice); dismounting is `super::dismount`,
//! dismount points `super::dismount_pos`. In a replay the recording decides mounts and their
//! anchor positions (`super::pins::outcome`); unpinned, the prefab's mount anchor is used.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseMountable as ProtoMountable, Entity as ProtoEntity};

use super::pins::{Outcome, outcome};
use crate::base::flags::{self, BUSY, IN_USE, RESERVED11, RESERVED17};
use crate::entity::antihack::AntiHack;
use crate::entity::network::{send_network_update_immediate, try_schedule_group_update};
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::{NetworkDirty, Networkable, PositionDirty, Transform, colliders, tick_history};
use crate::math::Vec3;
use crate::sim::SimTime;

pub use super::mount_anchor::anchor_rotation;
pub use super::mount_sync::{player_sync_cycle, sync};
pub use super::mount_anchor::anchor_position;
pub use super::mount_anchor::ideal_seat;
pub(crate) use super::mount_anchor::seat_frame;

#[path = "mount_vector.rs"]
mod vector;
pub use vector::{restore_rider, seat_on_stand_in};
#[path = "rider_pose.rs"]
pub mod rider_pose;

pub const RPC_WANTS_MOUNT: u32 = 4_014_300_952;
pub const RPC_WANTS_DISMOUNT: u32 = 1_735_799_362;

/// `BasePlayer.mounted`: the seat the player sits on, and where its mount anchor holds it — in
/// the frame of the seat's root (its vehicle, or itself), which may move.
#[derive(Component, Debug, Clone, Copy)]
#[component(on_insert = crate::children::links::on_link::<Mounted>, on_remove = crate::children::links::on_unlink::<Mounted>)]
pub struct Mounted {
    pub seat: Entity,
    pub root: Entity,
    pub local: rsf_physics::Vec3,
}

fn root_frame(world: &World, root: Entity) -> (rsf_physics::Vec3, rsf_physics::Quat) {
    let tf = world.get::<Transform>(root).copied().unwrap_or(Transform { position: Vec3::ZERO, rotation: Vec3::ZERO });
    let r = tf.rotation;
    (tf.position.into(), crate::math::unity::builtins::euler3(r.x, r.y, r.z))
}

impl Mounted {
    fn new(world: &World, seat: Entity, anchor: Vec3) -> Self {
        // A module's transform is car-local: a car seat's frame is the car's.
        let root = super::engine::car::car_of(world, seat).unwrap_or(seat);
        let (p, q) = root_frame(world, root);
        let a: rsf_physics::Vec3 = anchor.into();
        Self { seat, root, local: q.rotate_inv(a - p) }
    }

    /// The anchor's world position now.
    pub fn anchor(&self, world: &World) -> Vec3 {
        let (p, q) = root_frame(world, self.root);
        (p + q.rotate(self.local)).into()
    }
}

/// `seat` got another root with its rider on it: held in the new one's frame.
pub(crate) fn reroot_rider(world: &mut World, seat: Entity) {
    let Some(player) = mounted_on(world, seat) else { return };
    let held = Mounted::new(world, seat, anchor_position(world, seat).into());
    if let Some(mut m) = world.get_mut::<Mounted>(player) {
        *m = held;
    }
}

/// `BaseMountable._mounted`: the player on this seat.
#[derive(Component, Debug, Clone, Copy)]
pub struct Rider(pub Entity);

pub(crate) fn is_mountable(world: &World, e: Entity) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is("BaseMountable"))
}

/// `GetMounted()` by class.
pub fn get_mounted(world: &mut World, seat: Entity) -> Option<Entity> {
    if super::prefab(world, seat).is_some_and(|i| i.is("Ballista")) { ballista_get_mounted(world, seat) } else { mountable_get_mounted(world, seat) }
}

/// port: BaseMountable.GetMounted — `_mounted` on the server.
#[crate::probe::hit]
fn mountable_get_mounted(world: &World, seat: Entity) -> Option<Entity> {
    mounted_on(world, seat)
}

/// port: Ballista.GetMounted — `GetDriver()`.
#[crate::probe::hit]
fn ballista_get_mounted(world: &mut World, ballista: Entity) -> Option<Entity> {
    // Gotcha: without mount points GetDriver asks GetMounted again (vanilla overflows the stack);
    // every truth Ballista has one, only a test fixture's lacks it.
    if !super::base_vehicle::has_mount_points(world, ballista) {
        return None;
    }
    super::base_vehicle::get_driver(world, ballista)
}

/// `_mounted`: the player on `seat` (vanilla's field reads; `get_mounted` is the virtual).
pub fn mounted_on(world: &World, seat: Entity) -> Option<Entity> {
    let p = world.get::<Rider>(seat)?.0;
    world.get::<Mounted>(p).is_some_and(|m| m.seat == seat).then_some(p)
}

/// The seat a rider is parented to (`!ShouldRepositionPerFrame()`: MountPlayer's SetParent).
/// Ours keeps riders unparented (`Mounted`); this is vanilla's `parentEntity` for them.
pub fn parent_seat(world: &World, player: Entity) -> Option<Entity> {
    let seat = world.get::<Mounted>(player)?.seat;
    let ai_only = super::prefab(world, seat)?.fields.vehicle.as_ref()?.mount_parent?;
    (!ai_only || crate::npc::is(world, player)).then_some(seat)
}

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> Result<bool, RpcError> {
    if !matches!(name, RPC_WANTS_MOUNT | RPC_WANTS_DISMOUNT) || !is_mountable(world, target) {
        return Ok(false);
    }
    if name == RPC_WANTS_MOUNT {
        let res = rpc_wants_mount(world, player, target);
        super::pins::seat_change_handled(world, player);
        res?;
    } else {
        super::dismount::rpc_wants_dismount(world, player, target);
    }
    Ok(true)
}

fn rpc_wants_mount(world: &mut World, player: Entity, target: Entity) -> Result<(), RpcError> {
    if !crate::rpc_surface::guards::test(world, player, target, RPC_WANTS_MOUNT, crate::rpc_surface::Guard::IsVisible(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: IsVisible(3)");
        return Ok(());
    }
    wants_mount(world, player, target)
}

/// port: BaseMountable.WantsMount — a vehicle's mount point that isn't `DirectlyMountable` defers to its
/// vehicle (`BaseVehicle.AttemptMount`: the ideal free seat).
#[crate::probe::hit]
pub(crate) fn wants_mount(world: &mut World, player: Entity, target: Entity) -> Result<(), RpcError> {
    if !crate::base::door::can_interact(world, player, false) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: CanInteract");
        return Ok(());
    }
    if super::dpv::refuses_mount(world, player, target) {
        return Ok(());
    }
    let deferred = if super::mountable_port::directly_mountable(world, target) {
        None
    } else {
        super::base_vehicle::vehicle_parent(world, target).filter(|&v| super::dismount_pos::is_vehicle_mount_point(world, v, target))
    };
    // a car module isn't `DirectlyMountable`, but its own `AttemptMount` is still BaseVehicle's
    let vehicle = deferred.or_else(|| super::vehicle_of(world, target).filter(|&v| v == target));
    match vehicle {
        Some(v) if !super::engine::car::seats(world, v).is_empty() => vehicle_attempt_mount(world, player, v),
        _ => attempt_mount(world, player, target),
    }
}

/// BaseVehicle.AttemptMount: the ideal free seat of a vehicle with seats.
pub(crate) fn vehicle_attempt_mount(world: &mut World, player: Entity, v: Entity) -> Result<(), RpcError> {
    if crate::deployable::ctx::is(world, v, "RidableHorse") {
        return super::horse_mount::attempt_mount(world, player, v, true);
    }
    if !super::engine::train::can_mount(world, v, player) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: not on the train's platform");
        return Ok(());
    }
    // `GetMounted() != null`
    if get_mounted(world, v).is_some() {
        return Ok(());
    }
    if !super::base_vehicle::owner::mount_eligable(world, v, player) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: MountEligable");
        return Ok(());
    }
    // port: Catapult.AttemptMount — refused while loaded (`Unused23`).
    if super::catapult::is_catapult(world, v) && flags::has(world, v, flags::UNUSED23) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: catapult loaded");
        return Ok(());
    }
    if super::snowmobile::refuses(world, v, player) {
        return Ok(());
    }
    let chosen = match super::snowmobile::seat(world, v, player) {
        Some(s) => s,
        None => ideal_seat(world, v, player),
    };
    let Some(seat) = chosen else {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: no free seat");
        return Ok(());
    };
    attempt_mount(world, player, seat)
}

/// port: BaseMountable.AttemptMount — and a gun's `BallistaGun.AttemptMount` ground and seat-clip checks.
/// Under a pin the seat's clipping, the worn clothes and `mount_checks` only log.
#[crate::probe::hit]
pub(crate) fn attempt_mount(world: &mut World, player: Entity, seat: Entity) -> Result<(), RpcError> {
    attempt_mount_with(world, player, seat, true)
}

/// [`attempt_mount`] with vanilla's `doMountChecks`.
pub(super) fn attempt_mount_with(world: &mut World, player: Entity, seat: Entity, do_mount_checks: bool) -> Result<(), RpcError> {
    if !super::waterwheel::attempt_mount(world, player, seat) {
        return Ok(());
    }
    if crate::deployable::steering_wheel::is_wheel(world, seat) {
        return crate::deployable::steering_wheel::attempt_mount(world, seat, player, do_mount_checks);
    }
    base_attempt_mount(world, player, seat, do_mount_checks)
}

/// `BaseMountable.AttemptMount` itself, past the overrides.
pub(crate) fn base_attempt_mount(world: &mut World, player: Entity, seat: Entity, do_mount_checks: bool) -> Result<(), RpcError> {
    if !crate::deployable::electric::computer::can_see_mount_anchor(world, player, seat) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: CanPlayerSeeMountAnchor");
        return Ok(());
    }
    if mounted_on(world, seat).is_some() || world.get::<Player>(player).is_none() {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: seat taken");
        return Ok(());
    }
    let (userid, ok) = world.get::<Player>(player).map_or((0, false), |p| {
        (p.userid, p.lifestate == crate::entity::player::life::ALIVE && !p.has(crate::combat::wounded::WOUNDED))
    });
    if !ok {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: dead or wounded");
        return Ok(());
    }
    let pinned = outcome(world, userid, true);
    // A gun's ground and seat-clip checks are ported: they run (and decide) under a pin too.
    if !super::ballista::can_attempt_mount(world, seat) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: BallistaGun.HasGround / IsSeatClipping");
        return Ok(());
    }
    let unpinned = matches!(pinned, Outcome::Unpinned);
    let gun = world.get::<super::ballista::Gun>(seat).is_some();
    // vanilla's IsSeatClipping comes before every check a Reject pin stands for
    if !gun && super::clipping::seat_clip_throws(world, seat, seat) {
        return Err(RpcError::InHandler("RPC_WantsMount"));
    }
    if !gun && super::clipping::is_seat_clipping(world, seat, seat) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: IsSeatClipping (pinned: {})", !unpinned);
        if unpinned {
            return Ok(());
        }
    }
    // Unpinned they decide; a replay logs where ours refuses a mount vanilla made.
    let refused = if super::mountable_port::clothing_blocks_mounting(world, seat, player) {
        Some("ClothingBlocksMounting")
    } else if do_mount_checks {
        super::mount_checks::refusal(world, player, seat)
    } else {
        None
    };
    if let Some(check) = refused.filter(|_| !matches!(pinned, Outcome::Reject)) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: {check} (pinned: {})", !unpinned);
        if unpinned {
            return Ok(());
        }
    }
    let pos = match pinned {
        Outcome::Reject => {
            tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: not mounted in the recording [user {userid}]");
            return Ok(());
        }
        Outcome::Accept { pos, parent_prefab, .. } => super::pins::pinned_world_position(world, seat, pos, parent_prefab),
        Outcome::Unpinned => anchor_position(world, seat).into(),
    };
    mount_player(world, player, seat, pos);
    if let Some(v) = super::base_vehicle::vehicle_parent(world, seat).filter(|&v| super::base_vehicle::player_is_mounted(world, v, player)) {
        crate::deployable::games::arcade::player_mounted(world, v, player);
    }
    Ok(())
}

/// port: BaseMountable.MountPlayer — `RepositionPerFrame`: the player moves to the anchor, an
/// immediate update, then the seat's and its vehicle's mount flags. Harmony patches run around it
/// (`plugins::route_entity`).
#[crate::probe::hit]
pub fn mount_player(world: &mut World, player: Entity, seat: Entity, anchor: Vec3) {
    crate::plugins::route_entity::mount_player(world, seat, player, |w| mount_player_unrouted(w, player, seat, anchor));
}

/// [`mount_player`] without Harmony routing.
pub(crate) fn mount_player_unrouted(world: &mut World, player: Entity, seat: Entity, anchor: Vec3) {
    if crate::plugins::action_hooks::can_mount(world, player, seat) {
        return;
    }
    ensure_dismounted(world, player);
    if !super::mountable_port::should_reposition_per_frame(world, seat) {
        crate::parent::drop_for_mount(world, player);
    }
    let m = Mounted::new(world, seat, anchor);
    // the rider's rotation is its seat's from here on (`rider_pose::local_rotation`)
    world.entity_mut(player).insert(m).remove::<crate::entity::bounds::StoredRotation>();
    crate::entity::colliders::refresh_player_collider(world, player);
    world.entity_mut(seat).insert(Rider(player));
    rider_pose::send_parented(world, player);
    let at = rider_pose::seated_position(world, player, anchor);
    // TODO(exact): a human rider of a `Parent` seat still takes MovePosition's tick here
    if npt_rider(world, player) && !super::mountable_port::should_reposition_per_frame(world, seat) {
        place(world, player, at, false);
    } else {
        move_position(world, player, at);
    }
    rider_pose::face_anchor(world, player, seat);
    crate::entity::player_eyes::on_mounted(world, player);
    send_network_update_immediate(world, player);
    update_mount_flags(world, seat);
    super::ballista::on_mounted(world, seat);
    super::engine::on_player_mounted(world, seat);
    super::parachute::player_mounted(world, seat);
    super::ragdoll::on_player_mounted(world, seat);
    super::vine::ride::on_player_mounted(world, seat);
    crate::deployable::electric::computer::on_player_mounted(world, seat);
    crate::notify::gesture_rules::on_mounted(world, player, seat);
    crate::plugins::action_hooks::mounted(world, seat, player);
    world.entity_mut(seat).insert(NetworkDirty);
}

/// port: BasePlayer.EnsureDismounted — at the dismount point vanilla used when a replay pins it
/// (`GetDismountPosition` skips points under terrain: a vine's first one, s32 hunt-10).
#[crate::probe::hit]
pub fn ensure_dismounted(world: &mut World, player: Entity) {
    if let Some(m) = world.get::<Mounted>(player).copied() {
        let res = super::dismount::pinned_point(world, player, m.seat);
        super::dismount::dismount_player(world, player, m.seat, res);
    }
}

/// port: BasePlayer.MovePosition — the AntiHack tick path restarts there (`TickCache.Reset`);
/// its `NetworkPositionTick` sends on a change and six calls after (`entity::position_tick`).
/// TODO(exact): its `ForceUpdateTriggers`; only `dismount_player` does it, after the call.
#[crate::probe::hit]
pub(crate) fn move_position(world: &mut World, player: Entity, to: Vec3) {
    place(world, player, to, true);
}

/// An NPC rider whose `NetworkPositionTick` is lockstep's handler invoke: its `TransformChanged`
/// schedules the group update on the handler (`position_net`), not the free clock.
fn npt_rider(world: &World, player: Entity) -> bool {
    crate::entity::invoke_handler::is_invoking(world, player, crate::npc::poses::NPT)
}

/// [`move_position`]; `sent` false: no position update (a `Parent` seat's rider: its local pose
/// stays the seat origin; an [`npt_rider`]'s moved transform is its own tick's `hasChanged`).
pub(super) fn place(world: &mut World, player: Entity, to: Vec3, sent: bool) {
    let now = world.resource::<SimTime>().seconds();
    let ticked = crate::parent::moved_to(world, player, to.into());
    if let Some(mut ah) = world.get_mut::<AntiHack>(player) {
        ah.state.teleport(ticked);
    }
    let Some(mut tf) = world.get_mut::<Transform>(player) else { return };
    tf.position = to;
    let npt = npt_rider(world, player);
    if !sent {
        if !npt {
            try_schedule_group_update(&mut world.entity_mut(player), now);
        }
    } else if crate::entity::position_tick::tick(world, player) {
        world.entity_mut(player).insert(PositionDirty);
        if npt {
            crate::entity::position_net::try_schedule_update_network_group(world, player);
        } else {
            try_schedule_group_update(&mut world.entity_mut(player), now);
        }
    }
    tick_history::record(world, player);
    colliders::move_colliders(world, player);
    // gotcha: a seated NPC enters its new grid cell in its own tick, not as its seat moves
    if sent || !npt {
        crate::entity::player_grid::move_player(world, player);
    }
}

/// port: BaseMountable.UpdateMountFlags — the seat's `Busy`, then its vehicle's (a car's, not its
/// module's).
#[crate::probe::hit]
pub(super) fn update_mount_flags(world: &mut World, seat: Entity) {
    let busy = mounted_on(world, seat).is_some();
    flags::set(world, seat, BUSY, busy);
    if !super::dismount_pos::ignores_vehicle_parent(world, seat)
        && let Some(v) = super::engine::car::car_of(world, seat).filter(|&v| v != seat)
    {
        vehicle_update_mount_flags(world, v);
    }
    crate::deployable::steering_wheel::rider_changed(world, seat);
}

/// port: BaseVehicle.UpdateMountFlags — `InUse`, `Reserved11` (full), `Reserved17` (a driver).
#[crate::probe::hit]
pub(super) fn vehicle_update_mount_flags(world: &mut World, v: Entity) {
    let seats = super::engine::car::seats(world, v);
    let n = seats.iter().filter(|&&s| mounted_on(world, s).is_some()).count();
    let driver = super::engine::car::has_driver(world, v);
    flags::set(world, v, IN_USE, n > 0);
    let max = super::engine::horse::max_mounted(world, v);
    flags::set(world, v, RESERVED11, max.map_or(n > 0 && n == seats.len(), |m| n == m));
    flags::set(world, v, RESERVED17, driver);
}

/// `BasePlayer.Save`'s mount on disk: the seat if it has `enableSaving`, which `BaseVehicle.SpawnMountPoint`
/// sets to its vehicle's whatever the seat's prefab says (a bike's is off).
fn saved_mount(world: &World, seat: Entity) -> Option<Entity> {
    let owner = super::base_vehicle::vehicle_parent(world, seat).unwrap_or(seat);
    crate::persist::held_saving::saves(world, owner).then_some(seat)
}

/// The mount parts of `Save`: a mounted player's `mounted`, a seat's `baseMountable.mounted` (network only).
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let (Some(m), Some(bp)) = (world.get::<Mounted>(e), msg.base_player.as_mut()) {
        let named = if info.for_disk { saved_mount(world, m.seat) } else { Some(m.seat) };
        bp.mounted = NetworkableId(named.and_then(|s| world.get::<Networkable>(s)).map_or(0, |n| n.id.0));
        return;
    }
    let rider = mounted_on(world, e).and_then(|p| world.get::<Networkable>(p));
    if let (false, Some(n)) = (info.for_disk, rider) {
        msg.base_mountable = Some(Box::new(ProtoMountable { mounted: NetworkableId(n.id.0) }));
    }
}
