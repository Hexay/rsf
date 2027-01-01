//! `UpdateNetworkGroup` for world entities (players: `player::update_network_group`).

use bevy_ecs::prelude::*;

use super::groups::switch_group;
use super::network::send_network_group_change;
use super::saved::LimitNetworking;
use super::visibility::{NetworkRange, VisibilityGrid};
use super::{Networkable, Transform};
use crate::truth::Prefabs;
use crate::world::WorldInfo;

/// `transform.position`, through the parent chain: a slot or restored child's `Transform` is local, a
/// `Parented` one's is its world pose as of its last write. A player's `Transform` is its world pose.
fn world_position(world: &World, e: Entity) -> crate::math::Vec3 {
    if world.get::<super::player::Player>(e).is_some() {
        return world.get::<Transform>(e).map_or(crate::math::Vec3::ZERO, |t| t.position);
    }
    super::bounds::world_frame(world, e).0.into()
}

/// The grid cell of `e`'s position at its prefab's `networkRange`.
pub fn grid_group(world: &World, e: Entity) -> u32 {
    cell_at(world, e, world_position(world, e))
}

/// [`grid_group`] for `SetParent(null, worldPositionStays: true)`: a held item's `Transform` is local to its
/// parent's bone (`Held::owner`: a player, a turret, the gun a mod sits on), so the walk goes on through it.
/// bones.json has no player: its item is placed from its root.
/// Gotcha: a dead owner's item unparents without `worldPositionStays` (`holster::unparent_to_cell`): `grid_group`.
/// TODO(exact): a turret's bone is at its rest pose, vanilla's follows the aim.
fn kill_group(world: &mut World, e: Entity) -> u32 {
    let (mut pos, mut at) = (rsf_physics::Vec3::ZERO, e);
    for _ in 0..8 {
        if world.get::<super::player::Player>(at).is_some() {
            pos = rsf_physics::Vec3::from(world_position(world, at)) + super::bounds::rotation_of(world, at).rotate(pos);
            break;
        }
        let (local_pos, local_rot, parent) = super::bounds::local_frame(world, at);
        pos = local_pos + local_rot.rotate(pos);
        at = if let Some(p) = parent {
            p
        } else {
            let Some(p) = super::held::owner_player(world, at) else { break };
            let bone = world.get::<super::held::Held>(at).map_or(0, |h| h.bone);
            let bone = crate::children::parenting::bone_pose(world, p, bone).1;
            pos = bone.pos + bone.rot.rotate(pos);
            p
        };
    }
    cell_at(world, e, pos.into())
}

pub fn cell_at(world: &World, e: Entity, pos: crate::math::Vec3) -> u32 {
    let range = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map_or(NetworkRange::Medium, super::spawn::network_range);
    let terrain = world.resource::<WorldInfo>().height.height(pos.x, pos.z);
    world.resource::<VisibilityGrid>().group_id(pos, terrain, range)
}

/// The prefab's serialized `globalBroadcast` (on `Networkable` insert); `spawn::create_prefab_with`'s first
/// group is then the prefab's global group.
pub fn insert_prefab_global_broadcast(world: &mut bevy_ecs::world::DeferredWorld, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else {
        return;
    };
    if world.get_resource::<Prefabs>().and_then(|p| p.get(prefab)).is_some_and(prefab_global_broadcast) {
        world.commands().entity(e).insert(super::groups::GlobalBroadcast);
    }
}

/// The prefab's serialized `globalBroadcast`: spawned (the hook above) and restored (`saved::spawn`) entities start with it.
pub fn prefab_global_broadcast(info: &crate::truth::PrefabInfo) -> bool {
    info.global_broadcast.is_some()
}

/// port: BaseEntity.UpdateNetworkGroup — global broadcast: its global group; a parent ref that no
/// longer resolves: retry in 2 s (not while the save loads); an inheriting child: its parent's group;
/// limited: Limbo; else the base's grid cell (`BaseNetworkable.UpdateNetworkGroup`). Each switch sends
/// `GroupChange` (once spawned) and moves the children (`OnNetworkGroupChange`). An unspawned entity
/// (no group yet) takes its first group here (`spawn::create_prefab_with`). Spawned players
/// (`player::update_network_group`) and held entities (`held`: ours keeps a limited one in Limbo,
/// vanilla in its owner's group behind `ShouldNetworkTo`) are not this path's.
/// port: BaseNetworkable.UpdateNetworkGroup
#[crate::probe::hit]
pub fn update_world_entity_group(world: &mut World, e: Entity) {
    update_group(world, e, false);
}

