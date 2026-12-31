//! The static scene: the terrain, world-generation meshes and every map placement at boot in map
//! order, as vanilla creates its statics (RigidSim IDs, docs/physics/PHYSICS.md); entity colliders
//! (`entity_actors`); saved bodies only in the 32 m cells around each body.
//! Parts on layers every body ignores are left out: Unity suppresses those pairs, so they
//! neither touch nor count towards sleep (research/physx-spike.md § Sleep rule).

use std::collections::HashSet;
use std::sync::Arc;

use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, PlacedPart, Trs};
use rsf_physics::math::unity::normalize_on_store;

use crate::building::skin::Skin;
use crate::deployable::signs::sculpture_mesh::{self, Marched};
use rsf_physics::{Quat, Vec3};
use rsf_physics::layers::layer;
use rsf_physx::dropped::{static_actor, trigger_actor};

use super::entity_actors::{Owned, Placed};
use super::{PhysxBody, Scene};
use crate::entity::Transform;
use crate::vehicle::mlrs::colliders::{Turn, turn};

const CELL: f32 = 32.0;
const TERRAIN_LAYER: u8 = 23;

type Cell = (i32, i32);

pub struct Cells {
    pub(super) library: Arc<ColliderLibrary>,
    /// Cells around bodies: where saved bodies join.
    loaded_cells: HashSet<Cell>,
    pub(super) entities: EntityHashMap<Placed>,
    pub(super) touched: super::entity_actors::Touched,
    /// `sync_entities` has run once (the boot save's colliders exist).
    pub(super) synced: bool,
    /// Entity prefabs with a part PhysX refused (warned once).
    pub(super) failed: HashSet<u32>,
    /// The layers some body collides with (`met_by_bodies`).
    pub(super) kept_layers: u32,
    /// Map-nested entities (placement prefab, entity, its statics) in map order, until a save load
    /// releases the paired ones (`entity_actors`).
    pub(super) map_entities: Vec<(u32, rsf_physics::library::NestedEntity, Vec<u32>)>,
}

/// The layers a body's solid colliders are on: gibs and fireballs, corpses, vehicles, dropped items.
const BODY_LAYERS: [u8; 6] = [layer::DEFAULT, layer::RAGDOLL, layer::VEHICLE_DETAILED, layer::VEHICLE_WORLD, layer::VEHICLE_LARGE, layer::PHYSICS_DEBRIS];

fn met_by_bodies(collides: &crate::truth::layers::Matrix) -> u32 {
    BODY_LAYERS.iter().fold(0, |row, &l| row | collides[usize::from(l)])
}

pub(super) fn keeps(kept_layers: u32, layer: u8) -> bool {
    layer != TERRAIN_LAYER && kept_layers & (1 << layer) != 0
}

/// `pp`'s actor when kept: a trigger (`trigger_actor`) or a solid static.
pub(super) fn part_actor(kept_layers: u32, pp: &PlacedPart, trigger: bool) -> Option<rsf_physx::statics::StaticActor> {
    if !keeps(kept_layers, pp.part.layer) {
        return None;
    }
    if trigger { trigger_actor(pp) } else { Some(static_actor(pp, String::new())) }
}

/// Prefab `prefab`'s solid and trigger (`true`) parts, placed, in creation order: one index space.
pub(super) fn placed_all(library: &ColliderLibrary, prefab: u32, pos: Vec3, q: Quat, scale: Vec3) -> Vec<(PlacedPart<'_>, bool)> {
    placed_in(library, library.creation_order(prefab), prefab, pos, q, scale)
}

/// The colliders of an entity: its prefab's, less those of nested entities no longer under it.
pub(super) struct Parts {
    pub prefab: u32,
    /// (trigger, index into the library's list)
    gone: Vec<(bool, u32)>,
    pub held: Option<usize>,
    pub marched: Option<Arc<Marched>>,
    /// A building block's: what its colliders come from, and each prefab of them at its pose under the block.
    pub skin: Option<Skin>,
    models: Vec<(u32, Vec3, Quat)>,
    /// An MLRS's launcher.
    pub turn: Option<Turn>,
}

