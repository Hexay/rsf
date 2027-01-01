//! A world from a `.map`: its terrain, and every placed prefab's colliders as `World.Spawn` places
//! them (World.cs:529 `SpawnPrefabData` → `Prefab.Spawn(position, rotation, scale)`), less what
//! the prefabs' destroying components remove at load (`library::destroy`).

use super::PhysicsWorld;
use crate::library::{ColliderLibrary, Destroyed, drop_indices, map_key};
use crate::math::unity::euler;
use crate::math::{Quat, Vec3, v3};
use crate::shape::{Collider, Volume};
use crate::terrain::Terrain;

#[derive(Clone, Copy, Debug, Default)]
pub struct MapBuild {
    pub placements: usize,
    /// Placements whose prefab has at least one collider in the library.
    pub with_colliders: usize,
    /// World-generation colliders (road meshes) baked for this map (`library::map_key`).
    pub generated: usize,
    pub colliders: usize,
    /// The library knows this map's `World.Seed`, so destroying components ran.
    pub seeded: bool,
    /// Solid colliders the destroying components removed.
    pub destroyed: usize,
}

/// A `.map` placement's root transform; `PrefabData.rotation` is Euler degrees, converted by
/// `Quaternion.Euler`.
fn placement(p: &rsf_map::Prefab) -> (Vec3, Quat, Vec3) {
    (
        v3(p.position.x, p.position.y, p.position.z),
        euler(p.rotation.x, p.rotation.y, p.rotation.z),
        v3(p.scale.x, p.scale.y, p.scale.z),
    )
}

/// One `.map` placement as the world builds it: prefab, root transform, and the part indices its
/// destroying components removed.
pub struct MapPlacement {
    pub id: u32,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    pub gone: Destroyed,
    /// The `BiomeVisuals` variants it woke (`ColliderLibrary::biome_pick`), whose solids follow
    /// the library's (`placed_variants`).
    pub woken: Vec<(u16, u8)>,
    /// The part of `gone` the `BiomeVisuals` choice destroyed (created first, then destroyed).
    pub swapped: Destroyed,
}

impl MapPlacement {
    /// Whether solid part `k` (`ColliderLibrary::placed_parts` order) survived the load.
    pub fn keeps(&self, k: usize) -> bool {
        self.gone.solids.binary_search(&(k as u32)).is_err()
    }
}

/// Every placement of `map`, destroying components run when the library knows its seed (`None`
/// in the second value otherwise). Every reader that places map statics goes through this.
pub fn map_placements(map: &rsf_map::Map, library: &ColliderLibrary) -> (Vec<MapPlacement>, bool) {
    let seed = library.world_seed(map_key(map));
    let volumes = seed.map_or_else(Vec::new, |_| monument_volumes(map, library));
    let list = map
        .world
        .prefabs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (position, rotation, scale) = placement(p);
            let mut gone = match seed {
                Some(seed) => library.destroyed(p.id, position, rotation, scale, seed, |at| blocked_by_monument(&volumes, i, at)),
                None => Destroyed::default(),
            };
            let pick = library.biome_pick(p.id, position, rotation, scale, |at| rsf_map::biome_max_type(map, at.x, at.z));
            gone.merge(pick.gone.clone());
            MapPlacement { id: p.id, position, rotation, scale, gone, woken: pick.added, swapped: pick.gone }
        })
        .collect();
    (list, seed.is_some())
}

/// The map's Prevent_Building colliders whose tag names a monument, with their placement index.
// TODO: autoFindMonument tags (oil rigs, underwater labs) bake no name, so they never block here.
fn monument_volumes(map: &rsf_map::Map, library: &ColliderLibrary) -> Vec<(usize, Collider)> {
    let mut out = Vec::new();
    for (i, p) in map.world.prefabs.iter().enumerate() {
        let (pos, rot, scale) = placement(p);
        let mut placed = Vec::new();
        library.instantiate_prevent(p.id, pos, rot, scale, &mut placed);
        out.extend(placed.into_iter().filter(|(_, t)| !t.monument.is_empty()).map(|(c, _)| (i, c)));
    }
    out
}

/// port: ConstructionErrors.IsBuildBlockedByMonument as placement `i`'s `Start` sees it: an r 0.1
/// overlap with a monument volume spawned before it. `World.Spawn` spawns in 0.2 s slices and
/// `Start` runs after each slice, so a monument later in the same slice would count too; slices
/// are wall-clock, so ours takes earlier placements only (m2: the lighthouse, placement 781,
/// leaves pole 38's wires standing in vanilla).
fn blocked_by_monument(volumes: &[(usize, Collider)], i: usize, at: Vec3) -> bool {
    let probe = Volume::Sphere { center: at, radius: 0.1 };
    volumes.iter().any(|(owner, c)| *owner < i && c.geom.overlaps(&probe))
}

