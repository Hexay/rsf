//! The client's collision world: rsf-physics over the `.map` (terrain + baked prefab colliders),
//! plus network entities' colliders as dynamic ones. Read-only use of rsf-physics.

use bevy::log::{info, warn};
use bevy::prelude::Resource;
use rsf_client::CachedEntity;
use rsf_physics::library::ColliderLibrary;
use rsf_unity::unity::builtins::euler3 as euler;
use rsf_physics::{DynamicHandle, PhysicsWorld, v3};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// What `task physics:bake` writes for the test map's build.
pub const DEFAULT_COLLIDERS: &str = "out/physics/25675327/colliders.bin";

#[derive(Resource, Clone)]
pub struct Physics {
    pub world: Arc<PhysicsWorld>,
    pub library: Arc<ColliderLibrary>,
}

/// Terrain from the map and the placements' colliders from `colliders` (None or a missing file:
/// terrain only, with a warning naming the bake task).
pub fn load_physics(
    map: &rsf_map::Map,
    colliders: Option<&Path>,
) -> Result<Physics, String> {
    let library = match colliders {
        Some(p) if p.is_file() => ColliderLibrary::load(p).map_err(|e| {
            format!(
                "{}: {e} (re-bake with `task physics:bake`, or pass --colliders none for \
                     terrain-only collision)",
                p.display()
            )
        })?,
        Some(p) => {
            warn!(
                "{} missing: terrain-only collision (run `task physics:bake`)",
                p.display()
            );
            ColliderLibrary::default()
        }
        None => ColliderLibrary::default(),
    };
    let (world, built) = PhysicsWorld::from_map(map, &library)?;
    info!(
        "physics: {} placements, {} with colliders, {} static colliders, {} prefabs in library \
         (build {})",
        built.placements,
        built.with_colliders,
        built.colliders,
        library.prefab_count(),
        library.build
    );
    Ok(Physics {
        world: Arc::new(world),
        library: Arc::new(library),
    })
}

/// Network entities' colliders (ores, trees, crates, ...), keyed by net id.
#[derive(Resource, Default)]
pub struct EntityColliders {
    handles: HashMap<u64, Vec<DynamicHandle>>,
}

impl EntityColliders {
    /// Replaces entity `id`'s colliders with its prefab's at its current pose; `None` (gone) or
    /// a player only removes them. Players are left out: the own capsule must not block itself.
    pub fn replace_entity_colliders(&mut self, phys: &Physics, id: u64, ce: Option<&CachedEntity>) {
        for h in self.handles.remove(&id).into_iter().flatten() {
            phys.world.remove_dynamic(h);
        }
        let Some(ce) = ce.filter(|c| c.player.is_none() && c.parent == 0) else {
            return;
        };
        let mut out = Vec::new();
        phys.library.instantiate(
            ce.prefab_id,
            v3(ce.pos.x, ce.pos.y, ce.pos.z),
            euler(ce.rot.x, ce.rot.y, ce.rot.z),
            v3(1.0, 1.0, 1.0),
            id,
            &mut out,
        );
        if !out.is_empty() {
            let handles = out.into_iter().map(|c| phys.world.add_dynamic(c)).collect();
            self.handles.insert(id, handles);
        }
    }
}
