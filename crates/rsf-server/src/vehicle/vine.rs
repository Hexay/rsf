//! `VineMountable` (jungle vine swings): the RPCs, descending, load, save and the per-frame `ProcessMovement`.
//! [`trees`] has the launch points it hangs from, [`swing`] the swing between them. A vine with no origin (`spawn`ed,
//! never `Initialise`d, or its tree gone) finds no destination on `SV_Swing`; `SV_Descend` mounts and turns it `On`, and
//! `ProcessMovement` puts any rider off the next frame and never turns it off. Status: docs/server/VEHICLES.md § Vine swings.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_physics::{Quat, Vec3, v3};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, VineMountable};

use crate::base::flags::{self, ON, RESERVED1, RESERVED2, RESERVED3};
use crate::deployable::ctx;
use crate::deployable::small::vine_port::{self as port, PointKey, VineMountableState};
use crate::entity::bounds::StoredRotation;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Transform};
use crate::item_physics::net_position;
use crate::math::unity::{euler, euler_angles, normalized_v, sub_v};

pub mod ride;
pub mod stump;
pub mod swing;
pub mod trees;

pub const SV_DESCEND: u32 = 2_800_581_258;
pub const SV_SWING: u32 = 2_867_502_127;

/// `IsInvoking(ProcessMovement)`; `seen`: the rider at the last run.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Swinging {
    seen: Option<Entity>,
}

/// A vine's server state.
#[derive(Debug, Default)]
pub struct VineState {
    pub at: VineMountableState,
    pub(crate) run: swing::Run,
    /// `wantsToSyncPos`
    wants_to_sync: bool,
}

/// The vines' invokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VineTimer {
    /// `VineSwingingTree.RefreshVineState`
    Refresh,
    /// `VineMountable.StopReplcatingPos`
    StopReplicating,
    /// `VineMountable.ProcessMovement`, every frame
    ProcessMovement,
    /// `VineSwingingTreeStump.RespawnTreeInvoke`
    RespawnTree,
}

impl VineTimer {
    pub fn method(self) -> &'static str {
        match self {
            Self::ProcessMovement => "VineMountable.ProcessMovement",
            Self::Refresh => "VineSwingingTree.RefreshVineState",
            Self::StopReplicating => "VineMountable.StopReplcatingPos",
            Self::RespawnTree => "VineSwingingTreeStump.RespawnTreeInvoke",
        }
    }
}

pub fn run_timer(world: &mut World, e: Entity, t: VineTimer) {
    match t {
        VineTimer::Refresh => trees::refresh(world, e),
        VineTimer::StopReplicating => stop_replicating_pos(world, e),
        VineTimer::RespawnTree => drop(stump::respawn_tree(world, e)),
        VineTimer::ProcessMovement => {
            // first: arriving cancels it
            invoke_lockstep::rearm(world, e, Invoke::Vine(t), 0.0);
            process(world, e);
        }
    }
}

pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    let all = [VineTimer::Refresh, VineTimer::StopReplicating, VineTimer::ProcessMovement, VineTimer::RespawnTree];
    let t = all.into_iter().find(|t| t.method() == method);
    t.map(|t| run_timer(world, e, t)).is_some()
}

fn is_vine(world: &World, e: Entity) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is("VineMountable"))
}

fn position(world: &World, e: Entity) -> Vec3 {
    world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position.into())
}

fn rotation(world: &World, e: Entity) -> Quat {
    crate::entity::bounds::transform_rotation(world, e)
}

fn toward(from: Vec3, to: Vec3) -> Vec3 {
    normalized_v(sub_v(to, from))
}

/// `transform.forward = f`, then `localEulerAngles.WithX(0)`.
fn level(f: Vec3) -> Quat {
    let e = euler_angles(trees::look(f));
    euler(v3(0.0, e.y, e.z))
}

/// The vine's transform set: its position tick sees it changed, its collider follows.
fn place(world: &mut World, e: Entity, pos: Vec3, rot: Quat) {
    let stored = StoredRotation::new(rot);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position = pos.into();
        t.rotation = stored.euler;
    }
    world.entity_mut(e).insert(stored);
    net_position::mark_changed(world, e);
    crate::entity::colliders::move_colliders(world, e);
}

