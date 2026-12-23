//! `SpawnDistribution`: one population's density quadtree, position sampler and instance counts.

use std::collections::HashMap;

use crate::math::cast::MonoClamp;
use std::sync::Arc;

use super::filter::SpawnFilter;
use super::quadtree::{ByteQuadtree, Node};
use super::quat::{FORWARD, Quat};
use super::{HandlerSettings, SpawnRng, SpawnWorld, round_to_int};
use crate::math::Vec3;
use crate::world::height::{TERRAIN_HEIGHT, TERRAIN_Y};
use crate::world::layers::TerrainLayers;

/// `SpawnDistribution.grid`'s cell size.
const COUNT_CELL: f32 = 20.0;
/// `SpawnDistribution.Sample`'s tries per call.
const SAMPLE_TRIES: usize = 15;

/// `sum += a * b` as Mono stores it: the product stays double, one rounding.
fn mul_add_mono(sum: f32, a: f32, b: f32) -> f32 {
    (f64::from(sum) + f64::from(a) * f64::from(b)) as f32
}

/// Which check decided one of `Sample`'s tries ([`SpawnDistribution::try_once`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TryOutcome {
    /// The terrain height is at or below the distribution's origin.
    BelowOrigin,
    /// The filter's factor is at or below its cutoff.
    Filter,
    /// The placement cast hit a layer outside the placement mask.
    Placement { layer: u8, y: f32 },
    /// The radius check sphere hit something.
    Radius,
    Ok(Vec3),
}

/// `WorldSpaceGrid<int>`: counts in square cells centred on the world origin.
#[derive(Debug, Clone)]
struct CountGrid {
    cells: Vec<i32>,
    count: usize,
    offset: f32,
}

impl CountGrid {
    /// port: WorldSpaceGrid.CalculateCellCount — rounding up, at least a 1000 m grid.
    #[crate::probe::hit]
    fn new(grid_size: f32) -> Self {
        let count = crate::math::mathf::ceil_to_int(grid_size.max(1000.0) / COUNT_CELL) as usize;
        Self {
            cells: vec![0; count * count],
            count,
            offset: count as f32 * 0.5 - 0.5,
        }
    }

    /// port: WorldSpaceGrid.WorldToGridCoords
    #[crate::probe::hit]
    fn index(&self, pos: Vec3) -> usize {
        let cell =
            |v: f32| round_to_int(v / COUNT_CELL + self.offset).mono_clamp(0, self.count as i32 - 1);
        cell(pos.z) as usize * self.count + cell(pos.x) as usize
    }
}

#[derive(Debug, Clone)]
pub struct SpawnDistribution {
    /// Mean base-map value over 255: the fraction of the map the filter admits.
    pub density: f32,
    /// Live instances of this population.
    pub count: i32,
    /// Read-only once built: populations sharing a `(filter, cutoff)` share it ([`Self::for_filters`]).
    quadtree: Arc<ByteQuadtree>,
    origin: Vec3,
    /// World extent of one quadtree leaf (y is the terrain height range).
    cell: Vec3,
    grid: CountGrid,
    by_prefab: HashMap<u32, i32>,
}

impl SpawnDistribution {
    /// port: SpawnDistribution..ctor — `origin`/`size` are `TerrainMeta.Position`/`Size`.
    #[crate::probe::hit]
    pub fn new(base: &[u8], origin: Vec3, size: Vec3) -> Self {
        let quadtree = Arc::new(ByteQuadtree::new(base));
        let sum: f32 = base.iter().map(|&b| f32::from(b)).sum();
        let side = quadtree.size().max(1) as f32;
        Self {
            density: sum / (255 * base.len().max(1)) as f32,
            count: 0,
            origin,
            cell: Vec3::new(size.x / side, size.y, size.z / side),
            grid: CountGrid::new(size.x),
            by_prefab: HashMap::new(),
            quadtree,
        }
    }

    /// port: SpawnHandler.UpdateDistributions — one population's map at
    /// `NextPowerOfTwo(size / 4)` and vanilla's terrain origin.
    #[crate::probe::hit]
    pub fn for_filter(filter: &SpawnFilter, cutoff: f32, layers: &TerrainLayers) -> Self {
        Self::at_res(filter, cutoff, layers, 0.25)
    }

