//! The server's `rsf_antihack::Env`: what AntiHack asks about entity colliders that the physics
//! world does not carry — their `Collider.excludeLayers`, from the collider library — and the
//! baked terrain-ignore volumes.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::layers::Layer;
use rsf_physics::library::ColliderLibrary;
use rsf_physics::shape::Owner;

use super::Networkable;
use crate::physics::Physics;

pub struct ServerEnv {
    library: Arc<ColliderLibrary>,
    world: Arc<rsf_physics::PhysicsWorld>,
    /// Owners whose prefab has any excluded layers, and that prefab.
    excluding: HashMap<Owner, u32>,
}

impl ServerEnv {
    /// A snapshot of the world's excluding entities, for one AntiHack frame.
    pub fn snapshot(world: &mut World) -> Self {
        let library = world.resource::<Physics>().library.clone();
        let physics = world.resource::<Physics>().world.clone();
        let excluding = world
            .query::<&Networkable>()
            .iter(world)
            .filter(|n| library.has_excludes(n.prefab_id))
            .map(|n| (super::colliders::owner(n.id), n.prefab_id))
            .collect();
        Self { library, world: physics, excluding }
    }
}

/// `TerrainCollision.IgnoreRadius`.
const IGNORE_RADIUS: f32 = 0.01;

impl rsf_antihack::env::Env for ServerEnv {
    fn collider_excludes(&self, owner: Owner, layer: Layer, layers: i32) -> bool {
        self.excluding
            .get(&owner)
            .is_some_and(|&prefab| self.library.excludes(prefab, layer, layers))
    }

    fn terrain_ignore(&self, pos: rsf_physics::Vec3) -> bool {
        self.world.terrain_ignored(pos, IGNORE_RADIUS)
    }
}