/// port: VineMountable.OnFlagsChanged — `ProcessMovement` runs every frame while `On`.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, new: i32) {
    if !is_vine(world, e) {
        return;
    }
    if new & ON != 0 {
        if world.get::<Swinging>(e).is_none() {
            world.entity_mut(e).insert(Swinging::default());
            invoke_lockstep::invoke_spawning(world, e, Invoke::Vine(VineTimer::ProcessMovement), 0.0);
        }
    } else if world.get::<Swinging>(e).is_some() {
        world.entity_mut(e).remove::<Swinging>();
        invoke_lockstep::cancel(world, e, Invoke::Vine(VineTimer::ProcessMovement));
    }
}

/// port: BaseEntity.ServerInit's `OnFlagsChanged(0, flags)` for a vine (a saved `On` one swings), and the trees'.
/// port: VineMountable.ServerInit
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    trees::server_init(world, e);
    stump::load(world, e);
    if !is_vine(world, e) {
        return;
    }
    let (id, pos) = (ctx::net_id(world, e), position(world, e));
    let saved = world.get::<Restored>(e).and_then(|r| r.0.vine_mountable.clone());
    let v = trees::vines_mut(world);
    port::mountable_load(&mut v.vines.entry(id).or_default().at, saved.as_deref());
    port::mountable_server_init(&mut v.grids, id, pos);
    on_flags_changed(world, e, flags::get(world, e));
}

/// `VineMountable.PostServerLoad` of every restored vine, by `vine_port::mountable_post_server_load`.
pub fn post_server_load(world: &mut World) {
    if trees::live_save(world) {
        return;
    }
    let mut ids: Vec<u64> = trees::vines(world).vines.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let Some(e) = trees::entity(world, id) else { continue };
        let Some(mut s) = trees::vines(world).vines.get(&id).map(|v| v.at.clone()) else { continue };
        let origin = trees::get_point(world, s.origin).map(|p| p.position);
        s.flags = flags::get(world, e);
        if let Some((pos, changed)) = port::mountable_post_server_load(&mut s, origin) {
            let q = rotation(world, e);
            place(world, e, pos, q);
            if changed {
                flags::set(world, e, RESERVED1, false);
            }
        }
    }
}

/// port: VineMountable.DoServerDestroy
#[crate::probe::hit]
pub fn do_server_destroy(world: &mut World, e: Entity) {
    trees::do_server_destroy(world, e);
    stump::forget(world, e);
    if !is_vine(world, e) {
        return;
    }
    let id = ctx::net_id(world, e);
    let v = trees::vines_mut(world);
    v.grids.mountables.remove(&id);
    if let Some(s) = v.vines.remove(&id) {
        trees::on_vine_killed(world, s.at.origin);
    }
}

/// port: VineMountable.NotifyVinesLaunchSiteRemoved
#[crate::probe::hit]
fn notify_vines_launch_site_removed(world: &mut World, point: PointKey, at: Vec3) {
    let mut near = Vec::new();
    trees::vines(world).grids.mountables.query(at.x, at.z, 100.0, &mut near);
    let gone = trees::point_ref(point);
    for id in near {
        let Some(e) = trees::entity(world, id) else { continue };
        let Some(s) = trees::vines_mut(world).vines.get_mut(&id).map(|v| &mut v.at) else { continue };
        let before = s.destinations.len();
        s.destinations.retain(|&d| d != gone);
        let (origin, lost, left) = (s.origin == gone, before != s.destinations.len(), s.destinations.len());
        if origin || left == 0 {
            crate::entity::kill::kill(world, e);
            continue;
        }
        if lost && flags::has(world, e, RESERVED1) {
            swing::swing(world, e, None, false, None);
        }
        world.entity_mut(e).insert(NetworkDirty);
    }
}

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if !matches!(msg.name_id, SV_DESCEND | SV_SWING) || !is_vine(world, target) {
        return Ok(false);
    }
    let name = if msg.name_id == SV_DESCEND { "SV_Descend" } else { "SV_Swing" };
    if !crate::rpc_surface::guards::test(world, player, target, msg.name_id, crate::rpc_surface::Guard::IsVisible(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "VineMountable.{name}: IsVisible(3)");
        return Ok(true);
    }
    // `ConVar.Server.allowVineSwinging` is true (convars.json default).
    if super::mount::mounted_on(world, target).is_some() {
        tracing::debug!(target: "rsf_server::validate", "VineMountable.{name}: mounted");
        return Ok(true);
    }
    if msg.name_id == SV_DESCEND {
        descend(world, player, target);
    } else {
        let mount = NetReader::new(&msg.args).bool().map_err(|_| RpcError::InHandler("SV_Swing"))?;
        let mounted = world.get::<super::Mounted>(player).is_some();
        if !mount || !mounted {
            swing::swing(world, target, Some(player), mount, None);
        }
    }
    Ok(true)
}