    /// port: SpawnHandler.UpdateDistributions — `CharDistribution`, the player spawn map at
    /// `NextPowerOfTwo(size / 2)` over `CharacterSpawn`.
    #[crate::probe::hit]
    pub fn for_characters(filter: &SpawnFilter, cutoff: f32, layers: &TerrainLayers) -> Self {
        Self::at_res(filter, cutoff, layers, 0.5)
    }

    /// [`Self::for_filter`] of each `(filter, cutoff)`, each distinct pair built once, on up to
    /// 8 threads (each map is a pure function of its pair and the layers).
    pub fn for_filters(keys: &[(SpawnFilter, f32)], layers: &TerrainLayers) -> Vec<Self> {
        let same = |a: &(SpawnFilter, f32), b: &(SpawnFilter, f32)| a.0 == b.0 && a.1.to_bits() == b.1.to_bits();
        let mut distinct: Vec<(SpawnFilter, f32)> = Vec::new();
        for k in keys {
            if !distinct.iter().any(|d| same(d, k)) {
                distinct.push(*k);
            }
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8)).min(distinct.len().max(1));
        let mut built: Vec<(usize, Self)> = std::thread::scope(|s| {
            let work = || {
                let mut out = Vec::new();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((f, c)) = distinct.get(i) else { return out };
                    out.push((i, Self::for_filter(f, *c, layers)));
                }
            };
            let handles: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
            handles.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        built.sort_unstable_by_key(|b| b.0);
        keys.iter().map(|k| built[distinct.iter().position(|d| same(d, k)).unwrap_or(0)].1.clone()).collect()
    }

    fn at_res(filter: &SpawnFilter, cutoff: f32, layers: &TerrainLayers, per_metre: f32) -> Self {
        let res = crate::math::cast::f32_u32(layers.size * per_metre).next_power_of_two() as usize;
        let base = base_map_values(filter, cutoff, layers, res);
        // vs truth spawns.json `baseMapRows` (RSF_TRUTH_BASEMAPS=1)
        if tracing::enabled!(target: "basemap", tracing::Level::DEBUG) {
            let rows: Vec<u32> = base.chunks(res).map(|r| r.iter().map(|&b| b as u32).sum()).collect();
            tracing::debug!(target: "basemap", "basemap {:?} {cutoff} {rows:?}", filter);
        }
        let s = layers.size;
        let origin = Vec3::new(-s * 0.5, TERRAIN_Y, -s * 0.5);
        Self::new(&base, origin, Vec3::new(s, TERRAIN_HEIGHT, s))
    }

    /// port: SpawnDistribution.SampleNode
    #[crate::probe::hit]
    pub fn sample_node(&self, rng: &mut dyn SpawnRng) -> Node {
        self.quadtree.sample_leaf(rng)
    }

    /// port: SpawnDistribution.Sample(Vector3&,Quaternion&,Element,Boolean,Single,Single,SpawnFilter,Single)
    /// — `Some((position, rotation))` within 15 tries of `node`.
    #[allow(clippy::too_many_arguments)]
    #[crate::probe::hit]
    pub fn sample(
        &self,
        world: &dyn SpawnWorld,
        rng: &mut dyn SpawnRng,
        handler: &HandlerSettings,
        node: Node,
        align_to_normal: bool,
        dithering: f32,
        radius: f32,
        filter: Option<(&SpawnFilter, f32)>,
    ) -> Option<(Vec3, Quat)> {
        rng.site("SpawnDistribution.Sample");
        for _ in 0..SAMPLE_TRIES {
            let mut x = mul_add_mono(self.origin.x, node.x as f32, self.cell.x);
            let mut z = mul_add_mono(self.origin.z, node.y as f32, self.cell.z);
            x = mul_add_mono(x, rng.value(), self.cell.x);
            z = mul_add_mono(z, rng.value(), self.cell.z);
            x += rng.range_f(-dithering, dithering);
            z += rng.range_f(-dithering, dithering);
            let TryOutcome::Ok(pos) = self.try_once(world, handler, node, x, z, radius, filter) else { continue };
            let mut rot = Quat::euler(Vec3::new(0.0, rng.range_f(0.0, 360.0), 0.0));
            if align_to_normal {
                rot = Quat::look_rotation_forced_up(rot * FORWARD, world.normal(x, z));
            }
            return Some((pos, rot));
        }
        None
    }

