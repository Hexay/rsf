//! Runtime navmesh tile builds (`BackgroundTileBuilder`): a tile's sources from the map statics and
//! the entities, built by vanilla's native Recast chain (rsf-nav `build`), docs/server/AI.md § Tile
//! builds.

pub mod check;
pub mod collect;
pub mod gates;
pub mod hooks;
pub mod matrix;
pub mod modvol;
pub mod overlap;
pub mod queue;
pub mod settle;
pub mod statics;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_nav::build::params::Grid;
use rsf_nav::build::terrain::{Layer, TerrainMeta};
use rsf_nav::build::tile::Terrain;

/// The map's height and alpha layers, as `TerrainMeta.HeightMap` / `AlphaMap` hold them.
pub struct TerrainLayers {
    pub size: f32,
    pub height: Vec<i16>,
    pub height_res: usize,
    pub alpha: Vec<u8>,
    pub alpha_res: usize,
}

impl TerrainLayers {
    pub fn from_map(map: &rsf_map::Map) -> Option<Self> {
        let h = map.layer("height")?;
        let a = map.layer("alpha")?;
        Some(Self {
            size: map.world.size as f32,
            height: h.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect(),
            height_res: rsf_map::square_res(h.len(), 2)?,
            alpha: a.to_vec(),
            alpha_res: rsf_map::square_res(a.len(), 1)?,
        })
    }

    pub fn terrain(&self) -> Terrain<'_> {
        Terrain {
            height: Layer { data: &self.height, res: self.height_res },
            alpha: Layer { data: &self.alpha, res: self.alpha_res },
            meta: TerrainMeta::of_world(self.size),
        }
    }
}

/// What a tile build reads off the map, made once at load.
pub struct MapInputs {
    pub terrain: TerrainLayers,
    pub statics: statics::Index,
    pub doors: gates::DoorNav,
}

/// The map's inputs (`None` without height/alpha layers); `truth` holds modvol.json and
/// doornav.json (missing: no area-62 sources, no door gates).
pub fn map_inputs(map: &rsf_map::Map, lib: &rsf_physics::library::ColliderLibrary, prefabs: &crate::truth::Prefabs, truth: &std::path::Path) -> Option<MapInputs> {
    let terrain = TerrainLayers::from_map(map)?;
    let vols = modvol::ModVols::load(&truth.join("modvol.json")).unwrap_or_default();
    let doors = gates::DoorNav::load(&truth.join("doornav.json")).unwrap_or_default();
    let mut statics = statics::index(map, lib, vols, |id| collect::skipped(Some(prefabs), id));
    statics.items.retain(|i| !doors.is_world_door_part(i.centre(lib)));
    tracing::info!("navbuild: {} static sources, {} tunnel regions", statics.items.len(), statics.tunnels.len());
    Some(MapInputs { terrain, statics, doors })
}

/// Before the save's entities load: their rebuild requests queue for the builder.
pub fn install_requests(world: &mut World) {
    if world.resource::<crate::config::ServerConfig>().ai.npc_live {
        world.init_resource::<queue::NavRequests>();
        world.init_resource::<settle::Settles>();
    }
}

fn load_inputs(world: &World) -> Option<MapInputs> {
    let cfg = world.resource::<crate::config::ServerConfig>();
    let map = crate::physics::parse_map(&cfg.map).map_err(|e| tracing::warn!("navbuild: {e:?}")).ok()?;
    let phys = world.get_resource::<crate::physics::Physics>()?;
    map_inputs(&map, &phys.library, world.get_resource::<crate::truth::Prefabs>()?, &cfg.truth)
}

/// Starts the builder on the NPC navmesh (`init`, after the navmesh loads): requests queued since
/// load start building; `rsf.navtiles` checks ours against vanilla's record, or with
/// `rsf.navtiles.replay` lands it instead (`brain::navtiles`).
pub fn start(world: &mut World, nav: Option<&NavMesh>, ai: &crate::animal::brain::AiConvars) {
    if ai.navtiles_replay && nav.is_some() {
        world.remove_resource::<queue::NavRequests>();
        return crate::npc::brain::navtiles::init(world, ai.navtiles.as_deref());
    }
    let payload = nav.and_then(|n| n.payload);
    let (Some(inputs), Some(payload)) = (payload.and_then(|_| load_inputs(world)).map(Arc::new), payload) else {
        world.remove_resource::<queue::NavRequests>();
        return tracing::warn!("navbuild: no map inputs or navmesh payload, no tile builds");
    };
    let check = ai.navtiles.as_deref().and_then(|p| check::Check::load(p).map_err(|e| tracing::warn!("rsf.navtiles: {e}")).ok());
    if let Some(c) = &check {
        tracing::info!("rsf.navtiles: checking ours against {} recorded tile landings", c.recorded());
    }
    settle::restored(world);
    if ai.navtiles_gate.is_some() {
        // a det-start navmesh was saved after the load's rebuilds landed
        if let Some(mut r) = world.get_resource_mut::<queue::NavRequests>() {
            r.0.clear();
        }
    } else {
        hooks::restored_spawns(world);
    }
    world.insert_resource(queue::TileBuilder::new(inputs, Grid::new(payload), ai.navtiles_gate, ai.navtiles_sync, check));
}

/// `SimTime.frame` runs 2 ahead of vanilla's det frame.
fn det_frame(world: &World) -> Option<u64> {
    world.get_resource::<crate::sim::SimTime>().map(|t| t.frame.saturating_sub(2))
}

fn run(world: &mut World, f: u64) {
    let Some(mut ai) = world.remove_resource::<crate::npc::brain::NpcAi>() else { return };
    if let Some(nav) = ai.nav.as_mut() {
        queue::tick(world, nav.get_mut(), f);
    }
    world.insert_resource(ai);
}

/// The builder's frame (`RustNavigation.Tick`), after the frame's spawns: its requests land in it
/// (npcw7's stamps).
pub fn end_of_frame(world: &mut World) {
    if let (true, Some(f)) = (world.contains_resource::<queue::TileBuilder>(), det_frame(world)) {
        settle::transform_changed(world);
        run(world, f);
    }
}

/// After an entity's `ServerInit` (where vanilla requests): a synchronous builder builds and lands
/// the pending requests now, against the world as it stands.
pub fn flush(world: &mut World) {
    let Some(f) = det_frame(world) else { return };
    let ready = world.get_resource::<queue::TileBuilder>().is_some_and(|b| b.synchronous_at(f));
    if ready && world.get_resource::<queue::NavRequests>().is_some_and(|r| !r.0.is_empty()) {
        run(world, f);
    }
}
