//! `RustNavDoorGates`' poly-flag writes on the default navmesh and on the independent one a door
//! stands in: the registry (`allDoors` in `Register` order, `doorGrid`), owners, the aperture ref
//! cache, tile reasserts. Doors register in `Door.ServerInit`; they write once the builder runs
//! (vanilla: never while the save loads, `ReassertAll` when the default navmesh is set).

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_nav::build::params::Bounds;
use rsf_nav::build::tile::Mat4;

use super::MapInputs;
use super::doorcheck::DoorCheck;
use super::gates::{DoorGeo, expand};
use super::indnav::IndMesh;
use crate::base::flags::{self, OPEN, RESERVED1};
use crate::entity::{Networkable, Transform};

// `RustNavDoorGates.gatesEnabled`: only the DoorStress console commands clear it; ours has none
crate::probe::inventory::submit! {
    crate::watch::Static { path: "Rust.Ai.Gen2.Nav.RustNavDoorGates.gatesEnabled", read: |_| crate::probe::V::Bool(true), set: None }
}

const REASSERTS_PER_TICK: usize = 24;
const MAX_OWNERS: usize = 128;
const MAX_REFS: usize = 64;
/// `DoorPolyState`.
const OPEN_STATE: i32 = 0;
const BLOCKED: i32 = 2;

struct Entry {
    e: Entity,
    grid: [f32; 3],
    owners: Option<Vec<Entity>>,
    refs: Option<Vec<u64>>,
}

#[derive(Resource, Default)]
pub struct DoorGates {
    doors: Vec<Entry>,
    pending: Vec<Entity>,
    inputs: Option<Arc<MapInputs>>,
    pub check: Option<DoorCheck>,
    frame: u64,
    reasserted: bool,
}

/// A live gate door as `RustNavDoorGates` reads it.
struct Door {
    pos: [f32; 3],
    m: Mat4,
    right: [f32; 3],
    scale: [f32; 3],
    geo: DoorGeo,
    open: bool,
    reserved1: bool,
    /// `RustNavDoorGates.ApertureState`.
    state: i32,
}

fn cell(x: f32) -> i32 {
    crate::math::mathf::floor_to_int(x / 32.0)
}

fn reach_touches(p: [f32; 3], region: &Bounds) -> bool {
    let (lo, hi) = (region.min(), region.max());
    (0..3).all(|i| p[i] >= lo[i] - 6.0 && p[i] <= hi[i] + 6.0)
}

impl DoorGates {
    fn door(&self, world: &World, e: Entity) -> Option<Door> {
        let prefab = world.get::<Networkable>(e)?.prefab_id;
        let t = world.get::<Transform>(e)?;
        let pos = [t.position.x, t.position.y, t.position.z];
        let geo = self.inputs.as_ref()?.doors.geo(prefab, pos)?;
        let root = super::collect::root_of(world, e)?;
        // `transform.right` / `lossyScale` read the Transform's stored (store-normalised) rotation
        let stored = crate::math::unity::transform::store(root.rotation);
        let r = stored.rotate(rsf_physics::v3(1.0, 0.0, 0.0));
        tracing::trace!(target: "rsf_server::navbuild", "door right {pos:?} q {:?} stored {:?} right {:?}", [root.rotation.x, root.rotation.y, root.rotation.z, root.rotation.w].map(f32::to_bits), [stored.x, stored.y, stored.z, stored.w].map(f32::to_bits), [r.x, r.y, r.z].map(f32::to_bits));
        let open = flags::has(world, e, OPEN);
        let state = if open { OPEN_STATE } else if super::collect::npc_openable(world, e).unwrap_or(false) { 1 } else { BLOCKED };
        let s = rsf_physics::math::lossy::lossy_scale([(stored, root.scale)], stored);
        Some(Door { pos, m: super::matrix::trs(&root), right: [r.x, r.y, r.z], scale: [s.x, s.y, s.z], geo, open, reserved1: flags::has(world, e, RESERVED1), state })
    }

