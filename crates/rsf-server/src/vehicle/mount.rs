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

pub const RPC_WANTS_MOUNT: u32 = 4_014_300_952;
pub const RPC_WANTS_DISMOUNT: u32 = 1_735_799_362;
/// `ModelState.Flag.Mounted`.
const MODEL_MOUNTED: i32 = 0x200;

/// `BasePlayer.mounted`: the seat the player sits on, and where its mount anchor holds it — in
/// the frame of the seat's root (its vehicle, or itself), which may move.
#[derive(Component, Debug, Clone, Copy)]
pub struct Mounted {
    pub seat: Entity,
    pub root: Entity,
    pub local: rsf_physics::Vec3,
}

fn root_frame(world: &World, root: Entity) -> (rsf_physics::Vec3, rsf_physics::Quat) {
    let tf = world.get::<Transform>(root).copied().unwrap_or(Transform { position: Vec3::ZERO, rotation: Vec3::ZERO });
    let r = tf.rotation;
    (tf.position.into(), rsf_physics::math::unity::euler(r.x, r.y, r.z))
}

impl Mounted {
    fn new(world: &World, seat: Entity, anchor: Vec3) -> Self {
        let root = super::vehicle_of(world, seat).unwrap_or(seat);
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

/// `BaseMountable._mounted`: the player on this seat.
#[derive(Component, Debug, Clone, Copy)]
pub struct Rider(pub Entity);

fn is_mountable(world: &World, e: Entity) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is("BaseMountable"))
}

/// `BaseMountable.GetMounted` — the player on `seat`.
pub fn mounted_on(world: &World, seat: Entity) -> Option<Entity> {
    let p = world.get::<Rider>(seat)?.0;
    world.get::<Mounted>(p).is_some_and(|m| m.seat == seat).then_some(p)
}

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> Result<bool, RpcError> {
    if !matches!(name, RPC_WANTS_MOUNT | RPC_WANTS_DISMOUNT) || !is_mountable(world, target) {
        return Ok(false);
    }
    if name == RPC_WANTS_MOUNT {
        if !crate::entity::guards::is_visible(world, target, player, 3.0) {
            tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: IsVisible(3)");            return Ok(true);
        }
        wants_mount(world, player, target);
    } else {
        super::dismount::rpc_wants_dismount(world, player, target);
    }
    Ok(true)
}

/// port: BaseMountable.WantsMount — a vehicle's mount point defers to its vehicle
/// (`BaseVehicle.AttemptMount`: the ideal free seat).
#[crate::probe::hit]
fn wants_mount(world: &mut World, player: Entity, target: Entity) {
    if !crate::base::door::can_interact(world, player, false) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: CanInteract");
        return;
    }
    if super::dpv::refuses_mount(world, player, target) {
        return;
    }
    let seat = match super::vehicle_of(world, target) {
        Some(v) if !super::seats_of(world, v).is_empty() => {
            if mounted_on(world, v).is_some() {
                return;
            }
            let chosen = super::snowmobile::seat(world, v, player).unwrap_or_else(|| ideal_seat(world, v, player));
            match chosen {
                Some(s) => s,
                None => {
                    tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: no free seat");
                    return;
                }
            }
        }
        _ => target,
    };
    attempt_mount(world, player, seat);
}

/// port: BaseVehicle.GetIdealMountPoint — the free seat nearest a metre ahead of the eyes (the
/// seat's position stands in for its mount anchor); a pinned mount names vanilla's seat type.
#[crate::probe::hit]
pub(super) fn ideal_seat(world: &mut World, vehicle: Entity, player: Entity) -> Option<Entity> {
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let p = world.get::<Player>(player)?;
    let (fwd, userid) = (Vec3::forward_from_euler(p.view_angles), p.userid);
    let aim = rsf_physics::v3(eyes.x + fwd.x, eyes.y + fwd.y, eyes.z + fwd.z);
    let want = super::pins::pinned_seat(world, userid);
    let free: Vec<Entity> = super::seats_of(world, vehicle).into_iter().filter(|&s| mounted_on(world, s).is_none()).collect();
    let is_pinned = |s: Entity| world.get::<Networkable>(s).map(|n| n.prefab_id) == want;
    let any_pinned = free.iter().any(|&s| is_pinned(s));
    let replaying = super::pins::replaying(world);
    // `vanilla_d` runs clip checks as vanilla's loop (replay: only for a mount it made, by its seat).
    let (mut best, mut best_d, mut vanilla_d) = (None, f32::INFINITY, f32::INFINITY);
    for s in free {
        let d = (anchor_position(world, s) - aim).length();
        let clip = d <= vanilla_d && (!replaying || want.is_some()) && super::clipping::is_seat_clipping(world, vehicle, s);
        if d <= vanilla_d && !clip {
            vanilla_d = d;
        }
        if d > best_d || (any_pinned && !is_pinned(s)) || (!replaying && clip) {
            continue;
        }
        (best, best_d) = (Some(s), d);
    }
    best
}

