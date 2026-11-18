//! Death through the brain: `BasicAnimalFsm.OnDied` keeps the animal and triggers `DeathTrans`;
//! `State_Dead` plays the death clip and invokes `StartRagdoll` (the corpse, `animal::corpse`)
//! near its end. Not ported: the clip's root motion (the body stays where it died).

use bevy_ecs::prelude::*;
use rsf_ai::life::state::Corpse;

use super::Brain;
use crate::combat::hit::HitInfo;
use crate::sim::SimTime;

/// port: Rust.Ai.Gen2.BasicAnimalFsm.OnDied
/// (`FSMComponent.OnDied` returns false: no `Kill`.)
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity, info: &HitInfo) {
    let now = world.resource::<SimTime>().now.as_secs_f64();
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
    b.fsm.trigger(now, b.handles.death, Some(()));
}

/// port: Rust.Ai.Gen2.State_Dead.StartRagdoll
/// (invoked, or at once without a clip): the corpse, else `Kill`.
#[crate::probe::hit]
pub fn start_ragdoll(world: &mut World, e: Entity) {
    if !crate::animal::corpse::start_ragdoll(world, e) {
        crate::entity::kill::kill(world, e);
    }
}
