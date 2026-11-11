//! `RadiationSphere` (an oil rig's `oil_rig_radiation`): when its radiation started — a crate hack
//! nearby starts it, the rig's puzzle reset stops it. TODO: UpdateRadiation (the curve onto its
//! TriggerRadiation overrides and the alarm lights); its cadence is the start list's.

use bevy_ecs::prelude::*;

use crate::entity::{Networkable, Transform};
use crate::truth::Prefabs;

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RadiationSphere {
    /// 0 = stopped.
    pub time_started: f32,
}

/// port: RadiationSphere.ServerInit — its state.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(n) = world.get::<Networkable>(e) else { return };
    if world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|i| i.is("RadiationSphere")) {
        world.entity_mut(e).insert(RadiationSphere::default());
    }
}

/// port: RadiationSphere.OnPuzzleReset → StopRadation
#[crate::probe::hit]
pub fn on_puzzle_reset(world: &mut World, e: Entity) {
    if let Some(mut s) = world.get_mut::<RadiationSphere>(e) {
        s.time_started = 0.0;
    }
}

/// port: BaseEntity.BroadcastEntityMessage("HackingStarted", 20, 257) → RadiationSphere's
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