    fn index(&self, e: Entity) -> Option<usize> {
        self.doors.iter().position(|d| d.e == e)
    }

    /// port: SparseGrid.GetInBounds (cells x-major, `Register` order within a cell)
    #[crate::probe::hit]
    fn in_bounds(&self, b: &Bounds) -> Vec<Entity> {
        let (lo, hi) = (b.min(), b.max());
        let mut v: Vec<((i32, i32), usize, Entity)> = (self.doors.iter().enumerate())
            .map(|(i, d)| ((cell(d.grid[0]), cell(d.grid[2])), i, d.e))
            .filter(|(c, ..)| (cell(lo[0])..=cell(hi[0])).contains(&c.0) && (cell(lo[2])..=cell(hi[2])).contains(&c.1))
            .collect();
        v.sort_unstable_by_key(|x| (x.0, x.1));
        v.into_iter().map(|x| x.2).collect()
    }

    /// port: RustNavDoorGates.DoorReachTouches
    #[crate::probe::hit]
    fn touches(&self, world: &World, e: Entity, region: &Bounds) -> bool {
        let p = self.index(e).map(|i| self.doors[i].grid).or_else(|| world.get::<Transform>(e).map(|t| [t.position.x, t.position.y, t.position.z]));
        p.is_none_or(|p| reach_touches(p, region))
    }

    /// The doors in `region` (grid cells of it grown by `pad`) whose reach and write bounds meet it.
    fn reaching(&self, world: &World, region: &Bounds, pad: f32, skip: Option<Entity>) -> Vec<Entity> {
        let near = self.in_bounds(&expanded(region, pad));
        let hit = |e: Entity| self.touches(world, e, region) && self.door(world, e).is_some_and(|d| d.geo.write_bounds(&d.m).intersects(region));
        near.into_iter().filter(|&e| Some(e) != skip && hit(e)).collect()
    }

    /// port: RustNavDoorGates.GetOwners
    #[crate::probe::hit]
    fn owners(&mut self, world: &World, i: usize) -> Vec<Entity> {
        if let Some(o) = &self.doors[i].owners {
            return o.clone();
        }
        let e = self.doors[i].e;
        let o = self.door(world, e).map(|d| self.reaching(world, &d.geo.write_bounds(&d.m), 12.0, Some(e))).unwrap_or_default();
        self.doors[i].owners = Some(o.clone());
        o
    }

    /// port: RustNavDoorGates.AddToNeighbourLists
    #[crate::probe::hit]
    fn add_to_neighbours(&mut self, world: &World, i: usize) {
        let e = self.doors[i].e;
        for o in self.owners(world, i) {
            if let Some(list) = self.index(o).and_then(|j| self.doors[j].owners.as_mut()).filter(|l| !l.contains(&e)) {
                list.push(e);
            }
        }
    }

    /// port: RustNavDoorGates.RemoveFromNeighbourLists
    #[crate::probe::hit]
    fn remove_from_neighbours(&mut self, i: usize) {
        let e = self.doors[i].e;
        for o in self.doors[i].owners.take().unwrap_or_default() {
            if let Some(list) = self.index(o).and_then(|j| self.doors[j].owners.as_mut()) {
                list.retain(|&x| x != e);
            }
        }
    }

    fn register_entry(&mut self, world: &World, e: Entity) -> bool {
        let Some(t) = world.get::<Transform>(e).filter(|_| !part_of_player_boat(world, e)) else { return false };
        self.doors.push(Entry { e, grid: [t.position.x, t.position.y, t.position.z], owners: None, refs: None });
        let i = self.doors.len() - 1;
        self.add_to_neighbours(world, i);
        true
    }
}

/// port: PlayerBoat.IsPartOfPlayerBoat
/// TODO: `IsBuiltOntoAnUnfinishedBoat` (needs `BoatBuildingStation`, not ported).
#[crate::probe::hit]
fn part_of_player_boat(world: &World, e: Entity) -> bool {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let mut at = Some(e);
    while let Some(x) = at {
        let info = world.get::<Networkable>(x).and_then(|n| prefabs.get(n.prefab_id));
        if info.is_some_and(|i| BOAT_PIECES.iter().any(|t| i.is(t))) {
            return true;
        }
        at = crate::children::parent_of(world, x).filter(|&p| p != x);
    }
    false
}