/// A seat's world pose: a child's pose is local to its parent.
pub(super) fn seat_frame(world: &World, seat: Entity) -> (rsf_physics::Vec3, rsf_physics::Quat) {
    crate::entity::bounds::world_frame(world, seat)
}

/// port: BaseMountable.GetMountedPosition — the mount anchor (a gun's node chain, else
/// components.json), else the seat.
#[crate::probe::hit]
pub(crate) fn anchor_position(world: &World, seat: Entity) -> rsf_physics::Vec3 {
    if let Some(a) = super::ballista::pose::anchor_position(world, seat) {
        return a;
    }
    let (p, q) = seat_frame(world, seat);
    match super::prefab(world, seat).and_then(|i| i.components.mount.as_ref()?.anchor) {
        Some((a, _)) => p + q.rotate(a),
        None => p,
    }
}

/// `mountAnchor.rotation` (components.json), else the seat's: a `RepositionPerFrame` rider's.
pub fn anchor_rotation(world: &World, seat: Entity) -> rsf_physics::Quat {
    let (_, q) = seat_frame(world, seat);
    match super::prefab(world, seat).and_then(|i| i.components.mount.as_ref()?.anchor) {
        Some((_, r)) => crate::math::unity::mul(q, r),
        None => q,
    }
}

/// port: BaseMountable.AttemptMount — the checks with a subject here (seat taken, dead,
/// `CanMountMountablesNow`, a gun's `BallistaGun.AttemptMount` ground and seat-clip checks);
/// `HasValidDismountPosition`, the seat's clipping and the anchor distance: the pin decides.
#[crate::probe::hit]
pub(crate) fn attempt_mount(world: &mut World, player: Entity, seat: Entity) {
    if !super::waterwheel::attempt_mount(world, player, seat) {
        return;
    }
    if !crate::deployable::electric::computer::can_see_mount_anchor(world, player, seat) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: CanPlayerSeeMountAnchor");
        return;
    }
    if mounted_on(world, seat).is_some() || world.get::<Player>(player).is_none() {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: seat taken");
        return;
    }
    let (userid, ok) = world.get::<Player>(player).map_or((0, false), |p| {
        (p.userid, p.lifestate == crate::entity::player::life::ALIVE && !p.has(crate::combat::wounded::WOUNDED))
    });
    if !ok {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: dead or wounded");
        return;
    }
    let pinned = outcome(world, userid, true);
    // A gun's ground and seat-clip checks are ported: they run (and decide) under a pin too.
    if !super::ballista::can_attempt_mount(world, seat) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: BallistaGun.HasGround / IsSeatClipping");
        return;
    }
    let unpinned = matches!(pinned, Outcome::Unpinned);
    let accepted = !matches!(pinned, Outcome::Reject);
    if accepted && world.get::<super::ballista::Gun>(seat).is_none() && super::clipping::is_seat_clipping(world, seat, seat) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: IsSeatClipping (pinned: {})", !unpinned);
        if unpinned {
            return;
        }
    }
    // Unpinned it decides; a replay logs where ours refuses a mount vanilla made.
    if !super::dismount_pos::has_valid_dismount_position(world, seat) && !matches!(pinned, Outcome::Reject) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: HasValidDismountPosition (pinned: {})", !unpinned);
        if unpinned {
            return;
        }
    }
    let pos = match pinned {
        Outcome::Reject => {
            tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: not mounted in the recording [user {userid}]");
            return;
        }
        Outcome::Accept { pos, parent_prefab, .. } => super::pins::pinned_world_position(world, seat, pos, parent_prefab),
        Outcome::Unpinned => anchor_position(world, seat).into(),
    };
    mount_player(world, player, seat, pos);
}

