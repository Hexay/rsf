//! The server's `rsf_antihack::Env`: what AntiHack asks about entity colliders that the physics
//! world does not carry — their `Collider.excludeLayers`, from the collider library, and
//! `ShouldUseCastNoClipChecks` — and the baked terrain-ignore volumes.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::layers::Layer;
use rsf_physics::library::ColliderLibrary;
use rsf_physics::shape::Owner;
use rustc_hash::FxHashMap;

use super::Networkable;
use super::cast_noclip::Casting;
use super::net_cached::net_cached;
use crate::physics::Physics;

pub struct ServerEnv {
    library: Arc<ColliderLibrary>,
    world: Arc<rsf_physics::PhysicsWorld>,
    /// Owners whose prefab has any excluded layers, and that prefab.
    excluding: Arc<Excluding>,
    /// Owners whose entity uses cast noclip checks now (`super::cast_noclip`).
    casting: Casting,
}

/// `ServerEnv::excluding` with the library it was built from (kept alive: the cache key is its
/// address).
struct Excluding {
    _library: Arc<ColliderLibrary>,
    owners: FxHashMap<Owner, u32>,
}

fn excluding(world: &mut World, library: &Arc<ColliderLibrary>) -> Arc<Excluding> {
    net_cached(world, Arc::as_ptr(library) as usize, |world| Excluding {
        _library: library.clone(),
        owners: world
            .query::<&Networkable>()
            .iter(world)
            .filter(|n| library.has_excludes(n.prefab_id))
            .map(|n| (super::colliders::owner(n.id), n.prefab_id))
            .collect(),
    })
}

impl ServerEnv {
    /// A snapshot of the world's excluding and cast-checked entities, for one AntiHack frame.
    pub fn snapshot(world: &mut World) -> Self {
        let library = world.resource::<Physics>().library.clone();
        let physics = world.resource::<Physics>().world.clone();
        let excluding = excluding(world, &library);
        let casting = super::cast_noclip::casting_owners(world);
        Self { library, world: physics, excluding, casting }
    }
}

/// `TerrainCollision.IgnoreRadius`.
const IGNORE_RADIUS: f32 = 0.01;

impl rsf_antihack::env::Env for ServerEnv {
    fn collider_excludes(&self, owner: Owner, layer: Layer, layers: i32) -> bool {
        self.excluding
            .owners
            .get(&owner)
            .is_some_and(|&prefab| self.library.excludes(prefab, layer, layers))
    }

    fn terrain_ignore(&self, pos: rsf_physics::Vec3) -> bool {
        self.world.terrain_ignored(pos, IGNORE_RADIUS)
    }

    fn uses_cast_noclip_checks(&self, owner: Owner) -> bool {
        self.casting.contains(owner)
    }
}