/// port: VineMountable.Descend — faces the player's flat body forward, `StartReplicatingPos`,
/// `MountPlayer` (no mount checks), then `On` + `Descending` in one update.
#[crate::probe::hit]
fn descend(world: &mut World, player: Entity, vine: Entity) {
    if world.get::<super::Mounted>(player).is_some() {
        return;
    }
    start_replicating_pos(world, vine);
    swing::begin_descend(world, vine);
    let f = crate::combat::player::body_forward(world, player);
    let at = position(world, vine);
    place(world, vine, at, trees::look(v3(f.x, 0.0, f.z)));
    mount_unchecked(world, player, vine);
    flags::set(world, vine, ON, true);
    flags::set(world, vine, RESERVED2, true);
}

/// `MountPlayer` without `AttemptMount`'s checks: at vanilla's recorded position when it took the
/// mount, else the anchor.
fn mount_unchecked(world: &mut World, player: Entity, seat: Entity) {
    let userid = world.get::<crate::entity::player::Player>(player).map_or(0, |p| p.userid);
    let pos = match super::pins::outcome(world, userid, true) {
        super::pins::Outcome::Accept { pos, .. } => crate::math::Vec3::new(pos[0], pos[1], pos[2]),
        _ => super::mount::anchor_position(world, seat).into(),
    };
    super::mount::mount_player(world, player, seat, pos);
}

/// port: VineMountable.StartReplicatingPos
#[crate::probe::hit]
fn start_replicating_pos(world: &mut World, vine: Entity) {
    let id = ctx::net_id(world, vine);
    if let Some(v) = trees::vines_mut(world).vines.get_mut(&id) {
        v.wants_to_sync = true;
    }
    net_position::toggle(world, vine, true);
}

/// port: VineMountable.StopReplcatingPos
#[crate::probe::hit]
fn stop_replicating_pos(world: &mut World, vine: Entity) {
    if trees::vines(world).vines.get(&ctx::net_id(world, vine)).is_some_and(|v| !v.wants_to_sync) {
        net_position::toggle(world, vine, false);
    }
}

/// The every-frame `ProcessMovement` invoke. Without an origin: `Finished` cleared, then `DismountAllPlayers`. Gotchas:
/// vanilla's runs after every RPC of the mount's frame (a burst of `SV_Descend` finds the vine taken); ours steps per
/// message, so that rider goes only on a later run, and in a replay not before vanilla's recorded dismount. Such a step can
/// have no `deltaTime`, which vanilla's frames never have, and nothing moves.
fn process(world: &mut World, e: Entity) {
    let origin = trees::vines(world).vines.get(&ctx::net_id(world, e)).map(|v| v.at.origin);
    if origin.is_some_and(|o| trees::get_point(world, o).is_some()) {
        if crate::determinism::start::delta(world) > 0.0 {
            swing::process_movement(world, e);
        }
        return;
    }
    flags::set(world, e, RESERVED3, false);
    let rider = super::mount::mounted_on(world, e);
    let seen = world.get_mut::<Swinging>(e).and_then(|mut s| std::mem::replace(&mut s.seen, rider));
    let Some(p) = rider.filter(|&p| seen == Some(p)) else { return };
    let userid = world.get::<crate::entity::player::Player>(p).map_or(0, |p| p.userid);
    if super::pins::dismount_due(world, userid) {
        super::dismount::dismount_all_players(world, e);
        if let Some(mut s) = world.get_mut::<Swinging>(e) {
            s.seen = None;
        }
    }
}

/// port: VineMountable.Save — `vineMountable` always, `originPoint`/`currentLocation` at least empty.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut ProtoEntity) {
    trees::save(world, e, msg);
    stump::save(world, e, info, msg);
    if !is_vine(world, e) {
        return;
    }
    let vm = msg.vine_mountable.get_or_insert_with(|| Box::new(VineMountable::default()));
    if let Some(v) = trees::vines(world).vines.get(&ctx::net_id(world, e)) {
        let a = v.at.world_space_anchor_point;
        (vm.anchor_point.x, vm.anchor_point.y, vm.anchor_point.z) = (a.x, a.y, a.z);
        vm.origin_point = Some(Box::new(port::vine_point_save(&v.at.origin)));
        vm.current_location = Some(Box::new(port::vine_point_save(&v.at.current_location)));
        vm.destinations = v.at.destinations.iter().map(port::vine_point_save).collect();
    }
    vm.origin_point.get_or_insert_with(Default::default);
    vm.current_location.get_or_insert_with(Default::default);
}
