//! `BaseEntity.Query.EntityTree` (BaseEntity.cs:345-600) over `Spatial.Grid<T>`
//! (Facepunch.System/Spatial/Grid.cs): 32 m cells over 8096 m (Bootstrap.cs:416). Breadth pass:
//! unwired; `player_grid` stays the players' grid systems read. TODO(exact): a cell's
//! `HashSet` order (ours: insertion order).

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::Vec3 as PVec3;
use rustc_hash::FxHashMap;

use super::bounds::{closest_point, world_frame};

const WORLD_SIZE: f32 = 8096.0;
const CELL_SIZE: i32 = 32;

/// `Spatial.Grid<T>`: cells keyed `(i, j)`, and each member's cell (`Lookup`).
#[derive(Debug, Clone, Default)]
pub struct SpatialGrid {
    nodes: FxHashMap<(i32, i32), Vec<Entity>>,
    lookup: FxHashMap<Entity, (i32, i32)>,
}

impl SpatialGrid {
    fn cell_count() -> i32 {
        (WORLD_SIZE / CELL_SIZE as f32 + 0.5) as i32 // as-ok: constants
    }

    fn clamp(v: f32) -> i32 {
        crate::math::cast::f32_i32(v).mono_clamp(0, Self::cell_count() - 1)
    }

    fn node(x: f32, z: f32) -> (i32, i32) {
        let c = WORLD_SIZE * 0.5;
        (Self::clamp((x + c) / CELL_SIZE as f32), Self::clamp((z + c) / CELL_SIZE as f32))
    }

    /// `Grid.Add` — gotcha: vanilla's `Lookup.Add` throws on a second add; ours keeps the first.
    pub fn add(&mut self, e: Entity, x: f32, z: f32) {
        if self.lookup.contains_key(&e) {
            return;
        }
        let n = Self::node(x, z);
        self.nodes.entry(n).or_default().push(e);
        self.lookup.insert(e, n);
    }

    pub fn contains(&self, e: Entity) -> bool {
        self.lookup.contains_key(&e)
    }

    /// `Grid.Move` — only a member changes cell.
    pub fn move_to(&mut self, e: Entity, x: f32, z: f32) {
        let n = Self::node(x, z);
        let Some(&old) = self.lookup.get(&e) else { return };
        if old == n {
            return;
        }
        if let Some(c) = self.nodes.get_mut(&old) {
            c.retain(|&x| x != e);
        }
        self.nodes.entry(n).or_default().push(e);
        self.lookup.insert(e, n);
    }

    pub fn remove(&mut self, e: Entity) -> bool {
        let Some(n) = self.lookup.remove(&e) else { return false };
        if let Some(c) = self.nodes.get_mut(&n) {
            c.retain(|&x| x != e);
        }
        true
    }

    /// `Grid.Query`: the cells the square covers, x-major, up to `cap` that pass `filter`.
    pub fn query(&self, x: f32, z: f32, radius: f32, cap: usize, filter: impl Fn(Entity) -> bool) -> Vec<Entity> {
        let c = WORLD_SIZE * 0.5;
        let cs = CELL_SIZE as f32;
        let (i0, i1) = (Self::clamp((x + c - radius) / cs), Self::clamp((x + c + radius) / cs));
        let (j0, j1) = (Self::clamp((z + c - radius) / cs), Self::clamp((z + c + radius) / cs));
        let mut out = Vec::new();
        for i in i0..=i1 {
            for j in j0..=j1 {
                for &e in self.nodes.get(&(i, j)).into_iter().flatten() {
                    if filter(e) {
                        out.push(e);
                        if out.len() >= cap {
                            return out;
                        }
                    }
                }
            }
        }
        out
    }

    /// `Grid.Any` — `(found, gridNodesEmpty)`.
    pub fn any(&self, x: f32, z: f32, radius: f32, ignore: impl Fn(Entity) -> bool, filter: impl Fn(Entity) -> bool) -> (bool, bool) {
        let mut empty = true;
        for e in self.query(x, z, radius, usize::MAX, |e| !ignore(e)) {
            empty = false;
            if filter(e) {
                return (true, false);
            }
        }
        (false, empty)
    }
}

/// `BaseEntity.Query.Server`: `Grid`, `PlayerGrid` (`BrainGrid`: rsf-npc `brain_grid`).
#[derive(Resource, Debug, Clone, Default)]
pub struct EntityTree {
    pub grid: SpatialGrid,
    pub players: SpatialGrid,
}

/// `BaseEntity.Query.DistanceCheckType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistanceCheckType {
    None,
    OnlyCenter,
    Bounds,
}