/// port: BaseMountable.MountPlayer — `RepositionPerFrame`: the player moves to the anchor, an
/// immediate update, then the seat's and its vehicle's mount flags.
#[crate::probe::hit]
pub(super) fn mount_player(world: &mut World, player: Entity, seat: Entity, anchor: Vec3) {
    if crate::plugins::action_hooks::can_mount(world, player, seat) {
        return;
    }
    ensure_dismounted(world, player);
    crate::parent::drop_for_mount(world, player);
    let m = Mounted::new(world, seat, anchor);
    world.entity_mut(player).insert(m);
    crate::entity::colliders::refresh_player_collider(world, player);
    world.entity_mut(seat).insert(Rider(player));
    move_position(world, player, anchor);
    send_network_update_immediate(world, player);
    update_mount_flags(world, seat);
    super::ballista::on_mounted(world, seat);
    super::engine::on_player_mounted(world, seat);
    crate::deployable::electric::computer::on_player_mounted(world, seat);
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

/// port: BasePlayer.MovePosition — the AntiHack tick path restarts there (`TickCache.Reset`).
#[crate::probe::hit]
pub(super) fn move_position(world: &mut World, player: Entity, to: Vec3) {
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut ah) = world.get_mut::<AntiHack>(player) {
        ah.state.teleport(to.into());
    }
    let Some(mut tf) = world.get_mut::<Transform>(player) else { return };
    tf.position = to;
    let mut ent = world.entity_mut(player);
    ent.insert(PositionDirty);
    try_schedule_group_update(&mut ent, now);
    tick_history::record(world, player);
    colliders::move_colliders(world, player);
    crate::entity::player_grid::move_player(world, player);
}

/// port: BaseMountable.UpdateMountFlags + BaseVehicle.UpdateMountFlags — the seat's `Busy`; the
/// vehicle's (a car's, not its module's) `InUse`, `Reserved11` (full), `Reserved17` (a driver).
#[crate::probe::hit]
pub(super) fn update_mount_flags(world: &mut World, seat: Entity) {
    let busy = mounted_on(world, seat).is_some();
    flags::set(world, seat, BUSY, busy);
    let Some(v) = super::engine::car::car_of(world, seat).filter(|&v| v != seat) else { return };
    let seats = super::engine::car::seats(world, v);
    let n = seats.iter().filter(|&&s| mounted_on(world, s).is_some()).count();
    let driver = super::engine::car::has_driver(world, v);
    flags::set(world, v, IN_USE, n > 0);
    let max = super::engine::horse::max_mounted(world, v);
    flags::set(world, v, RESERVED11, max.map_or(n > 0 && n == seats.len(), |m| n == m));
    flags::set(world, v, RESERVED17, driver);
}

/// `DismountPlayer(lite)`: off the seat where it is (and the seat's flags when it was its rider).
fn leave_in_place(world: &mut World, player: Entity, m: Mounted, seat_ok: bool) {
    world.entity_mut(player).remove::<Mounted>();
    crate::entity::colliders::refresh_player_collider(world, player);
    world.entity_mut(player).insert(NetworkDirty);
    if seat_ok {
        world.entity_mut(m.seat).remove::<Rider>();
        update_mount_flags(world, m.seat);
        super::ballista::on_dismounted(world, m.seat);
    }
}

/// port: BasePlayer.OnDied's `EnsureDismounted` for an NPC, which is killed right after: lite.
#[crate::probe::hit]
pub fn dismount_dying_npc(world: &mut World, npc: Entity) {
    if let Some(m) = world.get::<Mounted>(npc).copied() {
        let seat_ok = world.get::<Rider>(m.seat).is_some_and(|r| r.0 == npc);
        leave_in_place(world, npc, m, seat_ok);
    }
}

/// Per frame: `BaseMountable.PlayerSyncCycle` (`RepositionPerFrame`: a moved rider, e.g. an admin
/// teleport, is put back on its anchor); a rider that died or whose seat is gone is dismounted
/// in place (`DismountPlayer(lite)`).
pub fn sync(world: &mut World) {
    let riders: Vec<(Entity, Mounted)> = world.query::<(Entity, &Mounted)>().iter(world).map(|(e, m)| (e, *m)).collect();
    for (player, m) in riders {
        let alive = !crate::combat::state::is_dead(world, player);
        let seat_ok = world.get::<Rider>(m.seat).is_some_and(|r| r.0 == player);
        if !alive || !seat_ok {
            leave_in_place(world, player, m, seat_ok);
            continue;
        }
        let anchor = super::ballista::pose::anchor_position(world, m.seat).map_or_else(|| m.anchor(world), Vec3::from);
        if world.get::<Transform>(player).is_some_and(|t| t.position != anchor) {
            move_position(world, player, anchor);
        }
    }
}

/// The mount parts of `Save`: a mounted player's `mounted` and model state (`UpdateModelState`),
/// a seat's `baseMountable.mounted` (network only).
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let (Some(m), Some(bp)) = (world.get::<Mounted>(e), msg.base_player.as_mut()) {
        bp.mounted = NetworkableId(world.get::<Networkable>(m.seat).map_or(0, |n| n.id.0));
        if let Some(ms) = bp.model_state.as_mut() {
            ms.flags |= MODEL_MOUNTED;
        }
        return;
    }
    let rider = mounted_on(world, e).and_then(|p| world.get::<Networkable>(p));
    if let (false, Some(n)) = (info.for_disk, rider) {
        msg.base_mountable = Some(Box::new(ProtoMountable { mounted: NetworkableId(n.id.0) }));
    }
}