/// `PlayerBoat`, `BoatBuildingBlock` and the `IBoatBuildingPiece` types.
const BOAT_PIECES: [&str; 8] = ["PlayerBoat", "BoatBuildingBlock", "SteeringWheel", "Plank", "Anchor", "Sail", "SmallEngine", "SmallRamp"];

fn expanded(b: &Bounds, amount: f32) -> Bounds {
    let mut b = *b;
    expand(&mut b, amount);
    b
}

/// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.Register
/// Before the builder runs (the save loading) the door is listed for `start`; after, a gate door
/// registers and applies with its owners.
#[crate::probe::hit]
pub fn register(world: &mut World, e: Entity) {
    let Some(mut g) = world.remove_resource::<DoorGates>() else { return };
    let live = g.inputs.is_some();
    if !live {
        g.doors.push(Entry { e, grid: [0.0; 3], owners: None, refs: None });
    } else if g.door(world, e).is_some() && g.register_entry(world, e) {
        world.insert_resource(g);
        return with_nav(world, |world, g, nav| g.apply_doors(world, nav, vec![e], true));
    }
    world.insert_resource(g);
}

/// The builder starts: the doors listed while loading register in order (gate doors only).
pub fn start(world: &mut World, inputs: Arc<MapInputs>, check: Option<DoorCheck>) {
    let Some(mut g) = world.remove_resource::<DoorGates>() else { return };
    g.inputs = Some(inputs);
    g.check = check;
    for d in std::mem::take(&mut g.doors) {
        if g.door(world, d.e).is_some() {
            g.register_entry(world, d.e);
        }
    }
    world.insert_resource(g);
}

/// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.OnDoorToggled
#[crate::probe::hit]
pub fn on_door_toggled(world: &mut World, e: Entity) {
    let Some(mut g) = world.remove_resource::<DoorGates>() else { return };
    let (Some(i), Some(t), true) = (g.index(e), world.get::<Transform>(e), g.inputs.is_some()) else { return world.insert_resource(g) };
    let p = [t.position.x, t.position.y, t.position.z];
    let d = g.doors[i].grid;
    if part_of_player_boat(world, e) {
        // RustNavDoorGates.Unregister; gotcha: allDoors' freed slot is not reused here
        g.remove_from_neighbours(i);
        g.doors.remove(i);
        return world.insert_resource(g);
    }
    if (0..3).map(|k| (p[k] - d[k]).powi(2)).sum::<f32>() > 1.0 {
        g.remove_from_neighbours(i);
        g.doors[i].grid = p;
        g.doors[i].refs = None;
        g.add_to_neighbours(world, i);
    }
    world.insert_resource(g);
    with_nav(world, |world, g, nav| g.apply_doors(world, nav, vec![e], false));
}

/// The navmeshes doors write to.
pub struct Meshes<'a> {
    pub default: &'a mut NavMesh,
    pub ind: &'a mut [IndMesh],
}

/// Runs `f` on the registry and the navmeshes (no-op while either is out of the world).
pub fn with_nav(world: &mut World, f: impl FnOnce(&World, &mut DoorGates, &mut Meshes<'_>)) {
    let Some(mut ai) = world.remove_resource::<crate::npc::brain::NpcAi>() else { return };
    if let (Some(nav), Some(mut g)) = (ai.nav.as_mut(), world.remove_resource::<DoorGates>()) {
        if g.inputs.is_some() {
            g.frame = super::det_frame(world).unwrap_or(0);
            f(world, &mut g, &mut Meshes { default: nav.get_mut(), ind: &mut ai.ind });
        }
        world.insert_resource(g);
    }
    world.insert_resource(ai);
}

#[path = "doorapply.rs"]
mod apply;
#[path = "doorvector.rs"]
mod vector;