fn tree(world: &mut World) -> Mut<'_, EntityTree> {
    world.get_resource_or_insert_with(EntityTree::default)
}

fn xz(world: &World, e: Entity) -> (f32, f32) {
    let p = world_frame(world, e).0;
    (p.x, p.z)
}

/// port: BaseEntity.Query.EntityTree.Add
#[crate::probe::hit]
pub fn add(world: &mut World, e: Entity) {
    let (x, z) = xz(world, e);
    tree(world).grid.add(e, x, z);
}

/// port: BaseEntity.Query.EntityTree.AddPlayer
#[crate::probe::hit]
pub fn add_player(world: &mut World, e: Entity) {
    let (x, z) = xz(world, e);
    tree(world).players.add(e, x, z);
}

/// port: BaseEntity.Query.EntityTree.Remove — a player also leaves `PlayerGrid` when `is_player`.
#[crate::probe::hit]
pub fn remove(world: &mut World, e: Entity, is_player: bool) {
    let player = is_player && world.get::<super::player::Player>(e).is_some();
    let mut t = tree(world);
    t.grid.remove(e);
    if player {
        t.players.remove(e);
    }
}

/// port: BaseEntity.Query.EntityTree.RemovePlayer
#[crate::probe::hit]
pub fn remove_player(world: &mut World, e: Entity) {
    tree(world).players.remove(e);
}

fn sqr(v: PVec3) -> f32 {
    v.x * v.x + v.y * v.y + v.z * v.z
}

/// `NarrowPhaseReduce(List)`: from the back, drops what lies beyond `radius` (centre or bounds).
fn narrow_list(world: &World, pos: PVec3, radius: f32, results: &mut Vec<Entity>, center_only: bool) {
    let r2 = radius * radius;
    results.retain(|&e| {
        let p = if world.get_entity(e).is_err() {
            None
        } else if center_only {
            Some(world_frame(world, e).0)
        } else {
            Some(closest_point(world, e, pos))
        };
        // gotcha: vanilla drops only `> r2`, so a NaN distance stays
        p.is_some_and(|p| sqr(p - pos).partial_cmp(&r2) != Some(std::cmp::Ordering::Greater))
    });
}

/// port: BaseEntity.Query.EntityTree.GetInSphereFast — the broad phase alone, at most `cap`.
#[crate::probe::hit]
pub fn get_in_sphere_fast(world: &World, pos: PVec3, distance: f32, cap: usize, filter: impl Fn(Entity) -> bool) -> Vec<Entity> {
    world.get_resource::<EntityTree>().map_or_else(Vec::new, |t| t.grid.query(pos.x, pos.z, distance, cap, filter))
}

/// port: BaseEntity.Query.EntityTree.GetPlayersInSphereFast(Vector3,Single,BasePlayer[],Func)
#[crate::probe::hit]
pub fn get_players_in_sphere_fast(world: &World, pos: PVec3, distance: f32, cap: usize, filter: impl Fn(Entity) -> bool) -> Vec<Entity> {
    world.get_resource::<EntityTree>().map_or_else(Vec::new, |t| t.players.query(pos.x, pos.z, distance, cap, filter))
}

/// port: BaseEntity.Query.EntityTree.GetPlayersInSphere(Vector3,Single,List,DistanceCheckType,Boolean)
/// — NPCs dropped from the back unless `include_humanoid_npcs`, then the narrow phase.
#[crate::probe::hit]
pub fn get_players_in_sphere(world: &World, pos: PVec3, distance: f32, check: DistanceCheckType, include_humanoid_npcs: bool) -> Vec<Entity> {
    let mut r = get_players_in_sphere_fast(world, pos, distance, usize::MAX, |_| true);
    if !include_humanoid_npcs {
        r.retain(|&e| !super::hierarchy_port::is_npc(world, e));
    }
    if check != DistanceCheckType::None {
        narrow_list(world, pos, distance, &mut r, check == DistanceCheckType::OnlyCenter);
    }
    r
}

/// port: BaseEntity.Query.EntityTree.AnyPlayersInSphereFast — `(any, gridNodesEmpty)`.
#[crate::probe::hit]
pub fn any_players_in_sphere_fast(
    world: &World,
    pos: PVec3,
    distance: f32,
    ignore: impl Fn(Entity) -> bool,
    filter: impl Fn(Entity) -> bool,
) -> (bool, bool) {
    world.get_resource::<EntityTree>().map_or((false, true), |t| t.players.any(pos.x, pos.z, distance, ignore, filter))
}