fn update_group(world: &mut World, e: Entity, unparented: bool) {
    super::network::group_update_ran(world, e);
    let Some(net) = world.get::<Networkable>(e) else {
        return;
    };
    let held = !unparented && super::held::owner_player(world, e).is_some();
    if net.group.is_some() && (held || world.get::<super::player::Player>(e).is_some()) {
        return;
    }
    if world.get::<super::groups::GlobalBroadcast>(e).is_some() {
        let group = global_group(world, e);
        switch_and_send(world, e, group);
        return;
    }
    let inherits = inherits_network_group(world, e);
    let parent = super::networkable_port::get_parent_entity(world, e).filter(|_| !unparented);
    if parent.is_none() && !unparented && parent_ref_set(world, e) && inherits {
        if !world.contains_resource::<crate::stability::LoadingSave>() {
            tracing::warn!("UpdateNetworkGroup: Missing parent entity {:?}", world.get::<Networkable>(e).map(|n| n.id));
            retry_missing_parent(world, e);
        }
    } else if let Some(p) = parent.filter(|&p| inherits && super::networkable_port::should_children_inherit_network_group(world, p)) {
        if let Some(group) = world.get::<Networkable>(p).and_then(|n| n.group) {
            switch_and_send(world, e, group);
        }
    } else if world.get::<LimitNetworking>(e).is_some() {
        switch_and_send(world, e, super::visibility::LIMBO_GROUP);
    } else if let Some(group) = try_get_room_group(world, e) {
        switch_and_send(world, e, group);
    } else {
        let group = if unparented { kill_group(world, e) } else { grid_group(world, e) };
        switch_and_send(world, e, group);
    }
}

/// `DoServerDestroy`'s `SetParent(null, true)`: `UpdateNetworkGroup` with `parentEntity` cleared. A shown
/// held item goes from its owner's cell to the one of its own `networkRange` (a planner's is Small). A
/// player regroups to its cell too: one killed away from its viewers' cells (a dead player kicked at
/// the origin) leaves them with one EntityDestroy, its Kill pair going to the new cell.
pub fn kill_regroup(world: &mut World, e: Entity) {
    if world.get::<super::player::Player>(e).is_some() {
        super::player::update_network_group(world, e);
    } else {
        update_group(world, e, true);
    }
}

/// `UpdateNetworkGroup`'s `Invoke(UpdateNetworkGroup, 2f)` for a missing parent.
const MISSING_PARENT_RETRY: f32 = 2.0;

/// `Invoke(UpdateNetworkGroup, 2f); isCallingUpdateNetworkGroup = true`: the queued invoke (handler's
/// for a lockstep sender, else the ticker's) moves to 2 s; none queued, it is added.
fn retry_missing_parent(world: &mut World, e: Entity) {
    if super::invoke_handler::is_invoking(world, e, crate::npc::poses::NPT) {
        super::invoke_handler::invoke_randomized(world, e, super::position_net::UPDATE_NETWORK_GROUP, MISSING_PARENT_RETRY, -1.0, 0.0);
        super::network::set_calling_invoked(world, e);
    } else {
        let now = world.resource::<crate::sim::SimTime>().seconds();
        let at = crate::clocks::grid::invoke_at(world, MISSING_PARENT_RETRY).unwrap_or(now + MISSING_PARENT_RETRY);
        world.entity_mut(e).insert(super::network::PendingGroupUpdate { at: Some(at), calling: true });
    }
}

/// A lockstep sender's `UpdateNetworkGroup` invoke firing: vanilla's for a parented, inheriting sender
/// (its missing-parent retry, or its parent's group); otherwise only the flag.
pub(super) fn run_handler_invoke(world: &mut World, e: Entity) {
    if parent_ref_set(world, e) && inherits_network_group(world, e) {
        update_world_entity_group(world, e);
    } else if world.get::<super::player::Player>(e).is_some() {
        super::player::update_network_group(world, e);
    } else {
        // TODO(exact): the regroup itself (ours regroups per frame / puppet pins; research/navwire-handover.md)
        super::network::group_update_ran(world, e);
    }
}

/// `net.SwitchGroup(group)` (with `OnNetworkGroupChange`'s children), then `SendNetworkGroupChange`.
fn switch_and_send(world: &mut World, e: Entity, group: u32) {
    let spawned = world.get::<Networkable>(e).is_some_and(|n| n.group.is_some());
    if switch_group(world, e, group) {
        if spawned {
            send_network_group_change(world, e);
        }
        children_follow(world, e, group);
    }
}

/// `parentEntity.IsSet()`: a slot child's or a restored record's parent id, resolvable or not.
fn parent_ref_set(world: &World, e: Entity) -> bool {
    world.get::<crate::base::slots::Child>(e).is_some()
        || world.get::<crate::weapons::world_object::Parented>(e).is_some()
        || world.get::<super::saved::Restored>(e).is_some_and(|r| r.0.parent.as_deref().is_some_and(|p| p.uid.0 != 0))
}

