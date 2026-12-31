//! `+rsf.physx.thrown 1` without `+rsf.physx`: thrown bodies (`thrown`) are the scene's only bodies. Items, cars,
//! rides, boats and saved bodies stay as they are without PhysX; the entities' colliders are kinematic or static.

use bevy_ecs::prelude::*;

use super::{PhysxBody, Scene, bodies, cells, entity_actors, ids, thrown};
use crate::config::ServerConfig;
use crate::entity::net_cached::with_query;

/// Whether only thrown bodies are PhysX's.
pub fn on(world: &World) -> bool {
    world.get_resource::<ServerConfig>().is_some_and(|c| c.physx_thrown && !c.physx)
}

/// The scene and every entity's colliders, at server start: the first throw finds them made.
pub fn boot(world: &mut World) {
    if on(world) {
        let started = std::time::Instant::now();
        if ensure(world) {
            tracing::info!("physx: thrown bodies, scene made in {:.2} s", started.elapsed().as_secs_f32());
        }
    }
}

/// False when PhysX failed and is now off: the thrown bodies fly on as spheres.
fn ensure(world: &mut World) -> bool {
    if world.get_non_send::<Scene>().is_some() {
        return true;
    }
    if super::try_init(world) {
        entity_actors::sync_entities(world);
        return true;
    }
    let waiting: Vec<Entity> = world.query_filtered::<Entity, With<PhysxBody>>().iter(world).collect();
    for e in waiting {
        world.entity_mut(e).remove::<PhysxBody>();
    }
    false
}

/// `simulate` for the thrown bodies alone; nothing to do while none moves.
/// TODO(exact): a resting body stays when what it lies on goes, until something is thrown
pub fn simulate(world: &mut World, now: f32) {
    let awake = |b: &PhysxBody| matches!(b, PhysxBody::Pending { .. } | PhysxBody::Live { asleep: false, .. });
    if !with_query::<&PhysxBody, (), _>(world, |q, world| q.iter(world).any(awake)) {
        if world.get_non_send::<Scene>().is_some_and(|s| !s.bodies.is_empty()) {
            bodies::remove_gone(world);
        }
        return;
    }
    if !ensure(world) {
        return;
    }
    bodies::remove_gone(world);
    cells::load_around_bodies(world);
    bodies::add_pending(world, now);
    entity_actors::sync_entities(world);
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.world.step(crate::item_physics::FIXED_DT);
        ids::keep_apart(&mut s.world);
    }
    bodies::write_back(world, now);
    let reports = world.get_non_send_mut::<Scene>().map(|mut s| s.world.reports()).unwrap_or_default();
    thrown::on_reports(world, &reports);
}