/// The first index of each of `Parts::models`' colliders is a multiple of this.
const MODEL: usize = 1 << 16;

/// The index of a sculpture's marched block among [`Parts::placed`], after any of its prefab's.
pub(super) const MARCHED: usize = usize::MAX;

impl Parts {
    pub fn of(world: &World, e: Entity, prefab: u32) -> Parts {
        let (gone, held) = (crate::entity::nested_colliders::gone(world, e), crate::entity::nested_colliders::held(world, e));
        let models = crate::building::skin::models(world, e).unwrap_or_default();
        Parts { prefab, gone, held, marched: sculpture_mesh::marched(world, e), skin: world.get::<Skin>(e).copied(), models, turn: turn(world, e) }
    }

    /// `placed_all`'s, each with its index there, and the marched block.
    pub fn placed<'l>(&'l self, library: &'l ColliderLibrary, pos: Vec3, q: Quat, scale: Vec3) -> Vec<(usize, PlacedPart<'l>, bool)> {
        let list = |t: bool| if t { library.triggers(self.prefab) } else { library.prefab(self.prefab).unwrap_or_default() };
        let gone = |pp: &PlacedPart<'_>, trigger: bool| {
            self.gone.iter().any(|&(t, i)| t == trigger && list(t).get(i as usize).is_some_and(|p| std::ptr::eq(p, pp.part)))
        };
        let all = placed_all(library, self.prefab, pos, q, scale).into_iter().enumerate();
        let root = Trs { position: pos, rotation: normalize_on_store(q), scale };
        let marched = self.marched.as_ref().and_then(|m| m.part.placed(&m.mesh, &root)).map(|pp| (MARCHED, pp, false));
        let skin = (1..).zip(&self.models).flat_map(|(i, &(id, at, turn))| {
            let turn = rsf_physics::math::unity::mul_hierarchy(q, turn);
            placed_all(library, id, pos + q.rotate(at), turn, Vec3::ONE).into_iter().enumerate().map(move |(k, (pp, t))| (i * MODEL + k, pp, t))
        });
        let turned = |pp: PlacedPart<'l>, t: bool| {
            let posed = self.turn.and_then(|n| n.posed(pp.part));
            posed.and_then(|p| library.placed_as(&pp, &p, &root, t)).unwrap_or(pp)
        };
        all.filter(|(_, (pp, t))| !gone(pp, *t)).map(|(k, (pp, t))| (k, turned(pp, t), t)).chain(skin).chain(marched).collect()
    }
}

/// `placed_all` in the order `Object.Instantiate` joins them to a dynamic prefab's Rigidbody.
pub(super) fn placed_instantiated(library: &ColliderLibrary, prefab: u32, pos: Vec3, q: Quat, scale: Vec3) -> Vec<(PlacedPart<'_>, bool)> {
    placed_in(library, library.instantiate_order(prefab), prefab, pos, q, scale)
}

fn placed_in(library: &ColliderLibrary, order: Vec<(bool, u32)>, prefab: u32, pos: Vec3, q: Quat, scale: Vec3) -> Vec<(PlacedPart<'_>, bool)> {
    let mut solids: Vec<Option<PlacedPart<'_>>> = library.placed_parts(prefab, pos, q, scale).into_iter().map(Some).collect();
    let mut triggers: Vec<Option<PlacedPart<'_>>> = library.placed_triggers(prefab, pos, q, scale).into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|(t, k)| {
            let list = if t { &mut triggers } else { &mut solids };
            list.get_mut(k as usize).and_then(Option::take).map(|pp| (pp, t))
        })
        .collect()
}

fn cell_of(x: f32, z: f32) -> Cell {
    // as-ok: our own broadphase cells over finite world coords
    ((x / CELL).floor() as i32, (z / CELL).floor() as i32)
}

