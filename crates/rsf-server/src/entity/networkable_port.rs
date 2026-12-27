//! `BaseNetworkable` identity, parent and children helpers, and `EntityRealm`'s id index
//! (BaseNetworkable.cs:120-183, 477-578, 1004, 1286-1302, 1335-1351, 1430). Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::{NetId, NetIndex, Networkable, Transform};

fn net_id(world: &World, e: Entity) -> Option<NetId> {
    world.get::<Networkable>(e).map(|n| n.id)
}

/// port: BaseNetworkable.EqualNetID(BaseNetworkable) — both have a `net` with the same id.
#[crate::probe::hit]
pub fn equal_net_id(world: &World, this: Entity, other: Option<Entity>) -> bool {
    match (other.and_then(|o| net_id(world, o)), net_id(world, this)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// port: BaseNetworkable.EqualNetID(NetworkableId)
#[crate::probe::hit]
pub fn equal_net_id_value(world: &World, this: Entity, other: NetId) -> bool {
    net_id(world, this).is_some_and(|id| id == other)
}

/// port: BaseNetworkable.GetParentEntity — `parentEntity.Get(isServer)`.
#[crate::probe::hit]
pub fn get_parent_entity(world: &World, e: Entity) -> Option<Entity> {
    super::hierarchy_port::get_parent_entity(world, e)
}

/// port: BaseNetworkable.HasParent — the parent ref resolves (`parentEntity.IsValid`, not `GetParentEntity`).
#[crate::probe::hit]
pub fn has_parent(world: &World, e: Entity) -> bool {
    super::hierarchy_port::get_parent_entity(world, e).is_some()
}

/// port: BaseNetworkable.GetRootParentEntity — up the parents to the top one (itself unparented).
#[crate::probe::hit]
pub fn get_root_parent_entity(world: &World, e: Entity) -> Entity {
    let mut at = e;
    // gotcha: bounded, so a parent cycle can't hang
    for _ in 0..64 {
        let Some(p) = get_parent_entity(world, at) else { break };
        at = p;
    }
    at
}

/// port: BaseNetworkable.IsFullySpawned — `isSpawned`: ours has `Networkable` from spawn to kill, so less its ServerInit.
#[crate::probe::hit]
pub fn is_fully_spawned(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).is_some() && !world.get_resource::<super::groups::Groups>().is_some_and(|g| g.is_spawning(e))
}

/// port: BaseNetworkable.get_IsDestroyed — gone from the world, or killed (no `net`).
#[crate::probe::hit]
pub fn is_destroyed(world: &World, e: Entity) -> bool {
    world.get_entity(e).is_err() || world.get::<Networkable>(e).is_none()
}

/// port: BaseNetworkable.GetNetworkPosition — `transform.localPosition` (`hierarchy_port::server_position`'s gotcha).
/// inlines: BaseNetworkable.get_UseParallelSaves
#[crate::probe::hit]
pub fn get_network_position(world: &World, e: Entity) -> PVec3 {
    world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into())
}

/// port: BaseNetworkable.GetNetworkRotation — `transform.localRotation`: the quaternion the
/// transform holds ([`super::bounds::transform_rotation`]).
/// inlines: BaseNetworkable.get_UseParallelSaves
#[crate::probe::hit]
pub fn get_network_rotation(world: &World, e: Entity) -> Quat {
    super::bounds::transform_rotation(world, e)
}

/// port: BaseNetworkable.ShouldChildrenInheritNetworkGroup — true on BaseNetworkable.
/// port: GhostShip.ShouldChildrenInheritNetworkGroup — false (the only override).
#[crate::probe::hit]
pub fn should_children_inherit_network_group(world: &World, e: Entity) -> bool {
    !world.get::<Networkable>(e).and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is("GhostShip"))
}

/// port: BaseNetworkable.SupportsServerOcclusion — false on BaseNetworkable (BasePlayer: `occlusion`).
#[crate::probe::hit]
pub fn supports_server_occlusion(_world: &World, _e: Entity) -> bool {
    false
}

/// `BaseNetworkable.children`, in add order; every `Networkable` has one (required, so no archetype
/// move of its own). Kept by `children::links`.
#[derive(Component, Debug, Clone, Default)]
pub struct NetChildren(pub Vec<Entity>);

/// port: BaseNetworkable.AddChild — once, then `OnChildAdded`.
#[crate::probe::hit]
pub fn add_child(world: &mut World, this: Entity, child: Entity) {
    if push_child(&mut world.into(), this, child) {
        on_child_added(world, this, child);
    }
}

/// port: BaseNetworkable.RemoveChild — then `OnChildRemoved`, even when it wasn't a child.
#[crate::probe::hit]
pub fn remove_child(world: &mut World, this: Entity, child: Entity) {
    pull_child(&mut world.into(), this, child);
    on_child_removed(world, this, child);
}

/// `children.Add` unless there already; false then or when `this` is gone.
pub(crate) fn push_child(world: &mut bevy_ecs::world::DeferredWorld, this: Entity, child: Entity) -> bool {
    let Some(mut c) = world.get_mut::<NetChildren>(this) else { return false };
    if c.0.contains(&child) {
        return false;
    }
    c.0.push(child);
    true
}

/// `children.Remove`; whether it was there.
pub(crate) fn pull_child(world: &mut bevy_ecs::world::DeferredWorld, this: Entity, child: Entity) -> bool {
    let Some(mut c) = world.get_mut::<NetChildren>(this) else { return false };
    let Some(i) = c.0.iter().position(|&x| x == child) else { return false };
    c.0.remove(i);
    true
}

