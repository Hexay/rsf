//! Spawn populations against synthetic layers, a flat world and a seeded RNG.

use crate::math::Vec3;
use crate::spawn::population::Population;
use crate::spawn::prefabs::PrefabEntry;
use crate::spawn::quadtree::ByteQuadtree;
use crate::spawn::{
    HandlerSettings, PopulationDef, SpawnContext, SpawnConvars, SpawnFilter, SpawnWorld,
    XorshiftRng,
};
use crate::world::layers::{BiomeMap, SPLAT_PLANES, SplatMap, TerrainLayers, TopologyMap};

pub(super) const MONUMENT: i32 = 0x400;
const ROAD: i32 = 0x800;

pub(super) struct FlatWorld {
    pub layers: TerrainLayers,
    pub height: f32,
    /// GameObject layer every placement cast hits, if any.
    pub cast_layer: Option<u8>,
}

impl SpawnWorld for FlatWorld {
    fn layers(&self) -> &TerrainLayers {
        &self.layers
    }
    fn height(&self, _: f32, _: f32) -> f32 {
        self.height
    }
    fn normal(&self, _: f32, _: f32) -> Vec3 {
        Vec3::new(0.0, 1.0, 0.0)
    }
    fn slope01(&self, _: f32, _: f32) -> f32 {
        0.0
    }
    fn placement_cast(&self, origin: Vec3, _: f32, _: f32, _: u32) -> Option<(f32, u8)> {
        self.cast_layer.map(|l| (origin.y - 1.0, l))
    }
    fn check_sphere(&self, _: Vec3, _: f32, _: u32) -> bool {
        false
    }
}

/// A 1000 m world whose `res`² topology is `topo(x, z)`; biome plane 1 (Temperate) and splat
/// plane 4 (Grass) at 255 on the west half.
pub(super) fn layers(res: usize, topo: impl Fn(usize, usize) -> i32) -> TerrainLayers {
    let topology = (0..res * res).map(|i| topo(i % res, i / res)).collect();
    let west = |plane: usize, planes: usize| {
        let mut v = vec![0u8; planes * res * res];
        for i in 0..res * res {
            if i % res < res / 2 {
                v[plane * res * res + i] = 255;
            }
        }
        v
    };
    TerrainLayers {
        size: 1000.0,
        topology: TopologyMap::new(res, topology).unwrap(),
        biome: BiomeMap::new(res, west(1, 4)).unwrap(),
        splat: SplatMap::new(res, west(4, SPLAT_PLANES)).unwrap(),
        water: None,
    }
}

pub(super) fn world(layers: TerrainLayers) -> FlatWorld {
    FlatWorld {
        layers,
        height: 10.0,
        cast_layer: None,
    }
}

pub(super) fn def(density: f32) -> PopulationDef {
    PopulationDef {
        name: "test".into(),
        type_name: "DensitySpawnPopulation".into(),
        target_density: density,
        scale_with_spawn_filter: false,
        scale_with_large_maps: false,
        ..PopulationDef::default()
    }
}

fn population(def: PopulationDef, w: &FlatWorld, n: usize) -> Population {
    let prefabs = (0..n as u32).map(|i| PrefabEntry {
        id: 100 + i,
        path: format!("p{i}"),
        weight: 1.0,
        weight_scale: None,
    });
    Population::new(0, def, prefabs.collect(), &w.layers)
}

fn ctx<'a>(
    w: &'a FlatWorld,
    rng: &'a mut XorshiftRng,
    h: &'a HandlerSettings,
    c: &'a SpawnConvars,
) -> SpawnContext<'a> {
    SpawnContext {
        world: w,
        rng,
        handler: h,
        convars: c,
        players: 0,
    }
}

#[test]
fn spawn_filter_factors() {
    let l = layers(4, |x, _| if x == 0 { MONUMENT } else { MONUMENT | ROAD });
    let mut f = SpawnFilter {
        topology_any: MONUMENT,
        topology_not: ROAD,
        ..SpawnFilter::default()
    };
    assert_eq!(f.factor(&l, 0.1, 0.5), 1.0);
    assert_eq!(f.factor(&l, 0.4, 0.5), 0.0);
    f = SpawnFilter {
        topology_all: MONUMENT | ROAD,
        ..SpawnFilter::default()
    };
    assert_eq!((f.factor(&l, 0.1, 0.5), f.factor(&l, 0.9, 0.5)), (0.0, 1.0));
    f = SpawnFilter {
        biome_type: 2,
        ..SpawnFilter::default()
    };
    assert_eq!((f.factor(&l, 0.1, 0.5), f.factor(&l, 0.9, 0.5)), (1.0, 0.0));
    // All-zero biome texel: the >= tie walks to the last plane, Jungle.
    assert_eq!(l.biome.max_type(0.9, 0.5, -1), 16);
    f = SpawnFilter {
        splat_type: 16,
        ..SpawnFilter::default()
    };
    assert_eq!(f.factor(&l, 0.1, 0.5), 1.0);
    // Bilinear over texel corners: x = 0.5 sits midway between corner 1 (255) and 2 (0).
    assert!((f.factor(&l, 0.5, 0.5) - 0.5).abs() < 1e-4);
    assert_eq!(f.factor_world(&l, 400.0, 0.0), 0.0);
}

