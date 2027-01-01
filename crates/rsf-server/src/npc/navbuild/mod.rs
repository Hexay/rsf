//! Runtime navmesh tile builds (`BackgroundTileBuilder`): a tile's sources from the map statics and
//! the entities, built by vanilla's native Recast chain (rsf-nav `build`), docs/server/AI.md § Tile
//! builds.

pub mod around;
pub mod bake;
pub mod cells;
pub mod check;
pub mod collect;
pub mod doorcheck;
pub mod doorflags;
pub mod gates;
pub mod hooks;
pub mod indnav;
pub mod indscene;
pub mod matrix;
pub mod memo;
pub mod modvol;
pub mod overlap;
mod progress;
pub mod prune_order;
pub mod queue;
pub mod runtime;
pub mod settle;
pub mod shared;
pub mod space;
pub mod statics;
pub mod worker;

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

    /// The sampled layers; `deep_sea` = `deepSeaHeights` (`height_res`², none: map heights only).
    pub fn terrain<'a>(&'a self, deep_sea: Option<&'a [i16]>) -> Terrain<'a> {
        Terrain {
            height: Layer { data: &self.height, res: self.height_res },
            alpha: Layer { data: &self.alpha, res: self.alpha_res },
            meta: TerrainMeta::of_world(self.size),
            deep_sea: deep_sea.map(|data| Layer { data, res: self.height_res }),
        }
    }
}

/// What a tile build reads off the map, made once at load.
pub struct MapInputs {
    pub terrain: TerrainLayers,
    pub statics: statics::Index,
    pub doors: gates::DoorNav,
    pub memo: memo::Memo,
    near: cells::Cells,
}

impl MapInputs {
    pub fn new(terrain: TerrainLayers, statics: statics::Index, doors: gates::DoorNav) -> Self {
        let near = cells::Cells::new(statics.items.iter().map(|i| Some(i.aabb)));
        Self { terrain, statics, doors, memo: Default::default(), near }
    }

    /// The map's sources that touch `aabb`, in `statics.items`' order.
    pub fn statics_touching(&self, lib: &rsf_physics::library::ColliderLibrary, aabb: &statics::Aabb) -> Vec<statics::Item> {
        let near = self.near.near(aabb).into_iter().filter_map(|i| self.statics.items.get(i as usize));
        near.filter(|i| statics::overlaps(&i.aabb, aabb) && overlap::touches(lib, i, aabb)).copied().collect()
    }
}

/// The map's inputs (`None` without height/alpha layers); `modvol`/`doornav`: the world's truth
/// files (`None`: no area-62 sources, no door gates).
/// `tree`: the dumped static pruner (`physics::tree_path`), the statics' overlap order.
pub fn map_inputs(map: &rsf_map::Map, lib: &rsf_physics::library::ColliderLibrary, prefabs: &crate::truth::Prefabs, modvol: Option<&std::path::Path>, doornav: Option<&std::path::Path>, tree: Option<&str>) -> Option<MapInputs> {
    let terrain = TerrainLayers::from_map(map)?;
    let vols = modvol.and_then(modvol::ModVols::load).unwrap_or_default();
    let doors = doornav.and_then(gates::DoorNav::load).unwrap_or_default();
    let mut statics = statics::index(map, lib, vols, |id| collect::skipped(Some(prefabs), id));
    statics.items.retain(|i| !doors.is_world_door_part(i.centre(lib)));
    let ranked = tree.map_or(0, |t| prune_order::order(&mut statics.items, lib, t));
    tracing::info!("navbuild: {} static sources ({ranked} in pruner order), {} tunnel regions", statics.items.len(), statics.tunnels.len());
    Some(MapInputs::new(terrain, statics, doors))
}

/// Before the save's entities load: their rebuild requests queue for the builder.
pub fn install_requests(world: &mut World) {
    // BaseVehicle.TransformChanged's settle invokes are gated only on `!AI.useUnityNavmesh` (always, here)
    world.init_resource::<settle::Settles>();
    if world.resource::<crate::config::ServerConfig>().ai.npc_live {
        world.init_resource::<queue::NavRequests>();
        world.init_resource::<doorflags::DoorGates>();
    }
}

fn load_inputs(world: &World) -> Option<MapInputs> {
    let cfg = world.resource::<crate::config::ServerConfig>();
    let map = crate::physics::parse_map(&cfg.map).map_err(|e| tracing::warn!("navbuild: {e:?}")).ok()?;
    let phys = world.get_resource::<crate::physics::Physics>()?;
    let tree = cfg.colliders.as_deref().and_then(|c| crate::physics::tree_path(c, &cfg.map)).and_then(|p| std::fs::read_to_string(p).ok());
    let (modvol, doornav) = (crate::truth::per_world::require(world, "modvol"), crate::truth::per_world::require(world, "doornav"));
    map_inputs(&map, &phys.library, world.get_resource::<crate::truth::Prefabs>()?, modvol.as_deref(), doornav.as_deref(), tree.as_deref())
}

