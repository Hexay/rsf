//! `UpdateNetworkGroup` for world entities (players: `player::update_network_group`).

use bevy_ecs::prelude::*;

use super::groups::switch_group;
use super::network::send_network_group_change;
use super::saved::LimitNetworking;
use super::visibility::{NetworkRange, VisibilityGrid};
use super::{Networkable, Transform};
use crate::truth::Prefabs;
use crate::world::WorldInfo;

/// The grid cell of `e`'s position at its prefab's `networkRange`.
pub fn grid_group(world: &World, e: Entity) -> u32 {
    let pos = world.get::<Transform>(e).map_or(crate::math::Vec3::ZERO, |t| t.position);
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
    if world.get_resource::<Prefabs>().and_then(|p| p.get(prefab)).is_some_and(|i| i.global_broadcast.is_some()) {
        world.commands().entity(e).insert(super::groups::GlobalBroadcast);
    }
}

/// port: BaseNetworkable.UpdateNetworkGroup — a root, unlimited entity in a grid cell moves to
/// its position's cell (`GroupChange` to the new cell, `EntityDestroy` to viewers that lose it).
/// Parented, limited (Limbo) and special-group entities keep theirs.
#[crate::probe::hit]
pub fn update_world_entity_group(world: &mut World, e: Entity) {
    super::network::group_update_ran(world, e);
    let Some(net) = world.get::<Networkable>(e) else {
        return;
    };
    let Some(old) = net.group else { return };
    if world.resource::<VisibilityGrid>().is_special(old)
        || world.get::<LimitNetworking>(e).is_some()
        || world.get::<super::player::Player>(e).is_some()
        || world.get::<crate::base::slots::Child>(e).is_some()
        || super::held::owner_player(world, e).is_some()
    {
        return;
    }
    let group = grid_group(world, e);
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
        children_follow(world, e, group);
    }
}

/// port: BaseEntity.EnableGlobalBroadcast — on a change, `UpdateNetworkGroup`: the global group,
/// or back to its cell; children follow.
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
    let group = if wants { super::visibility::GLOBAL_GROUP } else { grid_group(world, e) };
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
        children_follow(world, e, group);
    }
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
    !OWN_GROUP_TYPES.iter().any(|t| p.is(t))
}

fn inherits_network_group_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::FromProbe;
    let e = Entity::from_probe(&mut crate::vector::Cx::new(world, v), "this")?;
    let r = inherits_network_group(world, e);
    Ok(crate::vector::ret_json(world, Some(crate::probe::V::Bool(r))))
}

/// port: BaseNetworkable.OnNetworkGroupChange — children (slot children, template children such
/// as a boat's seats, restored records parented to it) inherit the new group: `net.SwitchGroup`,
/// no `GroupChange`; in net id order.
#[crate::probe::hit]
fn children_follow(world: &mut World, e: Entity, group: u32) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else {
        return;
    };
    let mut kids: Vec<(super::NetId, Entity)> = crate::base::slots::children_of(world, id)
        .into_iter()
        .filter_map(|c| Some((world.get::<Networkable>(c)?.id, c)))
        .collect();
    let parented = world.query::<(Entity, &Networkable, &crate::weapons::world_object::Parented)>().iter(world).filter(|(_, _, p)| p.parent == e).map(|(c, n, _)| (n.id, c)).collect::<Vec<_>>();
    let restored = world
        .query_filtered::<(Entity, &Networkable, &super::saved::Restored), (Without<crate::weapons::world_object::Parented>, Without<crate::base::slots::Child>)>()
        .iter(world)
        .filter(|(_, _, r)| r.0.parent.as_deref().is_some_and(|p| p.uid.0 == id.0))
        .map(|(c, n, _)| (n.id, c))
        .collect::<Vec<_>>();
    kids.extend(parented);
    kids.extend(restored);
    kids.sort_by_key(|(n, _)| *n);
    kids.dedup_by_key(|(n, _)| *n);
    for (_, child) in kids {
        if inherits_network_group(world, child) &&world.get::<super::world_item::WorldItem>(child).is_none() && switch_group(world, child, group) {
            children_follow(world, child, group);
        }
    }
}