    /// One try of `Sample`'s loop at its drawn `(x, z)`: the checks in vanilla's order, no draws
    /// (so a fill checker can feed it vanilla's tries).
    #[allow(clippy::too_many_arguments)]
    pub fn try_once(
        &self,
        world: &dyn SpawnWorld,
        handler: &HandlerSettings,
        node: Node,
        x: f32,
        z: f32,
        radius: f32,
        filter: Option<(&SpawnFilter, f32)>,
    ) -> TryOutcome {
        let mut y = world.height(x, z);
        if y <= self.origin.y {
            return TryOutcome::BelowOrigin;
        }
        if let Some((f, cutoff)) = filter
            && f.factor_world(world.layers(), x, z) <= cutoff
        {
            return TryOutcome::Filter;
        }
        if handler.placement_check_mask != 0 {
            let h = handler.placement_check_height;
            let from = Vec3::new(x, y + h, z);
            if let Some((hit_y, layer)) = world.placement_cast(from, h, radius, handler.placement_check_mask) {
                if (1u32 << layer) & handler.placement_mask == 0 {
                    tracing::trace!(target: "rsf_server::spawn", "spawn_try {x} {z} node {} {}: placement layer {layer} at {hit_y}", node.x, node.y);
                    return TryOutcome::Placement { layer, y: hit_y };
                }
                y = hit_y;
            }
        }
        let pos = Vec3::new(x, y, z);
        if handler.radius_check_mask != 0 && world.check_sphere(pos, handler.radius_check_distance, handler.radius_check_mask) {
            tracing::trace!(target: "rsf_server::spawn", "spawn_try {x} {z} node {} {}: radius check", node.x, node.y);
            return TryOutcome::Radius;
        }
        tracing::trace!(target: "rsf_server::spawn", "spawn_try {x} {z} node {} {}: ok at {y} factor {:?}", node.x, node.y, filter.map(|(f, c)| (f.factor_world(world.layers(), x, z), c)));
        TryOutcome::Ok(pos)
    }

    /// port: SpawnDistribution.AddInstance — `pos` is the entity's spawn position.
    #[crate::probe::hit]
    pub fn add_instance(&mut self, prefab_id: u32, pos: Vec3) {
        self.update_count(prefab_id, pos, 1);
    }

    /// port: SpawnDistribution.RemoveInstance
    #[crate::probe::hit]
    pub fn remove_instance(&mut self, prefab_id: u32, pos: Vec3) {
        self.update_count(prefab_id, pos, -1);
    }

    fn update_count(&mut self, prefab_id: u32, pos: Vec3, delta: i32) {
        self.count += delta;
        let i = self.grid.index(pos);
        self.grid.cells[i] += delta;
        *self.by_prefab.entry(prefab_id).or_default() += delta;
    }

    /// port: SpawnDistribution.GetCount(uint)
    #[crate::probe::hit]
    pub fn count_of(&self, prefab_id: u32) -> i32 {
        self.by_prefab.get(&prefab_id).copied().unwrap_or(0)
    }

    /// port: SpawnDistribution.GetCount(Vector3)
    #[crate::probe::hit]
    pub fn count_at(&self, pos: Vec3) -> i32 {
        self.grid.cells[self.grid.index(pos)]
    }

    /// port: SpawnDistribution.GetGridCellArea
    #[crate::probe::hit]
    pub fn grid_cell_area(&self) -> f32 {
        COUNT_CELL * COUNT_CELL
    }
}

/// port: DensitySpawnPopulation.GetBaseMapValues — row-major `z * res + x`, texel centres.
#[crate::probe::hit]
pub fn base_map_values(
    filter: &SpawnFilter,
    cutoff: f32,
    layers: &TerrainLayers,
    res: usize,
) -> Vec<u8> {
    let mut out = vec![0u8; res * res];
    let axes: Vec<_> = (0..res).map(|i| layers.axis((i as f32 + 0.5) / res as f32)).collect();
    for z in 0..res {
        for x in 0..res {
            let f = filter.factor_axes(layers, axes[x], axes[z]);
            out[z * res + x] = if f > cutoff { crate::math::cast::f32_u8(255.0 * f) } else { 0 };
        }
    }
    out
}
