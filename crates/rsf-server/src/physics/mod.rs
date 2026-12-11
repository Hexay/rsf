//! The server's physics world (rsf-physics, docs/physics/PHYSICS.md): the map's terrain and static
//! prefab colliders, plus the entities' dynamic colliders (`entity::colliders`). Validation
//! queries go through `game()` — the `GamePhysics` ports.

use std::path::Path;
use std::sync::Arc;

use bevy_ecs::prelude::Resource;
use rsf_physics::game::GamePhysics;
use rsf_physics::library::ColliderLibrary;
use rsf_physics::{PhysicsWorld, Terrain};

use crate::Error;
use crate::math::Vec3;

pub mod game_overloads_port;
pub mod game_port;
pub mod map_entities;

#[derive(Resource, Clone)]
pub struct Physics {
    pub world: Arc<PhysicsWorld>,
    pub library: Arc<ColliderLibrary>,
    /// Item world models' colliders (worldmodels.bin, `task physics:worldmodels`).
    pub world_models: Arc<ColliderLibrary>,
}

impl Physics {
    /// No terrain, no colliders: every query misses. For tests that do not exercise physics.
    pub fn empty() -> Self {
        Self {
            world: Arc::new(PhysicsWorld::new(None, Vec::new())),
            library: Arc::new(ColliderLibrary::default()),
            world_models: Arc::default(),
        }
    }

    /// The map's terrain and placements, entity prefabs from `library`.
    pub fn from_map(map: &rsf_map::Map, library: ColliderLibrary) -> Result<Self, Error> {
        let (world, built) = PhysicsWorld::from_map(map, &library)?;
        tracing::info!(
            "physics: {} placements, {} with colliders, {} static colliders ({} world-generation), {} entity prefabs",
            built.placements,
            built.with_colliders,
            built.colliders,
            built.generated,
            library.prefab_count()
        );
        tracing::info!("physics: {} static triggers, {} prefab triggers (.trig sidecar)", world.static_trigger_count(), library.trigger_count());
        Ok(Self {
            world: Arc::new(world),
            library: Arc::new(library),
            world_models: Arc::default(),
        })
    }

    /// A terrain from one height layer only (synthetic test maps carry no "terrain" layer).
    pub fn terrain_only(size: u32, heights: Vec<i16>, library: ColliderLibrary) -> Self {
        let terrain = Terrain::new(size, heights.clone(), &heights);
        Self {
            world: Arc::new(PhysicsWorld::new(terrain, Vec::new())),
            library: Arc::new(library),
            world_models: Arc::default(),
        }
    }

    pub fn game(&self) -> GamePhysics<'_> {
        GamePhysics::new(&self.world)
    }

    /// port: CollectibleEntity.PreProcess (serverside: the root collider goes). A library shared
    /// already (a test's clone) is left whole.
    #[crate::probe::hit]
    pub fn server_preprocess(&mut self, prefabs: &crate::truth::Prefabs) {
        let Some(lib) = Arc::get_mut(&mut self.library) else {
            return tracing::warn!("physics: collider library shared, server preprocess skipped");
        };
        let ids: Vec<u32> = prefabs.iter().filter(|i| i.is("CollectibleEntity")).map(|i| i.id).collect();
        let n = ids.into_iter().filter(|&id| lib.remove_root_collider(id)).count();
        tracing::info!("physics: {n} CollectibleEntity root colliders removed");
    }
}

/// The `.map` again, parsed whole (physics and spawn layers need more than `WorldInfo`).
/// The dynamic pruner's `afterSync` once per fixed step due this frame (`Physics.Simulate` closes
/// each step). TODO(exact): vanilla runs each step's FixedUpdate moves before that step's sync;
/// ours runs every step's fixed systems first.
pub fn after_sync_steps(world: &mut bevy_ecs::prelude::World) {
    let steps = crate::clocks::fixed::due_steps(world);
    if let Some(phys) = world.get_resource::<Physics>() {
        (0..steps).for_each(|_| phys.world.dynamic_after_sync());
    }
}

pub fn parse_map(map_path: &Path) -> Result<rsf_map::Map, Error> {
    let bytes = std::fs::read(map_path).map_err(|e| format!("{}: {e}", map_path.display()))?;
    Ok(rsf_map::parse(&bytes).map_err(|e| format!("bad .map: {e:?}"))?)
}

/// `+rsf.colliders <path>` over `map`; a missing or foreign library fails startup (`task
/// physics:bake` writes it).
pub fn load(map: &rsf_map::Map, colliders: Option<&Path>) -> Result<Physics, Error> {
    load_with_prefabs(map, colliders, None)
}

