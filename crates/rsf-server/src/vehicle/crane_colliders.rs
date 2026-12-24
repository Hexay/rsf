//! A magnet crane's colliders from the bake's `.crn` sidecar (`rsf_physics::library::CranePoses`,
//! truth craneposes.json): its arm parts where vanilla's Fixed-mode Animator has them
//! `Vehicle::animator_steps` fixed steps after spawn. A crane without an entry (an older bake)
//! keeps the baked (prefab rest) pose.
//! TODO(exact): ours ports no MagnetCrane input (`PlayerServerInput`), so its synced state (arm1,
//! arm2, yaw) stays the default the trajectory records; another state's poses need the clip port.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, CranePoses, Part};

use super::Vehicle;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::physics::Physics;

/// The parts `e` has now (`posed`); `None` for a prefab without crane poses.
pub fn parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<Part>> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let poses = lib.crane_poses(id)?;
    Some(posed(world, e, lib, id, poses))
}

/// port: MagnetCrane.UpdateAnimator — prefab `id`'s parts posed by `e`'s Animator fixed steps since spawn.
#[crate::probe::hit(vector = skip("Animator pose: collider state, not entity state"))]
fn posed(world: &World, e: Entity, lib: &ColliderLibrary, id: u32, poses: &CranePoses) -> Vec<Part> {
    let step = world.get::<Vehicle>(e).map_or(0, |v| v.animator_steps);
    let all = lib.prefab(id).unwrap_or_default();
    let posed = |(i, p): (usize, &Part)| match poses.pose(i as u32, step) {
        Some(chain) => Part { chain: chain.to_vec(), ..p.clone() },
        None => p.clone(),
    };
    all.iter().enumerate().map(posed).collect()
}

/// The Fixed-mode Animator's step, after the fixed step's VehicleFixedUpdates
/// (`MagnetCrane.ServerInit`: `AnimatorUpdateMode.Fixed`): each crane counts it, in net id order,
/// and its colliders follow when a part's pose changes. Gotcha: Unity runs a frame's fixed steps
/// before its Update (where a spawn command lands), ours after Inbound, so a crane created this
/// frame skips them. TODO(exact): a spawn from vanilla's FixedUpdate before FixedUpdateCycle counts there.
pub fn animator_step(world: &mut World) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return };
    let frame = world.resource::<crate::sim::SimTime>().frame;
    let mut cranes: Vec<(u64, Entity, u32)> = with_query::<(Entity, &Networkable), With<Vehicle>, _>(world, |q, w| {
        q.iter(w).filter(|(_, n)| n.creation_frame != frame).map(|(e, n)| (n.id.0, e, n.prefab_id)).collect()
    });
    cranes.retain(|c| phys.library.crane_poses(c.2).is_some());
    cranes.sort_unstable_by_key(|c| c.0);
    for (_, e, id) in cranes {
        let Some(mut v) = world.get_mut::<Vehicle>(e) else { continue };
        v.animator_steps = v.animator_steps.saturating_add(1);
        let step = v.animator_steps;
        if phys.library.crane_poses(id).is_some_and(|p| p.moves_at(step)) {
            crate::entity::colliders::move_colliders(world, e);
            #[cfg(feature = "physx")]
            super::crane_body::pose_arm(world, e, &phys.library, id, step);
        }
    }
}
