//! The scene built at server start, before anybody can join: it takes about a second. It lies here, out of every
//! system's sight, until the first fixed step takes it (`ensure_scene`), so no step sees a scene earlier than before.

use std::cell::RefCell;

use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;

use super::Scene;

thread_local! {
    // Gotcha: not a resource: the sim thread alone builds and takes it
    static READY: RefCell<Option<(WorldId, Scene)>> = const { RefCell::new(None) };
}

/// A failure is left for the first step to meet and log again.
pub fn boot(world: &mut World) {
    if !super::enabled(world) {
        super::thrown_only::boot(world);
        return;
    }
    let started = std::time::Instant::now();
    if let Ok(scene) = super::build(world) {
        tracing::info!("physx: scene made in {:.2} s", started.elapsed().as_secs_f32());
        READY.set(Some((world.id(), scene)));
    }
}

pub(super) fn take(world: &World) -> Option<Scene> {
    READY.take().filter(|(id, _)| *id == world.id()).map(|(_, scene)| scene)
}