/// `load`, the library's vine stumps removed first (`vine_colliders::remove_stumps`) when
/// `prefabs` is given, so the map-placed trees' statics lack them too.
pub fn load_with_prefabs(map: &rsf_map::Map, colliders: Option<&Path>, prefabs: Option<&crate::truth::Prefabs>) -> Result<Physics, Error> {
    let mut library = match colliders {
        Some(p) => ColliderLibrary::load(p).map_err(|e| {
            format!(
                "{}: {e} (run `task physics:bake`, or pass +rsf.colliders none)",
                p.display()
            )
        })?,
        None => {
            tracing::warn!("physics: +rsf.colliders none — terrain only, no prefab colliders");
            ColliderLibrary::default()
        }
    };
    let world_models = match colliders {
        Some(c) => {
            let p = world_models_path(c);
            ColliderLibrary::load(&p).map_err(|e| format!("{}: {e} (run `task physics:worldmodels`)", p.display()))?
        }
        None => ColliderLibrary::default(),
    };
    if let Some(prefabs) = prefabs {
        let n = crate::gather::vine_colliders::remove_stumps(&mut library, prefabs);
        tracing::info!("physics: {n} VineSwingingTree stump colliders removed");
    }
    let mut physics = terrain_or_map(map, library)?;
    physics.world_models = Arc::new(world_models);
    Ok(physics)
}

/// worldmodels.bin beside `colliders`; `RSF_PX_WORLDMODELS`: a staged bake in its place.
fn world_models_path(colliders: &Path) -> std::path::PathBuf {
    std::env::var_os("RSF_PX_WORLDMODELS").map_or_else(|| colliders.with_file_name("worldmodels.bin"), Into::into)
}

fn terrain_or_map(map: &rsf_map::Map, library: ColliderLibrary) -> Result<Physics, Error> {
    if map.layer("terrain").is_none() {
        let heights = map
            .layer("height")
            .map(|b| {
                b.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| i16::from_le_bytes(*c))
                    .collect()
            })
            .ok_or("map has no height layer")?;
        return Ok(Physics::terrain_only(map.world.size, heights, library));
    }
    Physics::from_map(map, library)
}

/// The world's pruner dump beside the collider library: `pruner.<size>.<seed>.txt` from the map's
/// `proceduralmap.<size>.<seed>.<protocol>.map` name.
pub fn tree_path(colliders: &Path, map: &Path) -> Option<std::path::PathBuf> {
    let name = map.file_name()?.to_str()?;
    let mut parts = name.split('.').skip(1);
    let (size, seed) = (parts.next()?, parts.next()?);
    Some(colliders.with_file_name(format!("pruner.{size}.{seed}.txt")))
}

/// Vanilla's static pruner tree for this world (tools/truth `PxPruner.cs`, `task physics:pruner`),
/// so casts visit statics and terrain in its order. A missing file, or one from another world
/// (under half its world leaves match), leaves terrain-first order.
pub fn attach_tree(physics: &mut Physics, path: Option<&Path>) {
    let Some(path) = path else { return };
    let Ok(text) = std::fs::read_to_string(path) else {
        tracing::info!("physics: no pruner tree at {}", path.display());
        return;
    };
    let Some(world) = Arc::get_mut(&mut physics.world) else { return };
    match world.set_static_tree(&text) {
        Ok(s) if s.matched * 2 >= s.leaves - s.skipped => tracing::info!(
            "physics: pruner tree {}: {} leaves, {} matched, {} unmatched, {} statics outside",
            path.display(), s.leaves, s.matched, s.unmatched, s.statics_outside
        ),
        Ok(s) => {
            tracing::warn!("physics: pruner tree {} is another world's ({} of {} matched)", path.display(), s.matched, s.leaves);
            world.clear_static_tree();
        }
        Err(e) => tracing::warn!("physics: pruner tree {}: {e}", path.display()),
    }
}

/// How entity colliders off a Rigidbody joined the world's pruner tree (research/physics/query-order.md).
pub fn log_tree_entities(world: &bevy_ecs::prelude::World) {
    if let Some(s) = world.get_resource::<Physics>().and_then(|p| p.world.static_tree_entities()) {
        tracing::info!(
            "physics: pruner tree entities: {} took a capture leaf, {} new proxies, {} capture leaves untaken; AABB-bounded: {} proxies, {} moves, layers {:#x}",
            s.claimed, s.created, s.unclaimed, s.aabb_proxies, s.aabb_moves, s.aabb_layers
        );
    }
}

impl From<Vec3> for rsf_physics::Vec3 {
    fn from(v: Vec3) -> Self {
        rsf_physics::v3(v.x, v.y, v.z)
    }
}

impl From<rsf_physics::Vec3> for Vec3 {
    fn from(v: rsf_physics::Vec3) -> Self {
        Vec3::new(v.x, v.y, v.z)
    }
}
