//! The static scene, loaded lazily: the terrain and world-generation meshes at once, map
//! placements per 32 m cell around each body, entity colliders in loaded cells kept in step with
//! their entities. Insertion order does not change a single body's result (research/physx-spike.md
//! § Mapping 5); parts on layers a dropped item ignores are left out: Unity suppresses those pairs,
//! so they neither touch nor count towards sleep (§ Sleep rule).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::library::ColliderLibrary;
use rsf_physics::{Quat, Vec3};
use rsf_physx::dropped::{DROPPED_LAYER, static_actor};

use super::{PhysxBody, Scene};
use crate::entity::colliders::EntityColliders;
use crate::entity::{Networkable, Transform};

const CELL: f32 = 32.0;
const TERRAIN_LAYER: u8 = 23;

type Cell = (i32, i32);

struct Placement {
    id: u32,
    pos: Vec3,
    rot: Quat,
    scale: Vec3,
}

/// An entity's placed position, rotation (euler) and actors by part index.
type Placed = (Vec3, Vec3, Vec<(usize, u32)>);

pub struct Cells {
    library: Arc<ColliderLibrary>,
    placements: Vec<Placement>,
    /// Cell → (placement, part) whose bounds touch it.
    index: HashMap<Cell, Vec<(u32, u32)>>,
    loaded_cells: HashSet<Cell>,
    loaded: HashSet<(u32, u32)>,
    /// Entity → the transform its actors were placed at, and the actors by part index.
    entities: HashMap<Entity, Placed>,
    /// Entity prefabs with a part PhysX refused (warned once).
    failed: HashSet<u32>,
    /// The layers a dropped item collides with (its row of the layer matrix).
    dropped_row: u32,
}

fn keeps(dropped_row: u32, layer: u8) -> bool {
    layer != TERRAIN_LAYER && dropped_row & (1 << layer) != 0
}

fn cell_of(x: f32, z: f32) -> Cell {
    ((x / CELL).floor() as i32, (z / CELL).floor() as i32)
}

impl Cells {
    /// Adds the terrain and this map's world-generation meshes; indexes the map placements.
    pub fn new(map: &rsf_map::Map, library: Arc<ColliderLibrary>, px: &mut rsf_physx::World, collides: &crate::truth::layers::Matrix) -> Result<Cells, String> {
        let row = collides[DROPPED_LAYER as usize];
        let t = rsf_physx::statics::terrain(map, rsf_physx::statics::TerrainOpts::default())?;
        px.add_static(t.pose, &[t.shape()])?;
        let key = rsf_physics::library::map_key(map);
        for pp in library.placed_world(key).iter().filter(|pp| keeps(row, pp.part.layer)) {
            let a = static_actor(pp, String::new());
            px.add_static(a.pose, &[a.shape()])?;
        }
        let mut placements = Vec::new();
        let mut index: HashMap<Cell, Vec<(u32, u32)>> = HashMap::new();
        for (i, p) in rsf_physics::map_placements(map, &library).0.into_iter().enumerate() {
            let (pos, rot, scale) = (p.position, p.rotation, p.scale);
            for (k, pp) in library.placed_parts(p.id, pos, rot, scale).iter().enumerate() {
                if !keeps(row, pp.part.layer) || !p.keeps(k) {
                    continue;
                }
                let b = pp.geom.aabb();
                let (lo, hi) = (cell_of(b.min.x, b.min.z), cell_of(b.max.x, b.max.z));
                for cx in lo.0..=hi.0 {
                    for cz in lo.1..=hi.1 {
                        index.entry((cx, cz)).or_default().push((i as u32, k as u32));
                    }
                }
            }
            placements.push(Placement { id: p.id, pos, rot, scale });
        }
        Ok(Cells { library, placements, index, loaded_cells: HashSet::new(), loaded: HashSet::new(), entities: HashMap::new(), failed: HashSet::new(), dropped_row: row })
    }

    fn load(&mut self, cell: Cell, px: &mut rsf_physx::World) {
        if !self.loaded_cells.insert(cell) {
            return;
        }
        for &(i, k) in self.index.get(&cell).map_or(&[][..], Vec::as_slice) {
            if !self.loaded.insert((i, k)) {
                continue;
            }
            let p = &self.placements[i as usize];
            let parts = self.library.placed_parts(p.id, p.pos, p.rot, p.scale);
            if let Some(pp) = parts.get(k as usize) {
                let a = static_actor(pp, String::new());
                if let Err(e) = px.add_static(a.pose, &[a.shape()]) {
                    tracing::warn!("physx: placement {i} part {k}: {e}");
                }
            }
        }
    }

    pub fn is_loaded(&self, p: Vec3) -> bool {
        self.loaded_cells.contains(&cell_of(p.x, p.z))
    }

    pub fn library(&self) -> &ColliderLibrary {
        &self.library
    }

