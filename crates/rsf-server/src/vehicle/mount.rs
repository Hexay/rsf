//! Mounting and dismounting (`BaseMountable`, `BaseVehicle`'s seat choice). Mount anchors,
//! dismount points and the clip/visibility checks on them are prefab transforms and physics the
//! server has no data for: in a replay the recording decides those checks and the positions
//! (`super::pins::outcome`); unpinned, a mount anchor is the seat itself and a dismount point the
//! seat's side.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseMountable as ProtoMountable, Entity as ProtoEntity};

use super::pins::{Outcome, outcome};
use crate::base::flags::{self, BUSY, RESERVED11};
use crate::entity::antihack::{AntiHack, FORCE_POSITION_TO};
use crate::entity::network::{GROUP_UPDATE_DELAY, PendingGroupUpdate, send_network_update_immediate};
use crate::entity::player::Player;
use crate::entity::rpc::{client_rpc, rpc_to_group, vector_arg};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::{NetworkDirty, Networkable, PositionDirty, Transform, colliders, tick_history};
use crate::math::Vec3;
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::StringPool;

pub const RPC_WANTS_MOUNT: u32 = 4_014_300_952;
pub const RPC_WANTS_DISMOUNT: u32 = 1_735_799_362;
/// `BaseEntity.Flags.InUse`, `Reserved17`.
const IN_USE: i32 = 0x10_0000;
const RESERVED17: i32 = 0x2000_0000;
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
            tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: IsVisible(3)");
            return Ok(true);
        }
        wants_mount(world, player, target);
    } else {
        rpc_wants_dismount(world, player, target);
    }
    Ok(true)
}

/// port: BaseMountable.WantsMount — a vehicle's mount point defers to its vehicle
/// (`BaseVehicle.AttemptMount`: the ideal free seat).
fn wants_mount(world: &mut World, player: Entity, target: Entity) {
    if !crate::base::door::can_interact(world, player, false) {
        return;
    }
    let seat = match super::vehicle_of(world, target) {
        Some(v) if !super::seats_of(world, v).is_empty() => {
            if mounted_on(world, v).is_some() {
                return;
            }
            match ideal_seat(world, v, player) {
                Some(s) => s,
                None => return,
            }
        }
        _ => target,
    };
    attempt_mount(world, player, seat);
}

/// port: BaseVehicle.GetIdealMountPoint — the free seat nearest a metre ahead of the eyes (the
/// seat's position stands in for its mount anchor); a pinned mount names vanilla's seat type.
fn ideal_seat(world: &mut World, vehicle: Entity, player: Entity) -> Option<Entity> {
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let fwd = Vec3::forward_from_euler(world.get::<Player>(player)?.view_angles);
    let aim = rsf_physics::v3(eyes.x + fwd.x, eyes.y + fwd.y, eyes.z + fwd.z);
    let free = super::seats_of(world, vehicle).into_iter().filter(|&s| mounted_on(world, s).is_none());
    free.min_by(|&a, &b| {
        let d = |s| (seat_position(world, s) - aim).length();
        d(a).total_cmp(&d(b))
    })
}

/// A seat's world position: a child's pose is local to its parent.
fn seat_position(world: &World, seat: Entity) -> rsf_physics::Vec3 {
    let local: rsf_physics::Vec3 = world.get::<Transform>(seat).map_or(Vec3::ZERO, |t| t.position).into();
    let Some(ptf) = super::parent_of(world, seat).and_then(|p| world.get::<Transform>(p)) else {
        return local;
    };
    let r = ptf.rotation;
    let p: rsf_physics::Vec3 = ptf.position.into();
    p + rsf_physics::math::unity::euler(r.x, r.y, r.z).rotate(local)
}

/// port: BaseMountable.AttemptMount — the checks with a subject here (seat taken, dead,
/// `CanMountMountablesNow`); `HasValidDismountPosition`, seat clipping and the anchor distance
/// are the recording's call.
fn attempt_mount(world: &mut World, player: Entity, seat: Entity) {
    if mounted_on(world, seat).is_some() || world.get::<Player>(player).is_none() {
        return;
    }
    let (userid, ok) = world.get::<Player>(player).map_or((0, false), |p| {
        (p.userid, p.lifestate == crate::entity::player::life::ALIVE && !p.has(crate::combat::wounded::WOUNDED))
    });
    if !ok {
        return;
    }
    let pos = match outcome(world, userid, true) {
        Outcome::Reject => {
            tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: not mounted in the recording");
            return;
        }
        Outcome::Accept { pos, .. } => Vec3::new(pos[0], pos[1], pos[2]),
        Outcome::Unpinned => seat_position(world, seat).into(),
    };
    mount_player(world, player, seat, pos);
}

