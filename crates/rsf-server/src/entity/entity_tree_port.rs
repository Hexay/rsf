//! `BaseEntity.Query.EntityTree` (BaseEntity.cs:345-600) over `Spatial.Grid<T>`
//! (Facepunch.System/Spatial/Grid.cs): 32 m cells over 8096 m (Bootstrap.cs:416). `Grid` holds every
//! networkable and is wired; `PlayerGrid` isn't: `player_grid` stays the players' grid systems read.

use std::sync::MutexGuard;

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::Vec3 as PVec3;
use rustc_hash::FxHashMap;

use super::bounds::{closest_point, world_frame};
use super::{NetId, NetIndex, Networkable};
use crate::probe::V;

const WORLD_SIZE: f32 = 8096.0;
const CELL_SIZE: i32 = 32;

/// `HashSet<T>`'s slots (System.Core), which it enumerates in order: a member that leaves frees its slot, the last
/// freed is taken first, and an emptied set starts over.
#[derive(Debug, Clone, Default)]
struct Slots {
    slots: Vec<Option<Entity>>,
    free: Vec<usize>,
}

impl Slots {
    fn add(&mut self, e: Entity) {
        match self.free.pop() {
            Some(i) => self.slots[i] = Some(e),
            None => self.slots.push(Some(e)),
        }
    }

    fn remove(&mut self, e: Entity) {
        let Some(i) = self.slots.iter().position(|&s| s == Some(e)) else { return };
        self.slots[i] = None;
        self.free.push(i);
        if self.free.len() == self.slots.len() {
            *self = Self::default();
        }
    }

    fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
        self.slots.iter().flatten().copied()
    }
}

