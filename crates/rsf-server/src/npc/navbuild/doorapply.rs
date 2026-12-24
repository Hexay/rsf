//! `RustNavDoorGates`' write side: `ApplyDoors`, `ApplyGroupToNavmesh`, `SetDoorObbFlags` and the
//! tile reasserts (`OnTileBuilt`, `FlushTileReasserts`, `ReassertAll`).

use bevy_ecs::prelude::*;
use rsf_nav::NavMesh;
use rsf_nav::build::params::{Bounds, Grid};
use rsf_nav::build::tile::mul_point;
use rsf_nav::edit::DoorObb;

use super::{BLOCKED, Door, DoorGates, MAX_OWNERS, MAX_REFS, Meshes, OPEN_STATE, REASSERTS_PER_TICK, expanded};
use crate::probe::V;
use rsf_ai::agent::space::{self, NavSpace};

crate::probe::inventory::submit! { crate::probe::Port("Rust.Ai.Gen2.Nav.RustNavDoorGates.ApplyDoors") }

/// The independent navmesh a group writes to, among every one's `GetBounds()`.
struct Own<'a> {
    index: usize,
    regions: &'a [Option<Bounds>],
    space: Option<NavSpace>,
}

/// `IndependantNavmesh.FindNavmeshAtPosition` over `regions`.
fn find(regions: &[Option<Bounds>], p: [f32; 3]) -> Option<usize> {
    regions.iter().position(|r| r.is_some_and(|b| b.contains(p)))
}

fn position(world: &World, e: Entity) -> Option<[f32; 3]> {
    world.get::<crate::entity::Transform>(e).map(|t| [t.position.x, t.position.y, t.position.z])
}

/// `GatherOwnerPositions`' result: `-2` (`OwnersDeferred`) or the slice of the group's positions.
#[derive(Clone, Copy)]
enum Owners {
    Deferred,
    None,
    At(usize, usize),
}

/// port: Vector2.Normalize() (Mono sums the squares in double)
#[crate::probe::hit]
fn axis_xz(right: [f32; 3]) -> [f32; 2] {
    let (x, z) = (right[0], right[2]);
    if x * x + z * z < 0.0001 {
        return [1.0, 0.0];
    }
    let mag = (f64::from(x) * f64::from(x) + f64::from(z) * f64::from(z)).sqrt() as f32;
    if mag > 1e-5 { [x / mag, z / mag] } else { [0.0, 0.0] }
}

impl DoorGates {
    /// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.ApplyDoors
    /// The default navmesh's group, then each independent navmesh's doors, in first-door order.
    #[crate::probe::hit]
    pub(super) fn apply_doors(&mut self, world: &World, m: &mut Meshes<'_>, seeds: Vec<Entity>, neighbours: bool) {
        let _probe = crate::probe::call(world, "Rust.Ai.Gen2.Nav.RustNavDoorGates.ApplyDoors", |w| crate::probe::Site {
            ent: None,
            user: None,
            v: vec![("seeds", V::Json(seeds.iter().map(|&e| V::ent(w, e).json()).collect())), ("applyNeighbours", neighbours.into())],
        });
        let mut list: Vec<Entity> = Vec::new();
        for e in seeds {
            if world.get_entity(e).is_ok() && !list.contains(&e) {
                list.push(e);
            }
        }
        if neighbours {
            for k in 0..list.len() {
                let Some(i) = self.index(list[k]) else { continue };
                for o in self.owners(world, i) {
                    if !list.contains(&o) {
                        list.push(o);
                    }
                }
            }
        }
        if list.is_empty() {
            return;
        }
        self.apply_group(world, m.default, None, &list);
        let regions: Vec<Option<Bounds>> = m.ind.iter().map(|x| x.region()).collect();
        let at: Vec<Option<usize>> = list.iter().map(|&e| find(&regions, position(world, e)?)).collect();
        let mut done = Vec::new();
        for i in at.iter().copied().flatten() {
            if done.contains(&i) {
                continue;
            }
            done.push(i);
            let group: Vec<Entity> = list.iter().zip(&at).filter(|x| *x.1 == Some(i)).map(|x| *x.0).collect();
            let own = Own { index: i, regions: &regions, space: m.ind[i].space };
            if let Some(nav) = m.ind[i].nav.as_mut() {
                self.apply_group(world, nav.get_mut(), Some(&own), &group);
            }
        }
    }

