//! An entity as a trigger host: the [`HostFrame`] its prefab's TriggerDump records are placed by.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::Networkable;
use super::bounds::{position, rotation_of, scale_of};
use crate::truth::Prefabs;
use crate::truth::triggers::HostFrame;

/// `e`'s pose, runtime scale and its prefab's dumped `$rootScale` (one for a prefab without
/// components, which has no trigger records).
pub fn trigger_frame(world: &World, e: Entity) -> HostFrame {
    let root_scale = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map_or(Vec3::ONE, |p| p.components.root_scale);
    HostFrame { pos: position(world, e).unwrap_or_default(), rot: rotation_of(world, e), scale: scale_of(world, e), root_scale }
}