impl PhysicsWorld {
    /// Whether the collider is a `GenerateRoadMeshes` "Road Mesh".
    pub fn is_road_mesh(&self, collider: super::ColliderRef) -> bool {
        matches!(collider, super::ColliderRef::Static(i) if self.roads.contains(&i))
    }

    /// A map static's `library::Surfaces` name index (0: none).
    pub fn static_surface(&self, index: u32) -> u32 {
        self.surfaces.get(index as usize).copied().unwrap_or(0)
    }

    /// The prefab id of the map placement a static collider belongs to.
    pub fn placement_prefab(&self, collider: super::ColliderRef) -> Option<u32> {
        let super::ColliderRef::Static(i) = collider else { return None };
        let k = self.placed.partition_point(|&(first, _)| first <= i);
        self.placed.get(k.checked_sub(1)?).map(|p| p.1).filter(|&id| id != 0)
    }

    pub fn from_map(
        map: &rsf_map::Map,
        library: &ColliderLibrary,
    ) -> Result<(PhysicsWorld, MapBuild), String> {
        let terrain = Terrain::from_map(map)?;
        let mut statics: Vec<Collider> = Vec::new();
        let mut excludes = Vec::new();
        let mut ignores = Vec::new();
        let mut water = Vec::new();
        let mut prevent = Vec::new();
        let mut triggers = Vec::new();
        let (placements, seeded) = map_placements(map, library);
        let mut report = MapBuild {
            placements: placements.len(),
            seeded,
            ..MapBuild::default()
        };
        let (mut nested, mut surfaces, mut placed) = (Vec::new(), Vec::new(), Vec::new());
        for (at, MapPlacement { id, position, rotation, scale, gone, woken, .. }) in (0u32..).zip(placements) {
            let before = (statics.len(), ignores.len(), prevent.len(), triggers.len(), water.len());
            placed.push((before.0 as u32, id));
            for n in library.nested_entities(id, position, rotation, scale) {
                // a kept part's static index: the placement's first plus the kept parts before it
                let idx = n.parts.iter().filter(|p| gone.solids.binary_search(p).is_err()).map(|&p| (before.0 + p as usize - gone.solids.partition_point(|&g| g < p)) as u32).collect();
                nested.push((id, n, idx));
            }
            library.instantiate_static(id, position, rotation, scale, &mut statics, &mut excludes);
            library.instantiate_variants(id, &woken, position, rotation, scale, &mut statics, &mut excludes);
            library.instantiate_ignores(id, position, rotation, scale, &mut ignores);
            library.instantiate_prevent(id, position, rotation, scale, &mut prevent);
            prevent[before.2..].iter_mut().for_each(|(_, tag)| tag.placement = at);
            library.instantiate_triggers(id, position, rotation, scale, 0, &mut triggers);
            library.instantiate_water_ignores(id, position, rotation, scale, 0, &mut water);
            if !gone.is_empty() {
                let placed = statics.len();
                drop_indices(&mut statics, before.0, &gone.solids);
                drop_indices(&mut excludes, before.0, &gone.solids);
                drop_indices(&mut ignores, before.1, &gone.ignores);
                drop_indices(&mut prevent, before.2, &gone.prevent);
                drop_indices(&mut triggers, before.3, &gone.triggers);
                drop_indices(&mut water, before.4, &gone.water);
                report.destroyed += placed - statics.len();
            }
            let kept = (0u32..).zip(library.part_surfaces(id)).filter(|(p, _)| gone.solids.binary_search(p).is_err());
            surfaces.extend(kept.map(|(_, s)| s).chain(library.variant_surfaces(id, &woken)));
            surfaces.resize(statics.len(), 0);
            report.with_colliders += usize::from(statics.len() > before.0);
        }
        let before = statics.len();
        placed.push((before as u32, 0));
        let names = library.instantiate_world(map_key(map), &mut statics, &mut excludes);
        let roads = (before as u32..).zip(names).filter(|(_, n)| n.ends_with("/Road_Mesh")).map(|(i, _)| i).collect();
        report.generated = statics.len() - before;
        // After every library collider, so their static indices don't move.
        let margins_from = statics.len();
        statics.extend(super::margin::terrain_margins(&terrain));
        report.colliders = statics.len();
        let margins = u32::try_from(margins_from).unwrap_or(u32::MAX)..u32::try_from(statics.len()).unwrap_or(u32::MAX);
        let mut world = PhysicsWorld::new(Some(terrain), statics);
        world.set_terrain_margins(margins);
        world.roads = roads;
        world.surfaces = surfaces;
        world.placed = placed;
        for (i, x) in (0u32..).zip(excludes) {
            world.set_static_excludes(i, x);
        }
        world.set_terrain_ignores(ignores);
        world.set_water_ignores(water);
        world.set_prevent_building(prevent);
        world.set_static_triggers(triggers);
        nested.into_iter().for_each(|(id, n, idx)| world.map_entities.push(id, n, idx));
        world.set_ocean(crate::water::Ocean::from_map(map));
        Ok((world, report))
    }
}
