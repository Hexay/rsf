//! `EnvSync`'s periodic network update: the environment snapshot (`dateTime`, `engineTime`) goes
//! out every 5 s, which also expires its network cache.

use bevy_ecs::prelude::*;

use crate::entity::invoke::Invoke;
use crate::entity::{NetworkDirty, Networkable, invoke_lockstep};

pub const UPDATE_NETWORK: &str = "EnvSync.UpdateNetwork";
pub const PERIOD: f32 = 5.0;

fn is_env_sync(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("EnvSync"))
}

/// port: EnvSync.ServerInit — `InvokeRepeating(UpdateNetwork, 5, 5)`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if is_env_sync(world, e) {
        invoke_lockstep::invoke_repeating(world, e, Invoke::EnvSyncUpdateNetwork, PERIOD, PERIOD);
    }
}

/// port: EnvSync.UpdateNetwork — `SendNetworkUpdate`; the Nexus clock branch is not ported (no Nexus).
#[crate::probe::hit]
pub fn update_network(world: &mut World, e: Entity) {
    if world.get_entity(e).is_err() {
        return;
    }
    world.entity_mut(e).insert(NetworkDirty);
    invoke_lockstep::rearm(world, e, Invoke::EnvSyncUpdateNetwork, PERIOD);
}
