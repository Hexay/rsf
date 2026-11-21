//! `RadiationSphere` (an oil rig's `oil_rig_radiation`): when its radiation started — a crate hack
//! nearby starts it, the rig's puzzle reset stops it. UpdateRadiation is cadence only
//! (`determinism::start` TABLE; a fresh sphere's in `server_init`): the prefab's trigger is
//! inactive (`GetComponentsInChildren` skips it) and `RadiationLights` is empty, so the curve
//! reaches nothing.

use bevy_ecs::prelude::*;

use crate::entity::{Networkable, Transform};
use crate::truth::Prefabs;

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RadiationSphere {
    /// 0 = stopped.
    pub time_started: f32,
}

/// port: RadiationSphere.ServerInit — its state and `InvokeRandomized(UpdateRadiation, 5, 5, 0.5)`
/// (a restored sphere's comes from the start list: no handler exists at load).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(n) = world.get::<Networkable>(e) else { return };
    if world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|i| i.is("RadiationSphere")) {
        world.entity_mut(e).insert(RadiationSphere::default());
        crate::entity::invoke_handler::invoke_randomized(world, e, "RadiationSphere.UpdateRadiation", 5.0, 5.0, 0.5);
    }
}

/// port: RadiationSphere.OnPuzzleReset → StopRadation
#[crate::probe::hit]
pub fn on_puzzle_reset(world: &mut World, e: Entity) {
    if let Some(mut s) = world.get_mut::<RadiationSphere>(e) {
        s.time_started = 0.0;
    }
}

/// port: RadiationSphere.RestartRadiation
#[crate::probe::hit]
pub fn restart_radiation(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    if let Some(mut s) = world.get_mut::<RadiationSphere>(e) {
        s.time_started = now;
    }
}

/// port: BaseEntity.BroadcastEntityMessage(string,float,int) — `("HackingStarted", 20, 257)` →RadiationSphere's
/// OnEntityMessage → RestartRadiation.
#[crate::probe::hit]
pub fn hacking_started(world: &mut World, from: Entity) {
    let Some(at) = world.get::<Transform>(from).map(|t| t.position) else { return };
    let now = crate::determinism::start::time(world);
    for e in crate::weapons::explosive::radius::vis_entities(world, at.into(), 20.0, 257) {
        if let Some(mut s) = world.get_mut::<RadiationSphere>(e) {
            s.time_started = now;
        }
    }
}
