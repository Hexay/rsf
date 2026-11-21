//! `BaseEntity` small state accessors and virtual defaults (BaseEntity.cs:1358-1460, 1581,
//! 2180-2197, 3072-3080, 3170, 3225, 3449-3465, 4679-4687, 4819-4833, 4982). Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::Networkable;
use super::hierarchy_port::get_parent_entity;
use crate::base::flags;
use crate::truth::Prefabs;

fn position_tick(world: &World, e: Entity) -> Option<(f32, bool)> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.position_tick
}

/// port: BaseEntity.HasFlag — every bit of `f` set.
#[crate::probe::hit]
pub fn has_flag(world: &World, e: Entity, f: i32) -> bool {
    flags::get(world, e) & f == f
}

/// port: BaseEntity.ShouldUpdateNetworkGroup — `syncPosition`. TODO(exact): overrides.
#[crate::probe::hit]
pub fn should_update_network_group(world: &World, e: Entity) -> bool {
    position_tick(world, e).is_some()
}

/// port: BaseEntity.ShouldUpdateNetworkPosition — `syncPosition`. TODO(exact): overrides.
#[crate::probe::hit]
pub fn should_update_network_position(world: &World, e: Entity) -> bool {
    position_tick(world, e).is_some()
}

/// port: BaseEntity.OnPositionalNetworkUpdate — empty on BaseEntity.
#[crate::probe::hit]
pub fn on_positional_network_update(_world: &mut World, _e: Entity) {}

/// port: BaseEntity.get_PositionTickRate — 0.1 on BaseEntity; truth's per-prefab value when dumped.
#[crate::probe::hit]
pub fn position_tick_rate(world: &World, e: Entity) -> f32 {
    position_tick(world, e).map_or(0.1, |t| t.0)
}

/// port: BaseEntity.get_PositionTickFixedTime — false on BaseEntity; truth's per-prefab value when dumped.
#[crate::probe::hit]
pub fn position_tick_fixed_time(world: &World, e: Entity) -> bool {
    position_tick(world, e).is_some_and(|t| t.1)
}

/// port: BaseEntity.ShouldNetworkOwnerInfo — false on BaseEntity (KeyLock: `base::lock_save`).
#[crate::probe::hit]
pub fn should_network_owner_info(_world: &World, _e: Entity) -> bool {
    false
}

/// port: BaseEntity.get_OwnerID
#[crate::probe::hit]
pub fn owner_id(world: &World, e: Entity) -> u64 {
    crate::deployable::signs::access::owner(world, e)
}

/// port: BaseEntity.set_OwnerID
#[crate::probe::hit]
pub fn set_owner_id(world: &mut World, e: Entity, id: u64) {
    crate::deployable::signs::access::set_owner(world, e, id);
}

/// port: BaseEntity.GetEntity — itself.
#[crate::probe::hit]
pub fn get_entity(_world: &World, e: Entity) -> Entity {
    e
}

/// port: BaseEntity.CanBeLooted — not while transferring. TODO(exact): overrides.
#[crate::probe::hit]
pub fn can_be_looted(world: &World, e: Entity, _player: Entity) -> bool {
    !super::flags_port::is_transferring(world, e)
}

/// `BaseEntity.Weight`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct Weight(pub f32);

/// port: BaseEntity.get_Weight
#[crate::probe::hit]
pub fn weight(world: &World, e: Entity) -> f32 {
    world.get::<Weight>(e).map_or(0.0, |w| w.0)
}

/// port: BaseEntity.set_Weight
#[crate::probe::hit]
pub fn set_weight(world: &mut World, e: Entity, w: f32) {
    world.entity_mut(e).insert(Weight(w));
}

/// `BaseEntity.IsForceUpdatingTriggers`.
#[derive(Component, Debug, Clone, Copy)]
pub struct ForceUpdatingTriggers;

/// port: BaseEntity.set_IsForceUpdatingTriggers
#[crate::probe::hit]
pub fn set_is_force_updating_triggers(world: &mut World, e: Entity, on: bool) {
    if on {
        world.entity_mut(e).insert(ForceUpdatingTriggers);
    } else {
        world.entity_mut(e).remove::<ForceUpdatingTriggers>();
    }
}

/// port: BaseEntity.GetMovementModify — the strongest `TriggerMovement` drag among its triggers.
/// TODO(exact): ours has no `TriggerMovement` (`movementModify.drag`, `GetMovementScale`): 0.
#[crate::probe::hit]
pub fn get_movement_modify(world: &World, e: Entity) -> f32 {
    let Some(list) = world.get::<super::trigger_port::EntityTriggers>(e) else { return 0.0 };
    let movement_drag = |_t: Entity| -> Option<f32> { None };
    list.0.iter().filter_map(|&t| movement_drag(t)).fold(0.0, f32::max)
}

/// port: BaseEntity.HasParentBoat — the first PlayerBoat or Tugboat up the parents.
#[crate::probe::hit]
pub fn has_parent_boat(world: &World, e: Entity) -> Option<Entity> {
    let mut at = get_parent_entity(world, e);
    // gotcha: bounded, so a parent cycle can't hang
    for _ in 0..64 {
        let p = at?;
        let is_boat = world
            .get::<Networkable>(p)
            .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
            .is_some_and(|i| i.is("PlayerBoat") || i.is("Tugboat"));
        if is_boat {
            return Some(p);
        }
        at = get_parent_entity(world, p);
    }
    None
}

/// port: BaseEntity.IsVisibleAndCanSee(Vector3,Single) — `guards::is_visible_and_can_see` with a range.
#[crate::probe::hit]
pub fn is_visible_and_can_see_within(world: &World, e: Entity, position: PVec3, max_distance: f32) -> bool {
    use super::guards::{can_see, visible_from};
    [super::bounds::center_point(world, e), super::bounds::closest_point(world, e, position)]
        .into_iter()
        .any(|t| visible_from(world, e, position, t, max_distance) && can_see(world, e, t, position))
}

/// port: BaseEntity.PostMapEntitySpawn — empty on BaseEntity.
#[crate::probe::hit]
pub fn post_map_entity_spawn(_world: &mut World, _e: Entity) {}

/// port: BaseEntity.SetVelocity — the rigidbody's `linearVelocity`. TODO(exact): ours keeps
/// managed rigidbodies per system (`item_physics`, `weapons::flight`); none set here.
#[crate::probe::hit]
pub fn set_velocity(_world: &mut World, _e: Entity, _velocity: PVec3) {}

/// port: BaseEntity.SetAngularVelocity — TODO(exact): as `set_velocity`.
#[crate::probe::hit]
pub fn set_angular_velocity(_world: &mut World, _e: Entity, _velocity: PVec3) {}
