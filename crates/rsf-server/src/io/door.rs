//! Door manipulators' doors: every `Door` is a flags-only node (`rsf_io::prefab::door_node`), so
//! a manipulator's `SetOpen` reaches the door through the graph's flush; pairing (`FindDoor`,
//! `SetupInitialDoorConnection`, the door controller's deploy-time pair) is ours.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_net::RpcMessage;

use super::{IoState, node_id, with_io};
use crate::base::gesture_door::DoorTimer;
use crate::entity::invoke::Invoke;
use crate::entity::rpc_server::RpcError;
use crate::rpc_surface::dispatch;
use crate::entity::{Networkable, Transform};

/// `Vis.Entities` mask of `DoorManipulator.FindDoor` (Construction).
const DOOR_MASK: i32 = 2_097_152;

/// A `Door` entity's node at `ServerInit`.
pub fn server_init(world: &mut World, e: Entity, id: u64) {
    let flags = crate::deployable::ctx::flags(world, e);
    let mut s = world.get_resource_or_init::<IoState>();
    s.io.nodes.insert(id, rsf_io::prefab::door_node(id, flags));
    s.ents.insert(id, e);
}

fn position(world: &World, e: Entity) -> rsf_physics::Vec3 {
    world.get::<Transform>(e).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into())
}

/// port: DoorManipulator.FindDoor — the nearest door node within 1 m (by collider), locked ones
/// allowed (`CanPairWithLockedDoors`); nothing is parented, so none is on a moving object.
#[crate::probe::hit]
pub fn find_door(world: &World, e: Entity) -> Option<u64> {
    let at = position(world, e);
    let phys = world.get_resource::<crate::physics::Physics>()?;
    let s = world.get_resource::<IoState>()?;
    let mut best = (f32::INFINITY, None);
    for d in crate::building::vis::entities(world, phys, at, 1.0, DOOR_MASK) {
        let Some(id) = world.get::<Networkable>(d).map(|n| n.id.0) else { continue };
        if s.io.nodes.get(&id).is_none_or(|n| n.ty != "Door") {
            continue;
        }
        let dist = crate::math::unity::distance_v(position(world, d), at);
        if dist < best.0 {
            best = (dist, Some(id));
        }
    }
    best.1
}

/// port: CustomDoorManipulator.SetupInitialDoorConnection — after `Init`; DoorManipulator's is
/// rsf_io::door_pair's.
#[crate::probe::hit]
pub fn setup_initial_door_connection(world: &mut World, _e: Entity, id: u64) {
    let kind = world.get_resource::<IoState>().and_then(|s| s.io.nodes.get(&id)).map(|n| n.kind.clone());
    match kind {
        // a search it asks for comes back through `find_requested`
        Some(Kind::DoorManipulator(_)) => with_io(world, |io| rsf_io::door_pair::setup_initial_door_connection(io, id)),
        Some(Kind::CustomDoor(c)) if c.target_door.is_some() => {
            with_io(world, |io| rsf_io::doors::custom_set_target_door(io, id, c.target_door));
        }
        _ => {}
    }
}

/// A map DoorManipulator's scene-serialized `targetDoor`, set before its Init without
/// `SetTargetDoor` (so no On, no DoAction). The scene door is taken as the one `FindDoor` picks:
/// all 25 on 1000/12345 match vanilla's Init probe (out/npc53/vprobe).
pub fn scene_target_door(world: &World, e: Entity, kind: &mut Kind) {
    if let Kind::DoorManipulator(d) = kind
        && d.target_door.is_none()
        && world.get::<crate::entity::map_spawn::SceneSpawned>(e).is_some()
    {
        d.target_door = find_door(world, e);
    }
}

/// `DoActionDoorMissing` requests the graph left: `FindDoor`, then `SetTargetDoor`.
pub fn find_requested(world: &mut World, ids: Vec<u64>) {
    for id in ids {
        let Some(e) = world.get_resource::<IoState>().and_then(|s| s.ents.get(&id).copied()) else { continue };
        let door = find_door(world, e);
        with_io(world, |io| rsf_io::doors::set_target_door(io, id, door));
    }
}

/// `CustomDoorManipulator.RPC_DoPair` (`IsVisible(3)`).
const DO_PAIR: &str = "CustomDoorManipulator.RPC_DoPair";

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = dispatch::decl_for(world, target, msg.name_id).filter(|d| d.key == DO_PAIR) else { return Ok(false) };
    if dispatch::conditions(world, player, target, decl, msg)? {
        do_pair(world, player, target);
    }
    Ok(true)
}

/// port: CustomDoorManipulator.RPC_DoPair
#[crate::probe::hit]
fn do_pair(world: &mut World, player: Entity, e: Entity) {
    let Some(door) = custom_find_door(world, e) else { return };
    let paired = node_id(world, e).and_then(|id| match &world.get_resource::<IoState>()?.io.n(id).kind {
        Kind::CustomDoor(c) => c.target_door,
        _ => None,
    });
    if node_id(world, door) != paired {
        pair_door_attempt(world, e, door, player);
    }
}

/// port: CustomDoorManipulator.FindDoor — the parent, when it is a door.
#[crate::probe::hit]
fn custom_find_door(world: &World, e: Entity) -> Option<Entity> {
    let parent = crate::children::parent_of(world, e)?;
    let door = node_id(world, parent)?;
    (world.get_resource::<IoState>()?.io.n(door).ty == "Door").then_some(parent)
}

/// port: CustomDoorManipulator.OnDeployed
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, e: Entity, parent: Option<Entity>, player: Entity) {
    let Some(id) = node_id(world, e) else { return };
    let Some(door) = parent.and_then(|p| node_id(world, p)) else { return };
    if world.get_resource::<IoState>().is_none_or(|s| !matches!(s.io.n(id).kind, Kind::CustomDoor(_)) || s.io.n(door).ty != "Door") {
        return;
    }
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::Door(DoorTimer::PairAttempt(player)), 0.25);
}

/// `OnDeployed`'s `Invoke`: its door is the manipulator's parent.
pub fn delayed_pair(world: &mut World, e: Entity, player: Entity) {
    if let Some(door) = custom_find_door(world, e).filter(|_| world.get_entity(player).is_ok()) {
        pair_door_attempt(world, e, door, player);
    }
}

/// port: CustomDoorManipulator.PairDoorAttempt
/// port: Door.GetPlayerLockPermission
#[crate::probe::hit]
fn pair_door_attempt(world: &mut World, e: Entity, door: Entity, player: Entity) {
    let (Some(id), Some(target)) = (node_id(world, e), node_id(world, door)) else { return };
    if let Some(l) = crate::base::slots::get_lock(world, door)
        && !crate::base::lock::get_player_lock_permission(world, l, player)
    {
        // GameTip.Styles.Blue_Normal, CustomDoorManipulator.pairAttemptPhrase
        crate::deployable::ctx::toast(world, player, 0, "doorcontroller.unlock", "Door must be unlocked for pairing!");
        return;
    }
    with_io(world, |io| rsf_io::doors::custom_set_target_door(io, id, Some(target)));
}