    /// port: RustNavDoorGates.ApplyGroupToNavmesh
    #[crate::probe::hit]
    fn apply_group(&mut self, world: &World, nav: &mut NavMesh, own: Option<&Own<'_>>, list: &[Entity]) {
        let mut positions = Vec::new();
        let cached = |g: &Self, e| own.is_none() && g.from_ref_cache(world, e);
        let owners: Vec<Owners> = list.iter().map(|&e| if cached(self, e) { Owners::Deferred } else { self.gather(world, own, e, &mut positions) }).collect();
        let doors: Vec<Option<Door>> = list.iter().map(|&e| self.door(world, e)).collect();
        for k in 0..list.len() {
            if let Some(leaf) = doors[k].as_ref().and_then(|d| d.geo.leaf_region) {
                self.set_obb(world, nav, own, list[k], doors[k].as_ref(), &leaf, OPEN_STATE, 6, &positions, owners[k]);
            }
        }
        for state in OPEN_STATE..=BLOCKED {
            for k in 0..list.len() {
                if let Some(ap) = doors[k].as_ref().filter(|d| d.state == state).map(|d| d.geo.aperture) {
                    self.set_obb(world, nav, own, list[k], doors[k].as_ref(), &ap, state, 3, &positions, owners[k]);
                }
            }
        }
        for k in 0..list.len() {
            let Some(d) = doors[k].as_ref().filter(|d| d.geo.leaf_region.is_some() && d.open) else { continue };
            for slab in d.geo.active_slabs(d.reserved1).to_vec() {
                self.set_obb(world, nav, own, list[k], Some(d), &slab, BLOCKED, 6, &positions, owners[k]);
            }
        }
    }

    /// port: RustNavDoorGates.WillWriteFromRefCache
    #[crate::probe::hit]
    fn from_ref_cache(&self, world: &World, e: Entity) -> bool {
        let leaf = self.door(world, e).is_none_or(|d| d.geo.leaf_region.is_some());
        !leaf && self.index(e).is_some_and(|i| self.doors[i].refs.is_some())
    }

    /// port: RustNavDoorGates.GatherOwnerPositions
    #[crate::probe::hit]
    fn gather(&mut self, world: &World, own: Option<&Own<'_>>, e: Entity, out: &mut Vec<[f32; 3]>) -> Owners {
        let Some(i) = self.index(e).filter(|_| self.door(world, e).is_some()) else { return Owners::None };
        let start = out.len();
        for o in self.owners(world, i) {
            if out.len() - start == MAX_OWNERS {
                break;
            }
            if let Some(p) = position(world, o).filter(|&p| own.is_none_or(|w| find(w.regions, p) == Some(w.index))) {
                out.push(space::to_nav(own.and_then(|w| w.space.as_ref()), p));
            }
        }
        Owners::At(start, out.len() - start)
    }

