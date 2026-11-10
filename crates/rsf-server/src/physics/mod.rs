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

#[derive(Resource, Clone)]
pub struct Physics {
    pub world: Arc<PhysicsWorld>,
    pub library: Arc<ColliderLibrary>,
}

impl Physics {
    /// No terrain, no colliders: every query misses. For tests that do not exercise physics.
    pub fn empty() -> Self {
        Self {
            world: Arc::new(PhysicsWorld::new(None, Vec::new())),
            library: Arc::new(ColliderLibrary::default()),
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
        Ok(Self {
            world: Arc::new(world),
            library: Arc::new(library),
        })
    }

    /// A terrain from one height layer only (synthetic test maps carry no "terrain" layer).
    pub fn terrain_only(size: u32, heights: Vec<i16>, library: ColliderLibrary) -> Self {
        let terrain = Terrain::new(size, heights.clone(), &heights);
        Self {
            world: Arc::new(PhysicsWorld::new(terrain, Vec::new())),
            library: Arc::new(library),
        }
    }

    pub fn game(&self) -> GamePhysics<'_> {
        GamePhysics::new(&self.world)
    }
}

/// The `.map` again, parsed whole (physics and spawn layers need more than `WorldInfo`).
pub fn parse_map(map_path: &Path) -> Result<rsf_map::Map, Error> {
    let bytes = std::fs::read(map_path).map_err(|e| format!("{}: {e}", map_path.display()))?;
    Ok(rsf_map::parse(&bytes).map_err(|e| format!("bad .map: {e:?}"))?)
}

/// `+rsf.colliders <path>` over `map`; a missing or foreign library fails startup (`task
/// physics:bake` writes it).
pub fn load(map: &rsf_map::Map, colliders: Option<&Path>) -> Result<Physics, Error> {
    let library = match colliders {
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
