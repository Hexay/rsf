use bevy_ecs::world::World;

use crate::vector::world_size::{no_samples, restore, set};
use crate::world::layers::{BIOME_PLANES, BiomeMap, SPLAT_PLANES, SplatMap, TerrainLayers, TopologyMap};
use crate::world::{HeightMap, WorldInfo};

fn caught<T>(f: impl FnOnce() -> T) -> Option<String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).err().map(|p| no_samples(&*p).expect("another panic"))
}

#[test]
fn the_sizes_follow_and_the_samples_do_not() {
    let mut w = World::new();
    let height = HeightMap::new(1000, 2, vec![0; 4]).unwrap();
    w.insert_resource(TerrainLayers {
        size: 1000.0,
        topology: TopologyMap::new(2, vec![0; 4]).unwrap(),
        biome: BiomeMap::new(2, vec![0; 4 * BIOME_PLANES]).unwrap(),
        splat: SplatMap::new(2, vec![0; 4 * SPLAT_PLANES]).unwrap(),
        water: Some(height.clone()),
    });
    w.insert_resource(WorldInfo { size: 1000, seed: 1, checksum: String::new(), prefabs: vec![], paths: vec![], height, valid_bounds: None });
    let sizes = |w: &World| {
        let (i, l) = (w.resource::<WorldInfo>(), w.resource::<TerrainLayers>());
        (i.size, i.height.size(), l.size, l.water.as_ref().unwrap().size())
    };
    let refused = |w: &World| {
        let (h, l) = (&w.resource::<WorldInfo>().height, w.resource::<TerrainLayers>());
        [
            caught(|| h.height(0.0, 0.0)),
            caught(|| l.water.as_ref().unwrap().water_height(0.0, 0.0)),
            caught(|| l.topology.topology(0.5, 0.5)),
            caught(|| l.biome.biome(0.5, 0.5, 1)),
            caught(|| l.splat.splat(0.5, 0.5, 1)),
        ]
        .map(|r| r.is_some())
    };
    set(&mut w, 1000).unwrap();
    assert_eq!(refused(&w), [false; 5]);
    set(&mut w, 2000).unwrap();
    set(&mut w, 3000).unwrap();
    assert_eq!((sizes(&w), refused(&w)), ((3000, 3000.0, 3000.0, 3000.0), [true; 5]));
    restore(&mut w);
    assert_eq!((sizes(&w), refused(&w)), ((1000, 1000.0, 1000.0, 1000.0), [false; 5]));
}