impl Cells {
    /// World bounds (`Collider.bounds`) of `owned`, a shape of `what`'s actor at `pos`, `q`, `scale`, indexed as
    /// `entity_actors` builds them; None for a trigger (never a contact).
    pub(super) fn part_bounds(&self, what: &Parts, (pos, q, scale): (Vec3, Quat, Vec3), owned: Owned) -> Option<rsf_physics::Aabb> {
        let parts = what.placed(&self.library, pos, q, scale);
        let part = match owned {
            Owned::Part(k) => parts.iter().find(|p| p.0 == k),
            Owned::Kept(i) => parts.iter().filter(|(_, pp, t)| part_actor(self.kept_layers, pp, *t).is_some()).nth(i),
        };
        part.filter(|(_, _, trigger)| !trigger).map(|(_, pp, _)| pp.geom.aabb())
    }

    /// Adds the terrain, this map's world-generation meshes and its placements' kept parts.
    pub fn new(map: &rsf_map::Map, library: Arc<ColliderLibrary>, px: &mut rsf_physx::World, collides: &crate::truth::layers::Matrix) -> Result<Cells, String> {
        let row = met_by_bodies(collides);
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
            let triggers = library.placed_triggers(p.id, p.position, p.rotation, p.scale);
            let (mut ids, mut tids) = (vec![None; parts.len()], vec![None; triggers.len()]);
            // BiomeVisuals: the asset's variant spawns with the prefab, the pick wakes after
            let created = |list: &[u32], swapped: &[u32], k: usize| list.binary_search(&(k as u32)).is_err() || swapped.binary_search(&(k as u32)).is_ok();
            for (trigger, k) in library.creation_order(p.id) {
                let k = k as usize;
                if trigger {
                    let Some(pp) = triggers.get(k).filter(|_| created(&p.gone.triggers, &p.swapped.triggers, k)) else { continue };
                    if let Some(a) = part_actor(row, pp, true) {
                        tids[k] = px.add_static(a.pose, &[a.shape()]).ok();
                    }
                    continue;
                }
                let Some(pp) = parts.get(k).filter(|pp| keeps(row, pp.part.layer) && created(&p.gone.solids, &p.swapped.solids, k)) else { continue };
                let a = static_actor(pp, String::new());
                match px.add_static(a.pose, &[a.shape()]) {
                    Ok(id) => ids[k] = Some(id),
                    Err(e) => tracing::warn!("physx: placement {i} part {k}: {e}"),
                }
            }
            for pp in library.placed_variants(p.id, &p.woken, p.position, p.rotation, p.scale).iter().filter(|pp| keeps(row, pp.part.layer)) {
                let a = static_actor(pp, String::new());
                if let Err(e) = px.add_static(a.pose, &[a.shape()]) {
                    tracing::warn!("physx: placement {i} biome variant part: {e}");
                }
            }
            for (list, swapped) in [(&mut ids, &p.swapped.solids), (&mut tids, &p.swapped.triggers)] {
                swapped.iter().filter_map(|&k| list.get_mut(k as usize)?.take()).for_each(|id| px.remove_static(id));
            }
            for n in library.nested_entities(p.id, p.position, p.rotation, p.scale) {
                let solid = n.parts.iter().filter_map(|&k| ids.get(k as usize).copied().flatten());
                let own = solid.chain(n.triggers.iter().filter_map(|&k| tids.get(k as usize).copied().flatten())).collect();
                map_entities.push((p.id, n, own));
            }
        }
        Ok(Cells { library, loaded_cells: HashSet::new(), entities: EntityHashMap::default(), touched: Default::default(), synced: false, failed: HashSet::new(), kept_layers: row, map_entities })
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
    cells.extend(super::cars::positions(world).into_iter().chain(super::rides::positions(world)).map(|p| cell_of(p.x, p.z)));
    load_around(world, cells);
}

/// Loads the cells around `points` (x, z).
pub(super) fn load_around_points(world: &mut World, points: impl IntoIterator<Item = (f32, f32)>) {
    let cells = points.into_iter().map(|(x, z)| cell_of(x, z)).collect();
    load_around(world, cells);
}

fn load_around(world: &mut World, cells: Vec<Cell>) {
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    for (cx, cz) in cells {
        for dx in -1..=1 {
            for dz in -1..=1 {
                // a body flung to ±inf saturates its cell: neighbours past i32 hold nothing
                if let (Some(x), Some(z)) = (cx.checked_add(dx), cz.checked_add(dz)) {
                    s.cells.loaded_cells.insert((x, z));
                }
            }
        }
    }
}
