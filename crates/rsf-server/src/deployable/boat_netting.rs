//! A boat building station's netting collider: there only in edit mode.

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::library::Part;

use super::boat_station::is_station;
use super::ctx;
use crate::base::flags::ON;

/// Which of a station's colliders are active: its netting (the only one on the Terrain layer) while `On`, as
/// the prefab's `EntityFlag_Toggle` and `ServerInit` / `FinishBuilding` set it.
/// TODO(exact): the toggle's Umbrella_Collision_Open / _Closed; the library has both, unnamed.
pub fn keep(world: &World, e: Entity) -> Option<impl Fn(&Part) -> bool + use<>> {
    if !world.contains_resource::<crate::truth::Prefabs>() || !is_station(world, e) {
        return None;
    }
    let editing = ctx::has(world, e, ON);
    Some(move |p: &Part| editing || p.layer != layer::TERRAIN)
}

pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if (old ^ new) & ON != 0 && is_station(world, e) {
        crate::entity::colliders::move_colliders(world, e);
    }
}
