//! A reactive target's colliders from the bake's `.targ` sidecar (`rsf_physics::library::TargetPoses`,
//! truth targetposes.json): `movableColliderRoot`'s parts upright while On, knocked down otherwise.
//! Targets without an entry (an older bake) keep the baked (prefab rest) pose.
//! TODO `movablePlayerForceTrigger`'s SetActive (a trigger ours doesn't bake per state).

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part};

use crate::base::flags::{self, ON};
use crate::entity::Networkable;

/// port: ReactiveTarget.SetCollidersUpright
/// port: ReactiveTarget.SetCollidersKnockedDown — the parts `e` has now, posed for its flags;
/// `None` for a prefab without target poses.
#[crate::probe::hit(vector = skip("Transform.localEulerAngles: collider state, not entity state"))]
pub fn parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<Part>> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let poses = lib.target_poses(id)?;
    let knocked = flags::get(world, e) & ON == 0;
    let all = lib.prefab(id).unwrap_or_default();
    let posed = |(i, p): (usize, &Part)| match poses.pose(i as u32, knocked) {
        Some(chain) => Part { chain: chain.to_vec(), ..p.clone() },
        None => p.clone(),
    };
    Some(all.iter().enumerate().map(posed).collect())
}

/// port: ReactiveTarget.OnFlagsChanged — On toggled: its colliders follow (`parts`).
#[crate::probe::hit(vector = skip("Transform.localEulerAngles: collider state, not entity state"))]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if (old ^ new) & ON == 0 {
        return;
    }
    let posed = world.get_resource::<crate::physics::Physics>().is_some_and(|p| {
        world.get::<Networkable>(e).is_some_and(|n| p.library.target_poses(n.prefab_id).is_some())
    });
    if posed {
        crate::entity::colliders::move_colliders(world, e);
    }
}
