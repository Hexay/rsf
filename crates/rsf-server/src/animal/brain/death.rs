//! Death through the brain: `BasicAnimalFsm.OnDied` keeps the animal and triggers `DeathTrans`;
//! `State_Dead` plays the death clip and invokes `StartRagdoll` (the corpse, `animal::corpse`)
//! near its end. Not ported: the clip's root motion (the body stays where it died).

use bevy_ecs::prelude::*;
use rsf_ai::life::state::Corpse;

use super::{Brain, Graph};
use crate::combat::hit::HitInfo;

/// port: Rust.Ai.Gen2.BasicAnimalFsm.OnDied
/// (`FSMComponent.OnDied` returns false: no `Kill`.)
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity, info: &HitInfo) {
    let now = crate::clocks::vanilla::time(world);
    let initiator = info.initiator.and_then(|a| world.get::<crate::entity::Networkable>(a)).map(|n| n.id.0);
    let Some(mut brain) = world.get_mut::<Brain>(e) else { return };
    let d = info.point_end - info.point_start;
    let len = d.length();
    let normal = if len > 1e-5 { d * (1.0 / len) } else { rsf_physics::Vec3::ZERO };
    let b = &mut *brain;
    let critter = b.is_critter();
    if let Some(p) = b.parts.as_mut().map(|p| p.get_mut()) {
        p.death_hit = Some([normal.x, normal.y, normal.z]);
        p.corpse = p.agent.as_ref().map(|a| Corpse { speed: a.desired, speeds: a.p.speeds, rotation: a.rotation });
        // a critter's agent stays: leaving Deactivate unpauses it (Warp) on the way to Dead
        if !critter {
            p.agent = None;
        }
    }
    match &mut b.fsm {
        Graph::Animal(fsm) => fsm.trigger(now, b.handles.death, Some(())),
        Graph::Predator(g) => super::predator::on_died(g, now, super::hurt::hit_of(info, initiator)),
    }
}

/// port: Rust.Ai.Gen2.State_Dead.StartRagdoll
/// (invoked, or at once without a clip): the corpse, else `Kill`.
#[crate::probe::hit]
pub fn start_ragdoll(world: &mut World, e: Entity) {
    if !crate::animal::corpse::start_ragdoll(world, e) {
        crate::entity::kill::kill(world, e);
    }
}
