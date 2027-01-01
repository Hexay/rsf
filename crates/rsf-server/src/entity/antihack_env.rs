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
        owners: super::net_cached::of_prefab_ids(world, |id| library.has_excludes(id))
            .into_iter()
            .filter_map(|(id, e)| Some((super::colliders::owner(super::NetId(id)), world.get::<Networkable>(e)?.prefab_id)))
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

/// One AntiHack frame's `ServerEnv::snapshot`, taken at its first use: most frames finalize no tick.
/// Gotcha: the frame must not change anything the snapshot reads (networkables, flags, timers)
/// before its first `with_env`; until then `antihack_frame` only replaces `AntiHack`s and queues kicks.
pub struct LazyEnv(Option<ServerEnv>);

impl LazyEnv {
    pub fn new(world: &mut World) -> Self {
        super::cast_noclip::register(world);
        Self(None)
    }

    /// `antihack_hook::with_env` over the snapshot.
    pub fn with_env<R>(&mut self, world: &mut World, player: Entity, f: impl FnOnce(&dyn rsf_antihack::env::Env) -> R) -> R {
        let env = self.0.get_or_insert_with(|| ServerEnv::snapshot(world));
        super::antihack_hook::with_env(world, env, player, f)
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