#[test]
fn spawn_quadtree_samples_by_weight() {
    let mut base = vec![0u8; 16];
    base[5] = 255;
    base[10] = 85;
    let q = ByteQuadtree::new(&base);
    let mut rng = XorshiftRng(12345);
    let mut hits = [0u32; 16];
    for _ in 0..20_000 {
        let n = q.sample_leaf(&mut rng);
        hits[n.y * 4 + n.x] += 1;
    }
    assert_eq!(hits.iter().sum::<u32>(), hits[5] + hits[10]);
    let ratio = hits[5] as f32 / hits[10] as f32;
    assert!((2.7..3.3).contains(&ratio), "{hits:?}");
    // Empty map: NaN ratios fall through to child 4 at every level.
    let leaf = ByteQuadtree::new(&[0; 16]).sample_leaf(&mut rng);
    assert_eq!((leaf.x, leaf.y), (3, 3));
}

#[test]
fn spawn_target_counts() {
    let w = world(layers(8, |x, _| if x < 4 { MONUMENT } else { 0 }));
    let c = SpawnConvars::default();
    // Vanilla `loot`: 25/km², no map or filter scaling.
    let loot = population(def(25.0), &w, 3);
    assert_eq!(loot.target_count(1000.0, &c, 0), 25);
    assert_eq!(loot.target_count(6000.0, &c, 0), 400);
    let mut d = def(80.0);
    d.filter.topology_any = MONUMENT;
    d.scale_with_spawn_filter = true;
    let hemp = population(d.clone(), &w, 1);
    assert!((hemp.distribution.density - 0.5).abs() < 1e-6);
    assert_eq!(hemp.target_count(1000.0, &c, 0), 40);
    d.scale_with_server_population = true;
    let scaled = population(d, &w, 1);
    assert_eq!(scaled.target_count(1000.0, &c, 0), 20);
    assert_eq!(scaled.target_count(1000.0, &c, 150), 30);
}

#[test]
fn spawn_initial_budget_and_clusters() {
    let w = world(layers(8, |_, _| 0));
    let (h, c) = (HandlerSettings::default(), SpawnConvars::default());
    let mut rng = XorshiftRng(7);
    let mut pop = population(def(5.0), &w, 2);
    let mut calls = 0;
    let made = pop.spawn_initial(&mut ctx(&w, &mut rng, &h, &c), &mut |_| {
        calls += 1;
        false
    });
    assert_eq!((made.len(), calls), (0, 5 * 20));
    assert_eq!(pop.sum_to_spawn(), 6);
    let made = pop.spawn_initial(&mut ctx(&w, &mut rng, &h, &c), &mut |_| true);
    assert_eq!((made.len(), pop.distribution.count), (5, 5));
    assert!(
        made.iter()
            .all(|d| d.position.y == 10.0 && (100..102).contains(&d.prefab_id))
    );
    let mut d = def(7.0);
    (d.cluster_size_min, d.cluster_size_max) = (3, 3);
    let mut pop = population(d, &w, 1);
    // Clusters of 3 while 3 remain: 7 -> 4 -> 1.
    let made = pop.spawn_initial(&mut ctx(&w, &mut rng, &h, &c), &mut |_| true);
    assert_eq!(made.len(), 6);
}

#[test]
fn spawn_density_overflow_and_placement() {
    // One admissible texel: every sample lands in the same 20 m count cell.
    let w = world(layers(
        256,
        |x, z| if (x, z) == (128, 128) { MONUMENT } else { 0 },
    ));
    let (mut h, c) = (HandlerSettings::default(), SpawnConvars::default());
    let mut rng = XorshiftRng(99);
    let mut d = def(25.0);
    d.filter.topology_any = MONUMENT;
    let mut pop = population(d.clone(), &w, 1);
    let made = pop.spawn_initial(&mut ctx(&w, &mut rng, &h, &c), &mut |_| true);
    assert_eq!(made.len(), 1);
    assert!(made[0].position.x.abs() < 4.0 && made[0].position.z.abs() < 4.0);
    // A placement hit outside PlacementMask rejects; inside it moves the spawn to the hit.
    (h.placement_check_mask, h.placement_mask) = (u32::MAX, 1 << 23);
    let mut flat = world(layers(8, |_, _| 0));
    flat.cast_layer = Some(4);
    let mut pop = population(def(5.0), &flat, 1);
    assert!(
        pop.spawn_initial(&mut ctx(&flat, &mut rng, &h, &c), &mut |_| true)
            .is_empty()
    );
    flat.cast_layer = Some(23);
    let made = pop.spawn_initial(&mut ctx(&flat, &mut rng, &h, &c), &mut |_| true);
    assert_eq!(made.len(), 5);
    assert!(
        made.iter()
            .all(|d| d.position.y == 10.0 + h.placement_check_height - 1.0)
    );
}

#[test]
fn spawn_repeating_per_tick_limits() {
    let w = world(layers(8, |_, _| 0));
    let c = SpawnConvars::default();
    let h = HandlerSettings {
        min_spawns_per_tick: 3,
        max_spawns_per_tick: 3,
        ..HandlerSettings::default()
    };
    let mut rng = XorshiftRng(3);
    let mut pop = population(def(10.0), &w, 1);
    let made = pop.spawn_repeating(&mut ctx(&w, &mut rng, &h, &c), &mut |_| true);
    assert_eq!((made.len(), pop.failed_fills_in_a_row), (3, 0));
    let made = pop.spawn_repeating(&mut ctx(&w, &mut rng, &h, &c), &mut |_| false);
    assert_eq!((made.len(), pop.failed_fills_in_a_row), (0, 1));
    pop.distribution.remove_instance(100, Vec3::ZERO);
    assert_eq!(pop.distribution.count, 2);
}
