//! port: BaseEntity.BroadcastEntityMessage → the receivers' `OnEntityMessage`. Ours' other
//! broadcasts (excavator engine, `HackingStarted`) keep their own call sites.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3};

use super::{NetId, NetIndex, Transform};
use crate::physics::Physics;

/// `BroadcastEntityMessage`'s default `layerMask`.
pub const MESSAGE_MASK: i32 = 1_218_652_417;

/// port: Vis.Entities(Vector3,float,List<T>,int,QueryTriggerInteraction) with its default `QueryTriggerInteraction.Collide` — trigger colliders
/// count; owners once each, by net id (the overlap order is not Unity's).
#[crate::probe::hit]
pub fn vis_entities_collide(world: &World, pos: Vec3, radius: f32, mask: i32) -> Vec<Entity> {
    let filter = QueryFilter { hit_triggers: true, ..QueryFilter::mask(mask) };
    let mut ids = world.resource::<Physics>().world.overlap_owners(&rsf_physics::Volume::Sphere { center: pos, radius }, &filter);
    ids.sort_unstable();
    ids.dedup();
    let index = &world.resource::<NetIndex>().0;
    ids.into_iter().filter_map(|id| index.get(&NetId(id)).copied()).collect()
}

/// port: BaseEntity.BroadcastEntityMessage — TODO the other receivers (Door, LightListener,
/// DummySwitch, NPCFarmAccess, PlayerHelicopter, PatrolHelicopter, CH47ReinforcementListener).
#[crate::probe::port(this = from)]
pub fn broadcast_entity_message(world: &mut World, from: Entity, msg: &str, radius: f32) {
    let Some(at) = world.get::<Transform>(from).map(|t| Vec3::from(t.position)) else { return };
    for e in vis_entities_collide(world, at, radius, MESSAGE_MASK) {
        if crate::deployable::ctx::is(world, e, "VehicleSpawner") {
            crate::vehicle::spawner::on_entity_message(world, e, from, msg);
        }
    }
}
