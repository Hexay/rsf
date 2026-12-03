//! The static scene: the terrain, world-generation meshes and every map placement at boot in map
//! order, as vanilla creates its statics (RigidSim IDs, docs/physics/PHYSICS.md); entity colliders
//! from spawn to kill in spawn order; saved bodies only in the 32 m cells around each body.
//! Parts on layers a dropped item ignores are left out: Unity suppresses those pairs, so they
//! neither touch nor count towards sleep (research/physx-spike.md § Sleep rule).

use std::collections::HashSet;
use std::sync::Arc;

use bevy_ecs::entity::{EntityHashMap, EntityHashSet};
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

/// An entity's placed position, rotation (euler), net id and actors by part index.
struct Placed {
    pos: Vec3,
    rot: Vec3,
    uid: u64,
    ids: Vec<(usize, u32)>,
}

pub struct Cells {
    library: Arc<ColliderLibrary>,
    /// Cells around bodies: where saved bodies join.
    loaded_cells: HashSet<Cell>,
    entities: EntityHashMap<Placed>,
    /// Collider entities vanilla keeps on a Rigidbody, never placed as statics.
    skipped: EntityHashSet,
    /// `sync_entities` has run once (the boot save's colliders exist).
    synced: bool,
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
    /// Adds the terrain, this map's world-generation meshes and its placements' kept parts.
    pub fn new(map: &rsf_map::Map, library: Arc<ColliderLibrary>, px: &mut rsf_physx::World, collides: &crate::truth::layers::Matrix) -> Result<Cells, String> {
        let row = collides[DROPPED_LAYER as usize];
        let t = rsf_physx::statics::terrain(map, rsf_physx::statics::TerrainOpts::default())?;
        px.add_static(t.pose, &[t.shape()])?;
        let key = rsf_physics::library::map_key(map);
        for pp in library.placed_world(key).iter().filter(|pp| keeps(row, pp.part.layer)) {
            let a = static_actor(pp, String::new());
            px.add_static(a.pose, &[a.shape()])?;
        }
        for (i, p) in rsf_physics::map_placements(map, &library).0.into_iter().enumerate() {
            let parts = library.placed_parts(p.id, p.position, p.rotation, p.scale);
            for (k, pp) in parts.iter().enumerate().filter(|&(k, pp)| keeps(row, pp.part.layer) && p.keeps(k)) {
                let a = static_actor(pp, String::new());
                if let Err(e) = px.add_static(a.pose, &[a.shape()]) {
                    tracing::warn!("physx: placement {i} part {k}: {e}");
                }
            }
        }
        Ok(Cells { library, loaded_cells: HashSet::new(), entities: EntityHashMap::default(), skipped: EntityHashSet::default(), synced: false, failed: HashSet::new(), dropped_row: row })
    }

    pub fn is_loaded(&self, p: Vec3) -> bool {
        self.loaded_cells.contains(&cell_of(p.x, p.z))
    }

    pub fn library(&self) -> &ColliderLibrary {
        &self.library
    }