/// Starts the builder on the NPC navmesh (`init`, after the navmesh loads): requests queued since
/// load start building; `rsf.navtiles` checks ours against vanilla's record, or with
/// `rsf.navtiles.replay` lands it instead (`brain::navtiles`). Returns the independent navmeshes'
/// native meshes.
pub fn start(world: &mut World, nav: Option<&NavMesh>, ai: &crate::animal::brain::AiConvars) -> Vec<indnav::IndMesh> {
    if ai.navtiles_replay && nav.is_some() {
        world.remove_resource::<queue::NavRequests>();
        world.remove_resource::<doorflags::DoorGates>();
        crate::npc::brain::navtiles::init(world, ai.navtiles.as_deref());
        return Vec::new();
    }
    let payload = nav.and_then(|n| n.payload);
    let (Some(inputs), Some(payload)) = (payload.and_then(|_| load_inputs(world)).map(Arc::new), payload) else {
        world.remove_resource::<queue::NavRequests>();
        world.remove_resource::<doorflags::DoorGates>();
        tracing::warn!("navbuild: no map inputs or navmesh payload, no tile builds");
        return Vec::new();
    };
    let text = ai.navtiles.as_deref().and_then(|p| std::fs::read_to_string(p).ok());
    let recs = text.as_deref().map(rsf_nav::replay::records);
    doorflags::start(world, inputs.clone(), recs.map(|r| doorcheck::DoorCheck::load(&r)));
    let check = ai.navtiles.as_deref().and_then(|p| check::Check::load(p).map_err(|e| tracing::warn!("rsf.navtiles: {e}")).ok());
    if let Some(c) = &check {
        tracing::info!("rsf.navtiles: checking ours against {} recorded tile landings", c.recorded());
    }
    settle::restored(world);
    let unbaked = shared::unbaked(world.resource::<crate::config::ServerConfig>());
    if ai.navtiles_gate.is_some() || unbaked {
        // a det-start navmesh was saved after the load's rebuilds landed; an unbaked map's tiles all build after the load
        if let Some(mut r) = world.get_resource_mut::<queue::NavRequests>() {
            r.0.clear();
        }
    } else {
        hooks::restored_spawns(world);
    }
    let navs = crate::truth::per_world::require(world, "indnav").map_or_else(|| indscene::of_world(world, &payload), |p| indnav::load(&p, &payload));
    let landings = text.as_deref().map(rsf_nav::replay::independent_landings).filter(|l| !l.is_empty());
    let pin = landings.zip(ai.navtiles_gate).map(|(l, g)| navs.boot_pinned(&l, g));
    tracing::info!("navbuild: {} independent navmeshes, {:?} pinned boot tiles", navs.0.len(), pin.as_ref().map(Vec::len));
    let sync = ai.navtiles_sync || crate::determinism::unbudgeted(world);
    let mut b = queue::TileBuilder::new(inputs, Grid::new(payload), navs, ai.navtiles_gate, sync, check, pin);
    if let Some(nav) = nav.filter(|_| unbaked) {
        b.bake(world, nav);
    }
    let meshes = b.ind_meshes(ai.rustnative.as_deref());
    world.insert_resource(b);
    meshes
}

/// `SimTime.frame` runs 2 ahead of vanilla's det frame.
fn det_frame(world: &World) -> Option<u64> {
    world.get_resource::<crate::sim::SimTime>().map(|t| t.frame.saturating_sub(2))
}

/// The builder's tick, then the door gates: `OnTileBuilt` per added tile and
/// `FlushTileReasserts` (`complete` after a synchronous request, else 24 per tick).
fn run(world: &mut World, f: u64, complete: bool) {
    doorflags::with_nav(world, |w, g, nav| g.reassert_once(w, nav));
    let Some(mut ai) = world.remove_resource::<crate::npc::brain::NpcAi>() else { return };
    let landed = ai.nav.as_mut().map(|nav| queue::tick(world, nav.get_mut(), &mut ai.ind, f)).unwrap_or_default();
    world.insert_resource(ai);
    doorflags::with_nav(world, |w, g, nav| {
        if let Some(b) = w.get_resource::<queue::TileBuilder>() {
            for i in landed.boot {
                g.reassert_boot(w, nav, &b.grid(Some(i)).p.bounds);
            }
            for (n, t) in landed.added {
                g.on_tile_built(w, b.grid(n), t);
            }
        }
        g.flush_reasserts(w, nav, complete);
    });
}

/// The builder's frame (`RustNavigation.Tick`), after the frame's spawns: its requests land in it
/// (npcw7's stamps).
pub fn end_of_frame(world: &mut World) {
    if let (true, Some(f)) = (world.contains_resource::<queue::TileBuilder>(), det_frame(world)) {
        run(world, f, false);
    }
}

/// After an entity's `ServerInit` (where vanilla requests): a synchronous builder builds and lands
/// the pending requests now, against the world as it stands.
pub fn flush(world: &mut World) {
    let Some(f) = det_frame(world) else { return };
    let ready = world.get_resource::<queue::TileBuilder>().is_some_and(|b| b.synchronous_at(f));
    if ready && world.get_resource::<queue::NavRequests>().is_some_and(|r| !r.0.is_empty()) {
        run(world, f, true);
    }
}
