//! `+rsf.physx 1` (cargo feature `physx`): dropped items are PhysX 4.1.2 rigid bodies, as
//! vanilla's are, in place of the sphere (`integrate`). One scene on the sim thread (a non-send
//! resource, made at the first step), stepped at the 16 Hz fixed step on `PhysicsClock`; statics
//! load per cell around the bodies (`cells`). Design and limits: docs/server/PHYSX.md.

mod bodies;
mod buoyancy;
pub mod car_shapes;
pub mod cars;
mod cells;
mod entity_actors;
mod grid;
mod ids;
pub mod interp;
mod kinds;
mod reference;
mod saved;
pub mod thrown;

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::library::ColliderLibrary;

use crate::config::ServerConfig;

pub use bodies::launch_spinning;
pub use reference::claim as claim_reference;

/// A body simulated by PhysX: its id, or until the next step adds it, its launch velocity and
/// angular velocity (`asleep`: a saved body at rest).
#[derive(Component, Debug, Clone, Copy)]
pub enum PhysxBody {
    Pending { v: [f32; 3], w: [f32; 3], asleep: bool },
    Live { id: u32, asleep: bool },
    /// No body could be made (no colliders): left where it is.
    Left,
}

/// The scene and what feeds it.
pub struct Scene {
    /// Gotcha: before `world`: a car's vehicle must drop first.
    pub cars: Vec<cars::CarPx>,
    pub world: rsf_physx::World,
    /// Unity's layer collision matrix (a wheel's raycast mask is its layer's row).
    collides: crate::truth::layers::Matrix,
    /// Item world models' colliders (`task physics:worldmodels`).
    models: ColliderLibrary,
    /// `itemid` → world model prefab id (`bodies::item_models`).
    item_models: HashMap<i32, Vec<(i32, u32)>>,
    cells: cells::Cells,
    /// Live body ids as of the last step (`bodies::remove_gone`).
    bodies: Vec<u32>,
}

/// Whether `+rsf.physx` is on (and the feature built).
pub fn enabled(world: &World) -> bool {
    world.get_resource::<ServerConfig>().is_some_and(|c| c.physx)
}

/// Whether PhysX takes `e`'s launch: a dropped item, bag or corpse (`kinds`).
pub fn takes(world: &World, e: Entity) -> bool {
    enabled(world) && kinds::kind(world, e).is_some()
}

fn init(world: &mut World) -> Result<(), String> {
    let cfg = world.resource::<ServerConfig>().clone();
    let colliders = cfg.colliders.clone().ok_or("rsf.physx needs rsf.colliders")?;
    // RSF_PX_WORLDMODELS: a staged bake (out/physics-stage/…) in place of the shared one
    let models_path = std::env::var_os("RSF_PX_WORLDMODELS").map_or_else(|| colliders.with_file_name("worldmodels.bin"), Into::into);
    let models = ColliderLibrary::load(&models_path).map_err(|e| format!("{}: {e}", models_path.display()))?;
    let item_models = bodies::item_models(&cfg.truth)?;
    let map = crate::physics::parse_map(&cfg.map).map_err(|e| format!("{e:?}"))?;
    let library = world.resource::<crate::physics::Physics>().library.clone();
    let collides = crate::truth::layers::load(&cfg.truth)?;
    let mut px = rsf_physx::World::new(&rsf_physx::dropped::scene_cfg(collides)).ok_or("PhysX scene creation failed")?;
    ids::keep_apart(&mut px);
    let cells = cells::Cells::new(&map, library, &mut px, &collides)?;
    tracing::info!("physx: scene up ({} world models, {} item models)", models.prefab_count(), item_models.len());
    world.insert_non_send(Scene { cars: Vec::new(), world: px, collides, models, item_models, cells, bodies: Vec::new() });
    Ok(())
}

/// One fixed step ending at physics time `now`: new bodies in, gone ones out, the statics
/// around them loaded, the scene stepped, poses written back.
pub fn simulate(world: &mut World, now: f32) {
    // vanilla's scene exists from boot: the first fixed step makes ours, whatever the save holds
    if world.get_non_send::<Scene>().is_none()
        && let Err(e) = init(world)
    {
        tracing::error!("physx: {e}; PhysX off, later drops use the sphere");
        if let Some(mut c) = world.get_resource_mut::<ServerConfig>() {
            c.physx = false;
        }
        return;
    }
    buoyancy::pinned_wakes(world);
    let awake = |b: &PhysxBody| matches!(b, PhysxBody::Pending { .. } | PhysxBody::Live { asleep: false, .. });
    if !world.query::<&PhysxBody>().iter(world).any(awake) && cars::wanted(world).is_empty() {
        bodies::remove_gone(world);
        cars::sync(world);
        entity_actors::sync_entities(world);
        return;
    }
    bodies::remove_gone(world);
    cells::load_around_bodies(world);
    bodies::adopt_saved(world);
    bodies::add_pending(world, now);
    cars::sync(world);
    entity_actors::sync_entities(world);
    cars::follow_transforms(world);
    cars::vehicle_updates(world, super::FIXED_DT);
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.world.step(super::FIXED_DT);
        ids::keep_apart(&mut s.world);
    }
    bodies::write_back(world, now);
    cars::write_back(world);
    on_touches(world);
    thrown::on_reports(world);
}

/// port: EntityCollisionMessage.OnCollisionEnter — each pair of bodies that began touching calls
/// `OnCollision` on actor 0, then actor 1, each skipped once either is destroyed; on a dropped
/// item that is `merge::on_collision`. Off in a replay with pins (`merge::fire_pinned`).
#[crate::probe::hit]
fn on_touches(world: &mut World) {
    let Some(pairs) = world.get_non_send_mut::<Scene>().map(|mut s| s.world.touches()) else { return };
    if pairs.is_empty() || (crate::populate::pinned::active(world) && !super::merge::physx_drives_pinned()) {
        return;
    }
    let mut q = world.query::<(Entity, &PhysxBody)>();
    let of: HashMap<u32, Entity> = q
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, .. } => Some((id, e)),
            _ => None,
        })
        .collect();
    for (a, b) in pairs {
        let (Some(&a), Some(&b)) = (of.get(&a), of.get(&b)) else { continue };
        for (me, hit) in [(a, b), (b, a)] {
            if world.get_entity(me).is_ok() && world.get_entity(hit).is_ok() {
                super::merge::on_collision(world, me, hit);
            }
        }
    }
}