/// port: BaseNetworkable.OnChildAdded — empty on BaseNetworkable. TODO(exact): overrides.
#[crate::probe::hit]
pub fn on_child_added(_world: &mut World, _this: Entity, _child: Entity) {}

/// port: BaseNetworkable.OnChildRemoved — empty on BaseNetworkable. TODO(exact): overrides.
#[crate::probe::hit]
pub fn on_child_removed(_world: &mut World, _this: Entity, _child: Entity) {}

/// port: BaseNetworkable.EntityRealm.Find
#[crate::probe::hit]
pub fn find(world: &World, uid: NetId) -> Option<Entity> {
    world.get_resource::<NetIndex>()?.0.get(&uid).copied()
}

/// port: BaseNetworkable.EntityRealm.RegisterID — by its net id, replacing an earlier holder.
#[crate::probe::hit]
pub fn register_id(world: &mut World, e: Entity) {
    let Some(id) = net_id(world, e) else { return };
    world.get_resource_or_insert_with(NetIndex::default).0.insert(id, e);
}

/// port: BaseNetworkable.EntityRealm.UnregisterID
#[crate::probe::hit]
pub fn unregister_id(world: &mut World, e: Entity) {
    let Some(id) = net_id(world, e) else { return };
    if let Some(mut index) = world.get_resource_mut::<NetIndex>() {
        index.0.remove(&id);
    }
}

/// port: BaseNetworkable.OnKilled — empty on BaseNetworkable.
#[crate::probe::hit]
pub fn on_killed(_world: &mut World, _e: Entity) {}

/// port: BaseNetworkable.ResetState — children cleared. TODO(exact): `ILootableEntity.LastLootedBy = 0`.
#[crate::probe::hit]
pub fn reset_state(world: &mut World, e: Entity) {
    if let Some(mut c) = world.get_mut::<NetChildren>(e) {
        c.0.clear();
    }
}

/// `BaseEntity.ResetState`'s body for its overrides (untagged: not a claimed port while the TODO
/// holds): `base.ResetState()`, then `parentBone`, `OwnerID`, `flags` (a plain assignment: no
/// OnFlagsChanged), `skinID` and `attachmentID` to 0 (`HasBrain`: ours keeps none; the components'
/// `ResetState` is EntityComponentBase's empty one, never overridden).
/// TODO(exact): `parentEntity`, `ResetSyncVars` (sync-var classes), `_spawnable = null`.
pub(crate) fn base_entity_reset_state(world: &mut World, e: Entity) {
    reset_state(world, e);
    if let Some(mut p) = world.get_mut::<crate::weapons::world_object::Parented>(e) {
        p.bone = 0;
    }
    if crate::deployable::signs::access::owner(world, e) != 0 {
        crate::deployable::signs::access::set_owner(world, e, 0);
    }
    super::flags_port::write_raw(world, e, 0);
    if let Some(b) = world.get_mut::<super::saved::Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_deref_mut()) {
        b.skinid = 0;
        b.attachment_id = 0;
    }
}

/// port: BaseNetworkable.GetNetworkTime() — `Time.time`.
#[crate::probe::hit]
pub fn get_network_time(world: &World, _e: Entity) -> f32 {
    crate::determinism::start::time(world)
}

/// port: BaseNetworkable.OnNetworkGroupEnter — occlusion bookkeeping for an occluding entity.
/// TODO(exact): `OcclusionSubscribedTo` (rsf-server `occlusion` runs players only).
#[crate::probe::hit]
pub fn on_network_group_enter(world: &mut World, e: Entity, _group: u32) {
    let _ = supports_server_occlusion(world, e);
}

/// port: BaseNetworkable.OnNetworkGroupLeave — TODO(exact): `OcclusionUnsubscribedFrom`, as enter.
#[crate::probe::hit]
pub fn on_network_group_leave(world: &mut World, e: Entity, _group: u32) {
    let _ = supports_server_occlusion(world, e);
}

/// port: BaseNetworkable.get_isServer — always, server side.
#[crate::probe::hit]
pub fn is_server() -> bool {
    true
}

/// port: BaseNetworkable.get_isClient
#[crate::probe::hit]
pub fn is_client() -> bool {
    false
}

/// port: BaseNetworkable.get_PrefabName — `StringPool.Get(prefabID)` (lowercase in ours' pool).
#[crate::probe::hit]
pub fn prefab_name(world: &World, e: Entity) -> String {
    let id = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    world.get_resource::<crate::truth::StringPool>().map_or_else(String::new, |p| p.name(id).to_owned())
}

/// port: BaseNetworkable.get_ShortPrefabName — `Path.GetFileNameWithoutExtension(PrefabName)`.
#[crate::probe::hit]
pub fn short_prefab_name(world: &World, e: Entity) -> String {
    let name = prefab_name(world, e);
    let file = name.rsplit(['/', '\\']).next().unwrap_or("");
    file.rfind('.').map_or(file, |i| &file[..i]).to_owned()
}

/// port: BaseNetworkable.KillMessage — `Kill()`.
#[crate::probe::hit]
#[track_caller]
pub fn kill_message(world: &mut World, e: Entity) {
    super::kill::kill(world, e);
}

/// port: BaseNetworkable.EntityRealm.get_Count
#[crate::probe::hit]
pub fn count(world: &World) -> usize {
    world.get_resource::<NetIndex>().map_or(0, |i| i.0.len())
}
