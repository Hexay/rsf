//! The world's default navmesh (`RustNavigation.DefaultNavmesh`): one native copy, handed to each of
//! its users (animals, herd, NPCs) unless they are to keep apart (`rsf.navmesh.own`).

use std::cell::RefCell;
use std::path::Path;

use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;
use rsf_nav::NavMesh;

thread_local! {
    /// The sim thread's hold; a user's own is out of its resource while it thinks.
    static DEFAULT: RefCell<Option<(WorldId, NavMesh)>> = const { RefCell::new(None) };
}

fn apart(ai: &crate::animal::brain::AiConvars) -> bool {
    ai.navmesh_own || ai.livestock_navmesh.is_some() || ai.livestock_navtiles.is_some()
}

/// `mesh` for one more user: the world's shared copy, loaded by the first.
pub fn open(world: &World, lib: &Path, mesh: &Path) -> Result<NavMesh, String> {
    if apart(&world.resource::<crate::config::ServerConfig>().ai) {
        return NavMesh::load(lib, mesh, 1);
    }
    DEFAULT.with_borrow_mut(|d| {
        if let Some((_, nav)) = d.as_ref().filter(|(id, _)| *id == world.id()) {
            return Ok(nav.share());
        }
        let nav = NavMesh::load(lib, mesh, 1)?;
        *d = Some((world.id(), nav.share()));
        Ok(nav)
    })
}