/// `BaseNetworkable.GetGlobalNetworkGroup(globalNetworkBehavior)` of `e`'s prefab.
pub fn global_group(world: &World, e: Entity) -> u32 {
    let behavior = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.global_network_behavior);
    match behavior {
        Some(1) => super::visibility::MAIN_ISLAND_GROUP,
        Some(2) => super::visibility::DEEP_SEA_GROUP,
        _ => super::visibility::GLOBAL_GROUP,
    }
}

/// port: RoomOcclusionDelivery.TryGetRoomGroup — `IsEnforcing` needs `room.occlusion` ≥ 2 (default 0,
/// the partition is not ported), so never.
#[crate::probe::hit]
fn try_get_room_group(_world: &World, _e: Entity) -> Option<u32> {
    None
}

/// port: BaseEntity.EnableGlobalBroadcast — on a change, `UpdateNetworkGroup`.
#[crate::probe::hit]
pub fn enable_global_broadcast(world: &mut World, e: Entity, wants: bool) {
    if world.get::<super::groups::GlobalBroadcast>(e).is_some() == wants {
        return;
    }
    if wants {
        world.entity_mut(e).insert(super::groups::GlobalBroadcast);
    } else {
        world.entity_mut(e).remove::<super::groups::GlobalBroadcast>();
    }
    update_world_entity_group(world, e);
}

/// `ShouldInheritNetworkGroup` overrides returning false (their `UpdateNetworkGroup` is not ported).
const OWN_GROUP_TYPES: [&str; 7] = ["BasePlayer", "Drone", "FireBall", "DroppedItem", "HelicopterDebris", "BaseCorpse", "DroppedItemContainer"];

/// port: BaseEntity.ShouldInheritNetworkGroup — and its overrides.
#[crate::probe::hit(vector = inherits_network_group_vector)]
pub fn inherits_network_group(world: &World, e: Entity) -> bool {
    let Some(p) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else {
        return true;
    };
    if p.is("CargoShipContainer") {
        return crate::events::cargo::crane::container::should_inherit_network_group();
    }
    // CCTV_RC.isOnCargoShip
    if p.is("CCTV_RC") && on_cargo_ship(world, e) {
        return false;
    }
    !OWN_GROUP_TYPES.iter().any(|t| p.is(t))
}

/// `GetComponentInParent<CargoShip>() != null`
fn on_cargo_ship(world: &World, e: Entity) -> bool {
    let up = |&e: &Entity| crate::children::parent_of(world, e);
    std::iter::successors(up(&e), up).take(8).any(|p| crate::deployable::ctx::is(world, p, "CargoShip"))
}

fn inherits_network_group_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::FromProbe;
    let e = Entity::from_probe(&mut crate::vector::Cx::new(world, v), "this")?;
    let r = inherits_network_group(world, e);
    Ok(crate::vector::ret_json(world, Some(crate::probe::V::Bool(r))))
}

/// port: BaseNetworkable.OnNetworkGroupChange — children (slot children, template children such
/// as a boat's seats, restored records parented to it) inherit the new group: `net.SwitchGroup`,
/// no `GroupChange`; in `children` order. A child that doesn't inherit (or under a parent whose children
/// don't) runs its own `UpdateNetworkGroup`.
#[crate::probe::hit]
fn children_follow(world: &mut World, e: Entity, group: u32) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else {
        return;
    };
    let mut kids: Vec<(super::NetId, Entity)> = crate::base::slots::children_of(world, id)
        .into_iter()
        .filter_map(|c| Some((world.get::<Networkable>(c)?.id, c)))
        .collect();
    type Loose = (Without<crate::weapons::world_object::Parented>, Without<crate::base::slots::Child>);
    let parented: Vec<_> = super::net_cached::with_query::<(Entity, &Networkable, &crate::weapons::world_object::Parented), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, _, p)| p.parent == e).map(|(c, n, _)| (n.id, c)).collect()
    });
    let restored: Vec<_> = super::net_cached::with_query::<(Entity, &Networkable, &super::saved::Restored), Loose, _>(world, |q, w| {
        q.iter(w).filter(|(_, _, r)| r.0.parent.as_deref().is_some_and(|p| p.uid.0 == id.0)).map(|(c, n, _)| (n.id, c)).collect()
    });
    kids.extend(parented);
    kids.extend(restored);
    let kids = crate::children::links::in_add_order(world, e, kids.into_iter().map(|(_, c)| c));
    let children_inherit = super::networkable_port::should_children_inherit_network_group(world, e);
    for child in kids {
        if world.get::<super::world_item::WorldItem>(child).is_some() {
            continue;
        }
        if inherits_network_group(world, child) && children_inherit {
            if switch_group(world, child, group) {
                children_follow(world, child, group);
            }
        } else {
            update_world_entity_group(world, child);
        }
    }
}
