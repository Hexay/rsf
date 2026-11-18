//! `VineMountable` (jungle vine swings) without its launch points: the truth dump lacks the
//! trees' `VineLaunchPoint` transforms, so only vines whose `origin` and destinations resolve to
//! nothing are ported — `spawn`ed vines (never `Initialise`d) and saved ones with no tree refs.
//! There `SV_Swing` finds no destination, `SV_Descend` mounts and turns the vine `On`, and
//! `ProcessMovement`, invoked every frame while `On`, puts any rider off the next frame and never
//! turns it off. Status: docs/server/VEHICLES.md § Vine swings.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, VineDestination, VineMountable};

use crate::base::flags::{self, ON, RESERVED2, RESERVED3};
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::item_physics::net_position::{self, PositionTick};

pub const SV_DESCEND: u32 = 2_800_581_258;
pub const SV_SWING: u32 = 2_867_502_127;

/// `IsInvoking(ProcessMovement)`; `seen`: the rider at the last run.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Swinging {
    seen: Option<Entity>,
}

fn is_vine(world: &World, e: Entity) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is("VineMountable"))
}

/// Whether `origin` or a destination names a tree we have: its launch points are not ported.
fn has_launch_points(world: &World, e: Entity) -> bool {
    let Some(vm) = world.get::<Restored>(e).and_then(|r| r.0.vine_mountable.as_deref()) else { return false };
    let index = world.resource::<NetIndex>();
    let known = |d: &VineDestination| d.target_tree.0 != 0 && index.0.contains_key(&NetId(d.target_tree.0));
    vm.origin_point.as_deref().is_some_and(known) || vm.destinations.iter().any(known)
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
        }
    } else {
        world.entity_mut(e).remove::<Swinging>();
    }
}

/// port: BaseEntity.ServerInit's `OnFlagsChanged(0, flags)` for a vine (a saved `On` one swings).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    on_flags_changed(world, e, flags::get(world, e));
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
            swing(world, target);
        }
    }
    Ok(true)
}

/// port: VineMountable.Swing — with no destination: "Could not find valid vine launch
/// destination" and nothing else.
#[crate::probe::hit]
fn swing(world: &World, vine: Entity) {
    if has_launch_points(world, vine) {
        tracing::debug!(target: "rsf_server::validate", "VineMountable.Swing: launch points not ported");
    } else {
        tracing::debug!(target: "rsf_server::validate", "VineMountable.Swing: no valid vine launch destination");
    }
}

/// port: VineMountable.Descend — faces the player's flat body forward, `StartReplicatingPos`,
/// `MountPlayer` (no mount checks), then `On` + `Descending` in one update.
#[crate::probe::hit]
fn descend(world: &mut World, player: Entity, vine: Entity) {
    if world.get::<super::Mounted>(player).is_some() {
        return;
    }
    if has_launch_points(world, vine) {
        tracing::debug!(target: "rsf_server::validate", "VineMountable.Descend: launch points not ported");
        return;
    }
    let f = crate::combat::player::body_forward(world, player);
    let q = crate::math::unity::look_rotation(rsf_physics::v3(f.x, 0.0, f.z), rsf_physics::Vec3::UP);
    let r = crate::math::unity::euler_angles(q);
    if let Some(mut tf) = world.get_mut::<Transform>(vine) {
        tf.rotation = crate::math::Vec3::new(r.x, r.y, r.z);
    }
    start_replicating_pos(world, vine);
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

/// port: VineMountable.StartReplicatingPos — the position tick, once; a moved vine sends.
#[crate::probe::hit]
fn start_replicating_pos(world: &mut World, vine: Entity) {
    match world.get_mut::<PositionTick>(vine) {
        Some(mut t) => t.changed = true,
        None => net_position::start_with(world, vine, net_position::RATE, false),
    }
}

/// Per frame: port: VineMountable.ProcessMovement of each swinging vine, in net id order —
/// `Finished` cleared, then (no launch points) `DismountAllPlayers`. Gotcha: vanilla's invoke
/// runs the frame after the mount, after every RPC of the mount's frame (a burst of `SV_Descend`
/// finds the vine taken); ours steps per message, so a rider goes only on a later run, and in a
/// replay not before vanilla's recorded dismount.
pub fn frame(world: &mut World) {
    let mut vines: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable), With<Swinging>, _>(world, |q, world| {
        q.iter(world).map(|(e, n)| (n.id.0, e)).collect()
    });
    vines.sort_unstable();
    for (_, e) in vines {
        if has_launch_points(world, e) {
            continue;
        }
        flags::set(world, e, RESERVED3, false);
        let rider = super::mount::mounted_on(world, e);
        let seen = world.get_mut::<Swinging>(e).and_then(|mut s| std::mem::replace(&mut s.seen, rider));
        let Some(p) = rider.filter(|&p| seen == Some(p)) else { continue };
        let userid = world.get::<crate::entity::player::Player>(p).map_or(0, |p| p.userid);
        if super::pins::dismount_due(world, userid) {
            super::dismount::dismount_all_players(world, e);
            if let Some(mut s) = world.get_mut::<Swinging>(e) {
                s.seen = None;
            }
        }
    }
}

/// port: VineMountable.Save — `vineMountable` always, `originPoint`/`currentLocation` at least empty.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if !is_vine(world, e) {
        return;
    }
    let vm = msg.vine_mountable.get_or_insert_with(|| Box::new(VineMountable::default()));
    vm.origin_point.get_or_insert_with(Default::default);
    vm.current_location.get_or_insert_with(Default::default);
}
