//! `MagnetCrane.UpdateParams`: a crane's snapshot goes out every 0.1 s, driven or idle.

use bevy_ecs::prelude::*;

use crate::entity::invoke::Invoke;
use crate::entity::{NetworkDirty, Networkable, invoke_lockstep};

pub const UPDATE_PARAMS: &str = "MagnetCrane.UpdateParams";
pub const PERIOD: f32 = 0.1;

fn is_crane(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("MagnetCrane"))
}

/// port: MagnetCrane.ServerInit — `InvokeRepeating(UpdateParams, 0, 0.1)`; a pinned crane's
/// (`populate::pin_live`) stands in for its ServerInit before the window.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if is_crane(world, e) {
        let delay = invoke_lockstep::saved_delay(world, e, UPDATE_PARAMS).unwrap_or(0.0);
        invoke_lockstep::invoke_repeating(world, e, Invoke::CraneUpdateParams, delay, PERIOD);
    }
}

/// port: MagnetCrane.UpdateParams — `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn update_params(world: &mut World, e: Entity) {
    if world.get_entity(e).is_err() {
        return;
    }
    world.entity_mut(e).insert(NetworkDirty);
    invoke_lockstep::rearm(world, e, Invoke::CraneUpdateParams, PERIOD);
}
