//! The world's default navmesh (`RustNavigation.DefaultNavmesh`): one native copy, handed to each of
//! its users (animals, herd, NPCs) unless they are to keep apart (`rsf.navmesh.own`).

use std::cell::RefCell;
use std::path::Path;

use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;
use rsf_nav::NavMesh;

use crate::config::ServerConfig;

thread_local! {
    /// The sim thread's hold; a user's own is out of its resource while it thinks.
    static DEFAULT: RefCell<Option<(WorldId, NavMesh)>> = const { RefCell::new(None) };
}

fn apart(cfg: &ServerConfig) -> bool {
    cfg.ai.navmesh_own || cfg.ai.livestock_navmesh.is_some() || cfg.ai.livestock_navtiles.is_some()
}

/// Whether the default navmesh is ours to build: no file given, the NPCs (whose builder builds it) live, and
/// no lockstep run, which a wall-clock build would upset.
pub fn unbaked(cfg: &ServerConfig) -> bool {
    cfg.ai.navmesh.is_none() && cfg.ai.rustnative.is_some() && cfg.ai.npc_live && !apart(cfg) && cfg.determ.lockstep <= 0.0
}

fn first(world: &World, lib: &Path, mesh: Option<&Path>) -> Result<NavMesh, String> {
    match (mesh, world.get_resource::<crate::world::WorldInfo>()) {
        (Some(mesh), _) => NavMesh::load(lib, mesh, 1),
        (None, Some(w)) => NavMesh::empty(lib, super::bake::default_payload(w.size as f32)).inspect(|n| n.set_built(false)),
        (None, None) => Err("no world".into()),
    }
}

/// `RustNavigation.IsDefaultNavmeshBuilt`: false while the map's navmesh is being baked; a world without one of its own
/// waits for nothing.
pub fn default_built(world: &World) -> bool {
    DEFAULT.with_borrow(|d| d.as_ref().filter(|(id, _)| *id == world.id()).is_none_or(|(_, nav)| nav.is_built()))
}

/// The default navmesh for one more user: the world's shared copy, which the first loads from
/// `rsf.navmesh` or, on a map nobody baked, leaves empty for the builder. `None`: no navmesh.
/// `lib`, `mesh`: the user's own files, if it has any.
pub fn of(world: &World, lib: Option<&Path>, mesh: Option<&Path>) -> Option<NavMesh> {
    let cfg = world.resource::<ServerConfig>();
    let lib = lib.or(cfg.ai.rustnative.as_deref())?;
    let mesh = mesh.or(cfg.ai.navmesh.as_deref());
    if mesh.is_none() && !unbaked(cfg) {
        return None;
    }
    let read = || first(world, lib, mesh).map_err(|e| tracing::warn!("rsf.navmesh: {e}")).ok();
    if apart(cfg) {
        return read();
    }
    DEFAULT.with_borrow_mut(|d| {
        if let Some((_, nav)) = d.as_ref().filter(|(id, _)| *id == world.id()) {
            return Some(nav.share());
        }
        let nav = read()?;
        *d = Some((world.id(), nav.share()));
        Some(nav)
    })
}
