//! The catapult's arm as its Animator holds it: the pose per "Reload" value and the colliders under it.

use std::sync::OnceLock;

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, Trs};
use rsf_physics::{Quat, quat};

use super::Catapult;
use crate::entity::Networkable;
use crate::truth::Prefabs;
use crate::vehicle::car_body_live::under;
use crate::vehicle::conditionals::data::ModuleData;

pub(super) const ARM: &str = "Shared/Model/siege_weapon_catapult_rig/motion/pelvis/arm";

/// `ARM`'s index in a collider's levels.
pub(super) fn level() -> usize {
    ARM.split('/').count() - 1
}

/// `ARM`'s local rotation at the Animator's "Reload" value (data/catapult_arm.tsv).
fn rotation_at(reload: f32) -> Option<Quat> {
    static ARMS: OnceLock<Vec<[f32; 3]>> = OnceLock::new();
    let arms = ARMS.get_or_init(|| {
        let word = |s: &str| u32::from_str_radix(s, 16).ok().map(f32::from_bits);
        let row = |l: &str| <[f32; 3]>::try_from(l.split(' ').filter_map(word).collect::<Vec<_>>()).ok();
        include_str!("../../../data/catapult_arm.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(row).collect()
    });
    arms.iter().find(|a| a[0] == reload).map(|a| quat(a[1], 0.0, 0.0, a[2]))
}

/// `ARM`'s local rotation now.
/// TODO(exact): vanilla's pose comes with the next frame's Animator update; a shot's clip, about 1.4 s, isn't played; a
/// value outside data/catapult_arm.tsv keeps the pose before it on the Rigidbody and the prefab's in [`parts`].
pub(super) fn rotation(world: &World, e: Entity) -> Option<Quat> {
    rotation_at(world.get::<Catapult>(e).map_or(0.0, |c| c.animated))
}

/// A catapult's colliders with the arm turned. The library's are the prefab's, whose arm is all the way back.
pub fn parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<Part>> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.get_resource::<Prefabs>()?.get(id).filter(|p| p.is("Catapult"))?;
    let (at, rotation) = (level(), rotation(world, e)?);
    let colliders = &world.get_resource::<ModuleData>()?.rides.get(&id)?.prefab.colliders;
    let arm: &[Trs] = colliders.iter().find(|c| under(&c.path, ARM))?.levels.get(..=at)?;
    let turned = |p: &Part| {
        let mut p = p.clone();
        if p.chain.starts_with(arm) {
            p.chain[at].rotation = rotation;
        }
        p
    };
    Some(lib.prefab(id)?.iter().map(turned).collect())
}
