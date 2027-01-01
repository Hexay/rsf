//! An animal agent's sync of the body onto its nav pose. A fresh boot's population spawns enable
//! their agents before the default navmesh is built (nothing to bind); once it is,
//! `RustNavMeshAgent.RebindAgentsAfterNavmeshSwap` binds each (`TryBindNavmesh`) and the boot
//! frames' agent tick syncs the body to its nav pose, all before the start frame (vfresh6: boar
//! 2695 spawns at y 0x4122a341, its start-list place has 0x4124c99c). An animal instantiated
//! after the start frame binds and syncs in its `OnEnable`, before `Spawn` (det-ai-short f32).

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
        if prefab_of(world, &ai, e).is_some_and(|p| p.critter.is_none()) {
            snap(world, &mut ai, e);
        }
    }
    world.insert_resource(ai);
}

/// port: Rust.Ai.Gen2.RustNavMeshAgent.OnEnable
/// At `CreateEntity` under lockstep (the navmesh is built by the start frame): `TryBindNavmesh`,
/// then `TrySyncWorldPosWithNavPos` moves animal `e` onto its sampled nav point.
/// TODO(exact): replays' live spawns keep CreateEntity's position.
#[crate::probe::hit]
pub fn on_enable(world: &mut World, e: Entity) {
    if !world.contains_resource::<crate::rand::shared::Shared>() {
        return;
    }
    let Some(mut ai) = world.remove_resource::<Ai>() else { return };
    snap(world, &mut ai, e);
    world.insert_resource(ai);
}

/// Animal `e` of a covered class, its agent bound at the body, moved onto the agent's pose.
fn snap(world: &mut World, ai: &mut Ai, e: Entity) {
    let Some(params) = prefab_of(world, ai, e).and_then(|p| p.agent.clone()) else { return };
    let (Some(nav), Some(tf)) = (&mut ai.nav, world.get::<Transform>(e).cloned()) else { return };
    let r = tf.rotation;
    let q = crate::math::unity::euler(rsf_physics::v3(r.x, r.y, r.z));
    let mut a = Agent::new(nav.get_mut(), params, [tf.position.x, tf.position.y, tf.position.z], [q.x, q.y, q.z, q.w]);
    if a.current_poly() == 0 || !a.p.update_position {
        return;
    }
    super::agent_side::settle(world, e, &mut a);
    let p = Vec3::new(a.position[0], a.position[1], a.position[2]);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position = p;
    }
    colliders::move_colliders(world, e);
}
