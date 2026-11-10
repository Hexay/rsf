//! `+rsf.physx 1` (cargo feature `physx`): dropped items are PhysX 4.1.2 rigid bodies, as
//! vanilla's are, in place of the sphere (`integrate`). One scene on the sim thread (a non-send
//! resource, made at the first step), stepped at the 16 Hz fixed step on `PhysicsClock`; statics
//! load per cell around the bodies (`cells`). Design and limits: docs/server/PHYSX.md.

mod bodies;
mod cells;
mod reference;

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::library::ColliderLibrary;

use crate::config::ServerConfig;
use crate::entity::world_item::WorldItem;

pub use bodies::launch;
pub use reference::claim as claim_reference;

/// A dropped item simulated by PhysX: its body, or the launch velocity until the next step adds it.
#[derive(Component, Debug, Clone, Copy)]
pub enum PhysxBody {
    Pending([f32; 3]),
    Live { id: u32, asleep: bool },
}

/// The scene and what feeds it.
pub struct Scene {
    world: rsf_physx::World,
    /// Item world models' colliders (`task physics:worldmodels`).
    models: ColliderLibrary,
    /// `itemid` → world model prefab id (`bodies::item_models`).
    item_models: HashMap<i32, u32>,
    cells: cells::Cells,
    /// Live body ids as of the last step (`bodies::remove_gone`).
    bodies: Vec<u32>,
}

/// Whether `+rsf.physx` is on (and the feature built).
pub fn enabled(world: &World) -> bool {
    world.get_resource::<ServerConfig>().is_some_and(|c| c.physx)
}

/// Whether `e` is a dropped item PhysX takes (a fresh `WorldItem` launch).
pub fn takes(world: &World, e: Entity) -> bool {
    enabled(world) && world.get::<WorldItem>(e).is_some()
}

fn init(world: &mut World) -> Result<(), String> {
    let cfg = world.resource::<ServerConfig>().clone();
    let colliders = cfg.colliders.clone().ok_or("rsf.physx needs rsf.colliders")?;
    let models_path = colliders.with_file_name("worldmodels.bin");
    let models = ColliderLibrary::load(&models_path).map_err(|e| format!("{}: {e}", models_path.display()))?;
    let item_models = bodies::item_models(&cfg.truth)?;
    let map = crate::physics::parse_map(&cfg.map).map_err(|e| format!("{e:?}"))?;
    let library = world.resource::<crate::physics::Physics>().library.clone();
    let mut px = rsf_physx::World::new(&rsf_physx::dropped::scene_cfg()).ok_or("PhysX scene creation failed")?;
    let cells = cells::Cells::new(&map, library, &mut px)?;
    tracing::info!("physx: scene up ({} world models, {} item models)", models.prefab_count(), item_models.len());
    world.insert_non_send(Scene { world: px, models, item_models, cells, bodies: Vec::new() });
    Ok(())
}

/// One fixed step ending at physics time `now`: new bodies in, gone ones out, the statics
/// around them loaded, the scene stepped, poses written back.
pub fn simulate(world: &mut World, now: f32) {
    let awake = |b: &PhysxBody| !matches!(b, PhysxBody::Live { asleep: true, .. });
    if !world.query::<&PhysxBody>().iter(world).any(awake) {
        bodies::remove_gone(world);
        return;
    }
    if world.get_non_send::<Scene>().is_none()
        && let Err(e) = init(world)
    {
        tracing::error!("physx: {e}; PhysX off, later drops use the sphere");
        if let Some(mut c) = world.get_resource_mut::<ServerConfig>() {
            c.physx = false;
        }
        return;
    }
    bodies::add_pending(world);
    bodies::remove_gone(world);
    cells::load_around_bodies(world);
    cells::sync_entities(world);
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.world.step(super::FIXED_DT);
    }
    bodies::write_back(world, now);
}