/// `Spatial.Grid<T>`: cells keyed `(i, j)`, and each member's cell (`Lookup`).
#[derive(Debug, Clone, Default)]
pub struct SpatialGrid {
    nodes: FxHashMap<(i32, i32), Slots>,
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
        self.nodes.entry(n).or_default().add(e);
        self.lookup.insert(e, n);
    }

    /// The bench's: `es` behind their cells' other members, in this order, whatever slots are free.
    fn line_up(&mut self, es: &[Entity]) {
        for e in es {
            let Some(c) = self.lookup.get(e).and_then(|n| self.nodes.get_mut(n)) else { continue };
            c.remove(*e);
            c.slots.push(Some(*e));
        }
    }

    pub fn contains(&self, e: Entity) -> bool {
        self.lookup.contains_key(&e)
    }

    /// `Grid.Move` — only a member changes cell: the one it left and the one it entered.
    pub fn move_to(&mut self, e: Entity, x: f32, z: f32) -> Option<[(i32, i32); 2]> {
        let n = Self::node(x, z);
        let old = *self.lookup.get(&e).filter(|&&old| old != n)?;
        if let Some(c) = self.nodes.get_mut(&old) {
            c.remove(e);
        }
        self.nodes.entry(n).or_default().add(e);
        self.lookup.insert(e, n);
        Some([old, n])
    }

    pub fn remove(&mut self, e: Entity) -> bool {
        let Some(n) = self.lookup.remove(&e) else { return false };
        if let Some(c) = self.nodes.get_mut(&n) {
            c.remove(e);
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
                for e in self.nodes.get(&(i, j)).into_iter().flat_map(Slots::iter) {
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

/// `BaseEntity.Query.Server`: `Grid`, `PlayerGrid` (`BrainGrid`: rsf-npc `brain_grid`). Held by `net_cached::Caches`.
#[derive(Debug, Clone, Default)]
pub struct EntityTree {
    pub grid: SpatialGrid,
    pub players: SpatialGrid,
    /// Spawned since the last use, in order: they take their cells at the next one ([`tree`]).
    spawned: Vec<Entity>,
}

/// `BaseEntity.Query.DistanceCheckType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistanceCheckType {
    None,
    OnlyCenter,
    Bounds,
}

fn held(world: &World) -> Option<MutexGuard<'_, EntityTree>> {
    world.get_resource::<NetIndex>().map(|i| i.1.tree.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// The tree with every spawned entity in its cell; None before the world has its networkables.
// TODO(exact): a newcomer takes the cell it is in at the tree's next use, not at ServerInit; a save's load order isn't checked
fn tree(world: &World) -> Option<MutexGuard<'_, EntityTree>> {
    let mut t = held(world)?;
    for e in std::mem::take(&mut t.spawned) {
        let (x, z) = xz(world, e);
        t.grid.add(e, x, z);
    }
    Some(t)
}

fn xz(world: &World, e: Entity) -> (f32, f32) {
    let p = world_frame(world, e).0;
    (p.x, p.z)
}

/// port: BaseEntity.Query.EntityTree.Add — run from a component hook, before a child has its parent: see [`tree`].
#[crate::probe::hit]
pub fn add(world: &World, e: Entity) {
    if let Some(mut t) = held(world) {
        t.spawned.push(e);
    }
}

/// `Grid`'s part of `EntityTree.Move` (rsf-deploy vending/entity.rs).
pub fn move_entity(world: &World, e: Entity) -> Option<[(i32, i32); 2]> {
    let (x, z) = xz(world, e);
    tree(world)?.grid.move_to(e, x, z)
}

/// port: BaseEntity.Query.EntityTree.AddPlayer
#[crate::probe::hit]
pub fn add_player(world: &World, e: Entity) {
    if let Some(mut t) = tree(world) {
        let (x, z) = xz(world, e);
        t.players.add(e, x, z);
    }
}

/// port: BaseEntity.Query.EntityTree.Remove — a player also leaves `PlayerGrid` when `is_player`.
#[crate::probe::hit]
pub fn remove(world: &World, e: Entity, is_player: bool) {
    let player = is_player && world.get::<super::player::Player>(e).is_some();
    let Some(mut t) = tree(world) else { return };
    t.grid.remove(e);
    if player {
        t.players.remove(e);
    }
}

/// port: BaseEntity.Query.EntityTree.RemovePlayer
#[crate::probe::hit]
pub fn remove_player(world: &World, e: Entity) {
    if let Some(mut t) = tree(world) {
        t.players.remove(e);
    }
}

/// `GetInSphere<T>` (`OnlyCenter`): the entities `of` admits, in the grid's order.
// TODO(exact): only livestock asks here; building::vis::in_sphere (SocketMod_PlantCheck), which carries the port tag, orders by net id
pub fn get_in_sphere(world: &World, pos: PVec3, distance: f32, of: impl Fn(Entity) -> bool) -> Vec<Entity> {
    let mut r = get_in_sphere_fast(world, pos, distance, usize::MAX, of);
    narrow_list(world, pos, distance, &mut r, true);
    r
}

crate::probe::inventory::submit! {
    crate::watch::Static { path: "Query.Server[HitchTrough]", read: |w| listed(w, "HitchTrough"), set: Some(line_up) }
}
crate::probe::inventory::submit! {
    crate::watch::Static { path: "Query.Server[LiquidContainer]", read: |w| listed(w, "LiquidContainer"), set: Some(line_up) }
}

/// A vector's `Query.Server[Type]` (tools/tap/src/ProbeSphere.cs): the `class` entities of the grid.
fn listed(world: &World, class: &str) -> V {
    let all = get_in_sphere_fast(world, PVec3::ZERO, WORLD_SIZE, usize::MAX, |e| crate::deployable::ctx::is(world, e, class));
    V::Json(all.iter().filter_map(|&e| world.get::<Networkable>(e)).map(|n| n.id.0).collect())
}

fn line_up(world: &mut World, ids: &serde_json::Value) -> Result<(), String> {
    let index = &world.get_resource::<NetIndex>().ok_or("no NetIndex")?.0;
    let known = |id: &serde_json::Value| id.as_u64().and_then(|id| index.get(&NetId(id)).copied()).ok_or_else(|| format!("no entity {id}"));
    let es: Vec<Entity> = ids.as_array().ok_or("not a list")?.iter().map(known).collect::<Result<_, _>>()?;
    tree(world).ok_or("no tree")?.grid.line_up(&es);
    Ok(())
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
    tree(world).map_or_else(Vec::new, |t| t.grid.query(pos.x, pos.z, distance, cap, filter))
}

/// port: BaseEntity.Query.EntityTree.GetPlayersInSphereFast(Vector3,Single,BasePlayer[],Func)
#[crate::probe::hit]
pub fn get_players_in_sphere_fast(world: &World, pos: PVec3, distance: f32, cap: usize, filter: impl Fn(Entity) -> bool) -> Vec<Entity> {
    tree(world).map_or_else(Vec::new, |t| t.players.query(pos.x, pos.z, distance, cap, filter))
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
    tree(world).map_or((false, true), |t| t.players.any(pos.x, pos.z, distance, ignore, filter))
}
