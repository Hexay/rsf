//! A boat building station's netting and umbrella colliders: which are there in edit mode, which outside it.

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::library::{Part, PartShape};

use super::boat_station::is_station;
use super::ctx;
use crate::base::flags::ON;
use crate::physics::Physics;

/// Which of a station's colliders are active, as the prefab's `EntityFlag_Toggle` and `ServerInit` /
/// `FinishBuilding` set it.
pub fn keep(world: &World, e: Entity) -> Option<impl Fn(&Part) -> bool + use<>> {
    if !world.contains_resource::<crate::truth::Prefabs>() || !is_station(world, e) {
        return None;
    }
    let library = &world.get_resource::<Physics>()?.library;
    let parts = library.prefab(world.get::<crate::entity::Networkable>(e)?.prefab_id).unwrap_or_default();
    Some(active(parts, ctx::has(world, e, ON)))
}

/// While `On` the netting (the only collider on the Terrain layer) and `Umbrella_Collision_Open`, else
/// `Umbrella_Collision_Closed`.
pub fn active(parts: &[Part], editing: bool) -> impl Fn(&Part) -> bool + use<> {
    let folded = umbrellas(parts).map(|[open, closed]| if editing { closed } else { open });
    move |p: &Part| (editing || p.layer != layer::TERRAIN) && (folded.is_none() || default_mesh(p) != folded)
}

/// The meshes of `Umbrella_Collision_Open` and `_Closed`. Gotcha: parts carry no names; the library keeps the
/// prefab's order, in which the station's rig is the Default layer's first mesh and these the next two.
pub fn umbrellas(parts: &[Part]) -> Option<[u32; 2]> {
    let mut meshes = parts.iter().filter_map(default_mesh).skip(1);
    Some([meshes.next()?, meshes.next()?])
}

fn default_mesh(p: &Part) -> Option<u32> {
    match p.shape {
        PartShape::Mesh { mesh, .. } if p.layer == layer::DEFAULT => Some(mesh),
        _ => None,
    }
}

pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if (old ^ new) & ON != 0 && is_station(world, e) {
        crate::entity::colliders::move_colliders(world, e);
    }
}