    /// port: RustNavDoorGates.SetDoorObbFlags
    #[crate::probe::hit]
    #[allow(clippy::too_many_arguments)]
    fn set_obb(&mut self, world: &World, nav: &mut NavMesh, own: Option<&Own<'_>>, e: Entity, d: Option<&Door>, local: &Bounds, state: i32, area: i32, positions: &[[f32; 3]], owners: Owners) {
        let (Some(d), false) = (d, matches!(owners, Owners::None)) else { return };
        let cached = if area == 3 && own.is_none() { self.index(e) } else { None };
        if let Some(refs) = cached.and_then(|i| self.doors[i].refs.clone()) {
            if refs.is_empty() || nav.set_door_flags_for_refs(&refs, state) >= 0 {
                return;
            }
            self.doors[cached.unwrap_or(0)].refs = None;
        }
        let owners: Vec<[f32; 3]> = match owners {
            Owners::At(s, n) => positions[s..s + n].to_vec(),
            _ => {
                let mut v = Vec::new();
                match self.gather(world, own, e, &mut v) {
                    Owners::At(..) => v,
                    _ => return,
                }
            }
        };
        let c = mul_point(&d.m, local.center);
        let half: [f32; 3] = std::array::from_fn(|i| local.extents[i] * d.scale[i].abs() + 0.1);
        let max_out = if cached.is_some() { MAX_REFS } else { 0 };
        let s = own.and_then(|w| w.space.as_ref());
        let (center, axis) = (space::to_nav(s, [c.x, c.y, c.z]), axis_xz(space::dir_to_nav(s, d.right)));
        let obb = DoorObb { center, half_extents: half, axis, state, area, owner: space::to_nav(s, d.pos), owners, max_out };
        let (_, refs) = nav.set_door_flags(&obb);
        if let Some(c) = self.check.as_mut().filter(|_| own.is_none()) {
            c.write(self.frame, &obb, refs.len());
        }
        // gotcha: rsf-nav caps refs at max_out, so a >64 count caches as 64 (vanilla: uncached)
        if let Some(i) = cached {
            self.doors[i].refs = Some(refs);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.OnTileBuilt
    #[crate::probe::hit]
    pub fn on_tile_built(&mut self, world: &World, grid: &Grid, t: [i32; 2]) {
        let region = expanded(&grid.tile_bounds(t[0], t[1]), 10.0);
        for e in self.reaching(world, &region, 0.0, None) {
            if let Some(i) = self.index(e) {
                self.doors[i].refs = None;
            }
            let Some(d) = self.door(world, e) else { continue };
            let keep_blocked = d.state == BLOCKED && (d.geo.leaf_region.is_none() || !d.open);
            if !keep_blocked && !self.pending.contains(&e) {
                self.pending.push(e);
            }
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.FlushTileReasserts
    #[crate::probe::hit]
    pub fn flush_reasserts(&mut self, world: &World, nav: &mut Meshes<'_>, complete: bool) {
        let n = if complete { self.pending.len() } else { self.pending.len().min(REASSERTS_PER_TICK) };
        let batch: Vec<Entity> = self.pending.drain(..n).collect();
        self.apply_doors(world, nav, batch, false);
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.ReassertInBounds
    #[crate::probe::hit]
    pub fn reassert_in_bounds(&mut self, world: &World, nav: &mut Meshes<'_>, b: &Bounds) {
        if self.doors.is_empty() {
            return;
        }
        let near = self.reaching(world, &expanded(b, 10.0), 0.0, None);
        self.apply_doors(world, nav, near, false);
    }

    /// [`Self::reassert_in_bounds`] of a navmesh whose tiles landed before the det start save, so unchecked.
    pub fn reassert_boot(&mut self, world: &World, nav: &mut Meshes<'_>, b: &Bounds) {
        let check = self.check.take();
        self.reassert_in_bounds(world, nav, b);
        self.check = check;
    }

    /// `ReassertAll` once, on the builder's first tick (vanilla: when the default navmesh is set).
    pub fn reassert_once(&mut self, world: &World, nav: &mut Meshes<'_>) {
        if !std::mem::replace(&mut self.reasserted, true) {
            self.reassert_all(world, nav);
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.ReassertAll
    /// Unchecked: vanilla's ran before the det start save.
    #[crate::probe::hit]
    fn reassert_all(&mut self, world: &World, nav: &mut Meshes<'_>) {
        self.pending.clear();
        let all: Vec<Entity> = self.doors.iter().map(|d| d.e).collect();
        let check = self.check.take();
        self.apply_doors(world, nav, all, false);
        self.check = check;
    }
}
