//! A fresh boot's animal poses before the start list. Vanilla's population spawns enable their
//! agents before the default navmesh is built (nothing to bind); once it is,
//! `RustNavMeshAgent.RebindAgentsAfterNavmeshSwap` binds each (`TryBindNavmesh`) and the boot
//! frames' agent tick syncs the body to its nav pose, all before the start frame (vfresh6: boar
//! 2695 spawns at y 0x4122a341, its start-list place has 0x4124c99c).

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;

use super::{Ai, prefab_of, scan};
use crate::entity::{Transform, colliders};
use crate::math::Vec3;

/// Every live (non-critter) animal of a covered class moved onto its bound agent's pose.
pub fn snap_fresh(world: &mut World) {
    let Some(mut ai) = world.remove_resource::<Ai>() else { return };
    let animals = scan::animals(world);
    for &e in animals.iter() {
        let Some(params) = prefab_of(world, &ai, e).filter(|p| p.critter.is_none()).and_then(|p| p.agent.clone()) else { continue };
        let (Some(nav), Some(tf)) = (&mut ai.nav, world.get::<Transform>(e).cloned()) else { continue };
        let r = tf.rotation;
        let q = crate::math::unity::euler(rsf_physics::v3(r.x, r.y, r.z));
        let a = Agent::new(nav.get_mut(), params, [tf.position.x, tf.position.y, tf.position.z], [q.x, q.y, q.z, q.w]);
        if a.current_poly() == 0 || !a.p.update_position {
            continue;
        }
        let p = Vec3::new(a.position[0], a.position[1], a.position[2]);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.position = p;
        }
        colliders::move_colliders(world, e);
    }
    world.insert_resource(ai);
}
