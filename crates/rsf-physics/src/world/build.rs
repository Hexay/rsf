//! A world from a `.map`: its terrain, and every placed prefab's colliders as `World.Spawn` places
//! them (World.cs:529 `SpawnPrefabData` → `Prefab.Spawn(position, rotation, scale)`).

use super::PhysicsWorld;
use crate::library::ColliderLibrary;
use crate::math::unity::euler;
use crate::math::v3;
use crate::terrain::Terrain;

#[derive(Clone, Copy, Debug, Default)]
pub struct MapBuild {
    pub placements: usize,
    /// Placements whose prefab has at least one collider in the library.
    pub with_colliders: usize,
    /// World-generation colliders (road meshes) baked for this map (`library::map_key`).
    pub generated: usize,
    pub colliders: usize,
}

impl PhysicsWorld {
    pub fn from_map(
        map: &rsf_map::Map,
        library: &ColliderLibrary,
    ) -> Result<(PhysicsWorld, MapBuild), String> {
        let terrain = Terrain::from_map(map)?;
        let mut statics = Vec::new();
        let mut excludes = Vec::new();
        let mut ignores = Vec::new();
        let mut prevent = Vec::new();
        let mut report = MapBuild {
            placements: map.world.prefabs.len(),
            ..MapBuild::default()
        };
        for p in &map.world.prefabs {
            let before = statics.len();
            // `PrefabData.rotation` is a `VectorData` of Euler degrees; its implicit conversion is
            // `Quaternion.Euler`.
            let rotation = euler(p.rotation.x, p.rotation.y, p.rotation.z);
            let (pos, scale) = (
                v3(p.position.x, p.position.y, p.position.z),
                v3(p.scale.x, p.scale.y, p.scale.z),
            );
            library.instantiate_static(p.id, pos, rotation, scale, &mut statics, &mut excludes);
            library.instantiate_ignores(p.id, pos, rotation, scale, &mut ignores);
            library.instantiate_prevent(p.id, pos, rotation, scale, &mut prevent);
            report.with_colliders += usize::from(statics.len() > before);
        }
        let before = statics.len();
        library.instantiate_world(crate::library::map_key(map), &mut statics, &mut excludes);
        report.generated = statics.len() - before;
        // After every library collider, so their static indices don't move.
        statics.extend(super::margin::terrain_margins(&terrain));
        report.colliders = statics.len();
        let mut world = PhysicsWorld::new(Some(terrain), statics);
        for (i, x) in (0u32..).zip(excludes) {
            world.set_static_excludes(i, x);
        }
        world.set_terrain_ignores(ignores);
        world.set_prevent_building(prevent);
        world.set_ocean(crate::water::Ocean::from_map(map));
        Ok((world, report))
    }
}