    /// `e`'s colliders at its new transform: each actor's `setGlobalPose`, as Unity syncs a moved
    /// static collider (no wake), when the same parts are placed; else rebuilt.
    fn place(&mut self, px: &mut rsf_physx::World, e: Entity, (prefab, pos, rot): (u32, Vec3, Vec3), (q, scale): (Quat, Vec3)) {
        let row = self.dropped_row;
        let parts = self.library.placed_parts(prefab, pos, q, scale);
        if let Some(old) = self.entities.get_mut(&e)
            && old.2.iter().all(|&(k, _)| parts.get(k).is_some_and(|pp| keeps(row, pp.part.layer)))
        {
            for &(k, id) in &old.2 {
                px.set_static_pose(id, rsf_physx::statics::pose(&parts[k]));
            }
            (old.0, old.1) = (pos, rot);
            return;
        }
        if let Some((_, _, ids)) = self.entities.remove(&e) {
            ids.into_iter().for_each(|(_, id)| px.remove_static(id));
        }
        let mut ids = Vec::new();
        for (k, pp) in parts.iter().enumerate().filter(|(_, pp)| keeps(row, pp.part.layer)) {
            let a = static_actor(pp, String::new());
            match px.add_static(a.pose, &[a.shape()]) {
                Ok(id) => ids.push((k, id)),
                Err(err) if self.failed.insert(prefab) => tracing::warn!("physx: entity prefab {prefab} at {pos:?}, part {:?}: {err}", pp.geom.aabb()),
                Err(_) => {}
            }
        }
        tracing::debug!(target: "physx_trace", "entity {e:?} prefab {prefab} at {pos:?} rot {rot:?}: {} statics", ids.len());
        self.entities.insert(e, (pos, rot, ids));
    }
}

/// The 3×3 cells around every body (pending ones included).
pub fn load_around_bodies(world: &mut World) {
    let mut q = world.query_filtered::<&Transform, With<PhysxBody>>();
    let mut cells: Vec<Cell> = q.iter(world).map(|t| cell_of(t.position.x, t.position.z)).collect();
    cells.extend(super::cars::positions(world).into_iter().map(|p| cell_of(p.x, p.z)));
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { world: px, cells: c, .. } = &mut *s;
    for (cx, cz) in cells {
        for dx in -1..=1 {
            for dz in -1..=1 {
                c.load((cx + dx, cz + dz), px);
            }
        }
    }
}

/// Entity colliders (`EntityColliders`) in loaded cells as statics: added, moved, removed with
/// their entities. Bodies' own entities are skipped.
pub fn sync_entities(world: &mut World) {
    // a sphere body (`ItemBody`: a crate, a fireball) is a Rigidbody in vanilla, never a static
    let mut q = world.query_filtered::<(Entity, &Networkable, &Transform), (With<EntityColliders>, Without<PhysxBody>, Without<crate::item_physics::ItemBody>)>();
    let mut seen: Vec<(Entity, u32, Vec3, Vec3)> = q.iter(world).map(|(e, n, t)| (e, n.prefab_id, t.position.into(), t.rotation.into())).collect();
    // a simulated car's hierarchy is its actor's shapes, not statics
    let cars: Vec<Entity> = world.get_non_send::<Scene>().map(|s| s.cars.iter().map(|c| c.e).collect()).unwrap_or_default();
    if !cars.is_empty() {
        seen.retain(|s| crate::vehicle::car_body_live::car_above(world, s.0).is_none_or(|c| !cars.contains(&c)));
    }
    let mut extra = Vec::with_capacity(seen.len());
    for s in &mut seen {
        let (pos, q) = crate::entity::child_colliders::pose(world, s.0);
        if world.get::<crate::entity::child_colliders::BodyChild>(s.0).is_some() {
            // a body child's Transform is parent-local: key it by its world pose
            (s.2, s.3) = (pos, rsf_physics::v3(q.x, q.y, q.z));
        }
        extra.push((q, crate::entity::bounds::scale_of(world, s.0)));
    }
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { world: px, cells: c, .. } = &mut *s;
    let mut alive = HashSet::new();
    for ((e, prefab, pos, rot), (q, scale)) in seen.into_iter().zip(extra) {
        if !c.is_loaded(pos) {
            continue;
        }
        alive.insert(e);
        if c.entities.get(&e).is_some_and(|(p, r, _)| *p == pos && *r == rot) {
            continue;
        }
        c.place(px, e, (prefab, pos, rot), (q, scale));
    }
    let gone: Vec<Entity> = c.entities.keys().filter(|e| !alive.contains(e)).copied().collect();
    for e in gone {
        if let Some((_, _, ids)) = c.entities.remove(&e) {
            ids.into_iter().for_each(|(_, id)| px.remove_static(id));
        }
    }
}