/// port: BaseMountable.MountPlayer — `RepositionPerFrame`: the player moves to the anchor, an
/// immediate update, then the seat's and its vehicle's mount flags.
fn mount_player(world: &mut World, player: Entity, seat: Entity, anchor: Vec3) {
    ensure_dismounted(world, player);
    let m = Mounted::new(world, seat, anchor);
    world.entity_mut(player).insert(m);
    world.entity_mut(seat).insert(Rider(player));
    move_position(world, player, anchor);
    send_network_update_immediate(world, player);
    update_mount_flags(world, seat);
    world.entity_mut(seat).insert(NetworkDirty);
}

/// port: BasePlayer.EnsureDismounted
fn ensure_dismounted(world: &mut World, player: Entity) {
    if let Some(m) = world.get::<Mounted>(player).copied() {
        dismount_player(world, player, m.seat, None);
    }
}

/// port: BaseMountable.RPC_WantsDismount + AttemptDismount — `HasValidDismountPosition` is the
/// recording's call.
fn rpc_wants_dismount(world: &mut World, player: Entity, seat: Entity) {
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

/// port: BaseMountable.DismountPlayer — to the dismount point (unpinned: a metre and a half to
/// the seat's side), an immediate update, `ForcePositionTo` the owner and `ForceResetRotation` its
/// group, then the mount flags.
pub fn dismount_player(world: &mut World, player: Entity, seat: Entity, res: Option<Vec3>) {
    let res = res.unwrap_or_else(|| {
        let s = seat_position(world, seat);
        Vec3::new(s.x + 1.5, s.y, s.z)
    });
    world.entity_mut(player).remove::<Mounted>();
    if let Ok(mut s) = world.get_entity_mut(seat) {
        s.remove::<Rider>();
    }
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

/// port: BasePlayer.MovePosition — the AntiHack tick path restarts there (`TickCache.Reset`).
fn move_position(world: &mut World, player: Entity, to: Vec3) {
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut ah) = world.get_mut::<AntiHack>(player) {
        ah.state.teleport(to.into());
    }
    let Some(mut tf) = world.get_mut::<Transform>(player) else { return };
    tf.position = to;
    let mut ent = world.entity_mut(player);
    ent.insert(PositionDirty);
    if !ent.contains::<PendingGroupUpdate>() {
        ent.insert(PendingGroupUpdate { at: now + GROUP_UPDATE_DELAY });
    }
    tick_history::record(world, player);
    colliders::move_colliders(world, player);
}

/// port: BaseMountable.UpdateMountFlags + BaseVehicle.UpdateMountFlags — the seat's `Busy`; the
/// vehicle's `InUse` (anyone), `Reserved11` (full), `Reserved17` (a driver).
fn update_mount_flags(world: &mut World, seat: Entity) {
    let busy = mounted_on(world, seat).is_some();
    flags::set(world, seat, BUSY, busy);
    let Some(v) = super::vehicle_of(world, seat).filter(|&v| v != seat) else { return };
    let seats = super::seats_of(world, v);
    let n = seats.iter().filter(|&&s| mounted_on(world, s).is_some()).count();
    let driver = super::has_driver(world, v);
    flags::set(world, v, IN_USE, n > 0);
    flags::set(world, v, RESERVED11, n > 0 && n == seats.len());
    flags::set(world, v, RESERVED17, driver);
}

/// Per frame: `BaseMountable.PlayerSyncCycle` (`RepositionPerFrame`: a moved rider, e.g. an admin
/// teleport, is put back on its anchor); a rider that died or whose seat is gone is dismounted
/// in place (`DismountPlayer(lite)`).
pub fn sync(world: &mut World) {
    let riders: Vec<(Entity, Mounted)> = world.query::<(Entity, &Mounted)>().iter(world).map(|(e, m)| (e, *m)).collect();
    for (player, m) in riders {
        let alive = world.get::<Player>(player).is_some_and(|p| p.lifestate == crate::entity::player::life::ALIVE);
        let seat_ok = world.get::<Rider>(m.seat).is_some_and(|r| r.0 == player);
        if !alive || !seat_ok {
            world.entity_mut(player).remove::<Mounted>();
            world.entity_mut(player).insert(NetworkDirty);
            if seat_ok {
                world.entity_mut(m.seat).remove::<Rider>();
                update_mount_flags(world, m.seat);
            }
            continue;
        }
        let anchor = m.anchor(world);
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
        msg.base_mountable = Some(Box::new(ProtoMountable { mounted: NetworkableId(n.id.0), ..Default::default() }));
    }
}
