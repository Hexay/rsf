//! An entity as a trigger host: the [`HostFrame`] its prefab's TriggerDump records are placed by.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::Networkable;
use super::bounds::{position, prefab_scale, rotation_of, scale_of};
use crate::truth::triggers::HostFrame;

/// `e`'s pose, runtime scale and prefab root scale.
pub fn trigger_frame(world: &World, e: Entity) -> HostFrame {
    let root_scale = world.get::<Networkable>(e).map_or(Vec3::ONE, |n| prefab_scale(world, n.prefab_id));
    HostFrame { pos: position(world, e).unwrap_or_default(), rot: rotation_of(world, e), scale: scale_of(world, e), root_scale }
}
