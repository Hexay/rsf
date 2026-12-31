//! An MLRS's launcher in the PhysX scene: its colliders turn with the rotators (siege-overlap-v1: vehicles spawned into one).

use bevy_ecs::prelude::*;
use rsf_physics::Aabb;

use super::physx_player_boat::{FIXED, one_scene};
use crate::entity::colliders::EntityColliders;
use crate::item_physics::physx::Scene;
use crate::math::Vec3;
use crate::physics::Physics;

const MLRS: &str = "assets/content/vehicles/mlrs/mlrs.entity.prefab";

/// The bounds of `e`'s solids on layer 0.
fn bounds(w: &World, e: Entity) -> Vec<Aabb> {
    let phys = w.resource::<Physics>();
    let handles = &w.get::<EntityColliders>(e).unwrap().0;
    handles.iter().filter_map(|&h| phys.world.dynamic(h)).filter(|c| c.layer == 0).map(|c| c.geom.aabb()).collect()
}

fn array(b: &Aabb) -> [f32; 6] {
    [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z]
}

fn apart(a: &[f32], b: &[f32; 6]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_launcher_turns_in_the_scene_too() {
    let lock = one_scene();
    // its rocket's speed and gravity aim it
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = true;
        c.combat = Some(c.truth.join("../../combat/26139947/combat.json"));
    });
    let w = sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(MLRS).unwrap();
    // its target is the world's middle until a player moves it
    let e = crate::entity::spawn::create_entity(w, id, Vec3::new(400.0, 60.0, -400.0), Vec3::ZERO).unwrap();
    let new = bounds(w, e);
    for i in 1..=4 {
        sim.step(FIXED * i, Vec::new());
    }
    let w = sim.world();
    let now = bounds(w, e);
    let turned = new.iter().zip(&now).filter(|(a, b)| apart(&array(a), &array(b)) > 0.1).count();
    assert!(turned >= 3, "{turned} of {} colliders turned", now.len());
    let px = &w.non_send::<Scene>().world;
    let statics: Vec<[f32; 22]> = (0..200_000).filter_map(|id| px.static_info(id)).collect();
    let missing: Vec<usize> = (0..now.len()).filter(|&k| !statics.iter().any(|s| apart(&s[13..19], &array(&now[k])) < 0.02)).collect();
    assert!(missing.is_empty(), "not in the scene: {missing:?} of {}", now.len());
    drop(sim);
    drop(lock);
}
