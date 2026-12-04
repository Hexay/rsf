//! The static scene: the terrain, world-generation meshes and every map placement at boot in map
//! order, as vanilla creates its statics (RigidSim IDs, docs/physics/PHYSICS.md); entity colliders
//! (`entity_actors`); saved bodies only in the 32 m cells around each body.
//! Parts on layers a dropped item ignores are left out: Unity suppresses those pairs, so they
//! neither touch nor count towards sleep (research/physx-spike.md § Sleep rule).

use std::collections::HashSet;
use std::sync::Arc;

use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_physics::library::ColliderLibrary;
use rsf_physx::dropped::{DROPPED_LAYER, static_actor};

use super::entity_actors::Placed;
use super::{PhysxBody, Scene};
use crate::entity::Transform;

const CELL: f32 = 32.0;
const TERRAIN_LAYER: u8 = 23;

type Cell = (i32, i32);

pub struct Cells {
    pub(super) library: Arc<ColliderLibrary>,
    /// Cells around bodies: where saved bodies join.
    loaded_cells: HashSet<Cell>,
    pub(super) entities: EntityHashMap<Placed>,
    /// `sync_entities` has run once (the boot save's colliders exist).
    pub(super) synced: bool,
    /// Entity prefabs with a part PhysX refused (warned once).
    pub(super) failed: HashSet<u32>,
    /// The layers a dropped item collides with (its row of the layer matrix).
    pub(super) dropped_row: u32,
    /// Map-nested entities (placement prefab, entity, its statics) in map order, until a save load
    /// releases the paired ones (`entity_actors`).
    pub(super) map_entities: Vec<(u32, rsf_physics::library::NestedEntity, Vec<u32>)>,
}

pub(super) fn keeps(dropped_row: u32, layer: u8) -> bool {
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
        let mut map_entities = Vec::new();
        for pp in library.placed_world(key).iter().filter(|pp| keeps(row, pp.part.layer)) {
            let a = static_actor(pp, String::new());
            px.add_static(a.pose, &[a.shape()])?;
        }
        for (i, p) in rsf_physics::map_placements(map, &library).0.into_iter().enumerate() {
            let parts = library.placed_parts(p.id, p.position, p.rotation, p.scale);
            let mut ids = vec![None; parts.len()];
            for (k, pp) in parts.iter().enumerate().filter(|&(k, pp)| keeps(row, pp.part.layer) && p.keeps(k)) {
                let a = static_actor(pp, String::new());
                match px.add_static(a.pose, &[a.shape()]) {
                    Ok(id) => ids[k] = Some(id),
                    Err(e) => tracing::warn!("physx: placement {i} part {k}: {e}"),
                }
            }
            for n in library.nested_entities(p.id, p.position, p.rotation, p.scale) {
                let own = n.parts.iter().filter_map(|&k| ids.get(k as usize).copied().flatten()).collect();
                map_entities.push((p.id, n, own));
            }
        }
        Ok(Cells { library, loaded_cells: HashSet::new(), entities: EntityHashMap::default(), synced: false, failed: HashSet::new(), dropped_row: row, map_entities })
    }

    pub fn is_loaded(&self, p: Vec3) -> bool {
        self.loaded_cells.contains(&cell_of(p.x, p.z))
    }

    pub fn library(&self) -> &ColliderLibrary {
        &self.library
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