    /// `e`'s colliders at its new transform: each actor's `setGlobalPose`, as Unity syncs a moved
    /// static collider (no wake), when the same parts are placed; else rebuilt.
    fn place(&mut self, px: &mut rsf_physx::World, e: Entity, (prefab, pos, rot, uid): (u32, Vec3, Vec3, u64), (q, scale): (Quat, Vec3)) {
        let row = self.dropped_row;
        let parts = self.library.placed_parts(prefab, pos, q, scale);
        if let Some(old) = self.entities.get_mut(&e)
            && old.ids.iter().all(|&(k, _)| parts.get(k).is_some_and(|pp| keeps(row, pp.part.layer)))
        {
            for &(k, id) in &old.ids {
                px.set_static_pose(id, rsf_physx::statics::pose(&parts[k]));
            }
            (old.pos, old.rot) = (pos, rot);
            return;
        }
        if let Some(old) = self.entities.remove(&e) {
            old.ids.into_iter().for_each(|(_, id)| px.remove_static(id));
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
        self.entities.insert(e, Placed { pos, rot, uid, ids });
    }
}

/// Marks the 3×3 cells around every body (pending ones included) loaded for saved bodies.
pub fn load_around_bodies(world: &mut World) {
    let mut q = world.query_filtered::<&Transform, With<PhysxBody>>();
    let mut cells: Vec<Cell> = q.iter(world).map(|t| cell_of(t.position.x, t.position.z)).collect();
    cells.extend(super::cars::positions(world).into_iter().map(|p| cell_of(p.x, p.z)));
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    for (cx, cz) in cells {
        for dx in -1..=1 {
            for dz in -1..=1 {
                s.cells.loaded_cells.insert((cx + dx, cz + dz));
            }
        }
    }
}

/// Entity colliders (`EntityColliders`) as statics from spawn to kill, moved with their entities,
/// in vanilla's creation order: on the first sync (the boot save loading) `load_order`'s file
/// order, afterwards net id order (a live spawn's net id is its spawn order). Kills release in net
/// id order too (RigidSim IDs, PHYSICS.md). Bodies' own entities are skipped.
pub fn sync_entities(world: &mut World) {
    // a sphere body (`ItemBody`: a crate, a fireball) is a Rigidbody in vanilla, never a static
    let mut q = world.query_filtered::<(Entity, &Networkable, &Transform), (With<EntityColliders>, Without<PhysxBody>, Without<crate::item_physics::ItemBody>)>();
    let mut seen: Vec<(Entity, u32, Vec3, Vec3, u64)> = q.iter(world).map(|(e, n, t)| (e, n.prefab_id, t.position.into(), t.rotation.into(), n.id.0)).collect();
    let Some(first) = world.get_non_send::<Scene>().map(|s| !s.cells.synced) else { return };
    if first {
        let rank: EntityHashMap<usize> = crate::vehicle::attached_modules::load_order(world).into_iter().enumerate().map(|(i, e)| (e, i)).collect();
        seen.sort_by_key(|x| (rank.get(&x.0).copied().unwrap_or(usize::MAX), x.4));
    } else {
        seen.sort_unstable_by_key(|x| (x.4, x.0));
    }
    // (index into seen, world rotation, scale) of each entity new or moved since its placement
    let mut todo = Vec::new();
    let mut skip = Vec::new();
    {
        let Some(s) = world.get_non_send::<Scene>() else { return };
        let prefabs = world.get_resource::<crate::truth::Prefabs>();
        let same = |x: &(Entity, u32, Vec3, Vec3, u64)| s.cells.entities.get(&x.0).is_some_and(|p| p.pos == x.2 && p.rot == x.3);
        for (i, x) in seen.iter_mut().enumerate() {
            if s.cells.skipped.contains(&x.0) {
                continue;
            }
            let child = world.get::<crate::entity::child_colliders::BodyChild>(x.0).is_some();
            if !child && same(x) {
                continue;
            }
            // a Rigidbody (a car and its hierarchy, a loose module) is one dynamic actor in vanilla, never statics
            if !s.cells.entities.contains_key(&x.0)
                && (prefabs.and_then(|p| p.get(x.1)).is_some_and(|p| p.components.root_body().is_some())
                    || crate::vehicle::car_body_live::car_above(world, x.0).is_some())
            {
                skip.push(x.0);
                continue;
            }
            let (pos, q) = crate::entity::child_colliders::pose(world, x.0);
            if child {
                // a body child's Transform is parent-local: key it by its world pose
                (x.2, x.3) = (pos, rsf_physics::v3(q.x, q.y, q.z));
                if same(x) {
                    continue;
                }
            }
            todo.push((i, q, crate::entity::bounds::scale_of(world, x.0)));
        }
    }
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { world: px, cells: c, .. } = &mut *s;
    c.synced = true;
    c.skipped.extend(skip);
    for (i, q, scale) in todo {
        let (e, prefab, pos, rot, uid) = seen[i];
        c.place(px, e, (prefab, pos, rot, uid), (q, scale));
    }
    let alive: EntityHashSet = seen.iter().map(|x| x.0).collect();
    c.skipped.retain(|e| alive.contains(e));
    let mut gone: Vec<(u64, Entity)> = c.entities.iter().filter(|&(e, _)| !alive.contains(e)).map(|(e, p)| (p.uid, *e)).collect();
    gone.sort_unstable();
    for (_, e) in gone {
        if let Some(p) = c.entities.remove(&e) {
            p.ids.into_iter().for_each(|(_, id)| px.remove_static(id));
        }
    }
}
