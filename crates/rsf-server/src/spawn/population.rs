//! `DensitySpawnPopulation` (and its `SpawnPopulationBase`/`SpawnHandler` fill drivers).

use super::def::PopulationDef;
use super::prefabs::PrefabEntry;
use super::{FillAt, SpawnContext, SpawnConvars, SpawnDistribution, SpawnWorld, round_to_int};
use crate::math::Vec3;
use crate::spawn::quat::Quat;
use crate::truth::spawn_points::SpawnPoint;
use crate::world::layers::TerrainLayers;

/// One spawn the population wants; the caller validates and spawns it.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnDecision {
    /// Index into [`super::SpawnHandler::populations`] (`AllSpawnPopulations`).
    pub population: usize,
    pub prefab_id: u32,
    pub position: Vec3,
    /// Quaternion; [`Quat::to_euler`] gives the entity's euler degrees.
    pub rotation: Quat,
}

/// Performs a spawn (`ISpawnHandler.TrySpawn`): true when the entity now exists.
pub type TrySpawn<'a> = dyn FnMut(&SpawnDecision) -> bool + 'a;

/// A population with its prefabs, distribution and fill state.
#[derive(Debug, Clone)]
pub struct Population {
    pub index: usize,
    pub def: PopulationDef,
    pub prefabs: Vec<PrefabEntry>,
    pub distribution: SpawnDistribution,
    /// `ConvarControlledSpawnPointPopulation.spawnPoints` (`Initialize`'s `TryGetSpawnPoints`).
    pub spawn_points: Vec<Option<SpawnPoint>>,
    /// The rail population's: each of `prefabs`' `TrainCar`.
    pub cars: Vec<Option<super::siding_pop::Car>>,
    num_to_spawn: Vec<i32>,
    sum_to_spawn: i32,
    pub failed_fills_in_a_row: i32,
    spawn_counts: [i32; 10],
    spawn_counts_index: usize,
}

impl Population {
    pub fn new(
        index: usize,
        def: PopulationDef,
        prefabs: Vec<PrefabEntry>,
        layers: &TerrainLayers,
    ) -> Self {
        let distribution = SpawnDistribution::for_filter(&def.filter, def.filter_cutoff, layers);
        Self::with_distribution(index, def, prefabs, distribution)
    }

    /// [`Population::new`] with its `SpawnDistribution::for_filter` built already.
    pub fn with_distribution(index: usize, def: PopulationDef, prefabs: Vec<PrefabEntry>, distribution: SpawnDistribution) -> Self {
        Self {
            index,
            num_to_spawn: vec![0; prefabs.len()],
            def,
            prefabs,
            distribution,
            spawn_points: Vec::new(),
            cars: Vec::new(),
            sum_to_spawn: 0,
            failed_fills_in_a_row: 0,
            spawn_counts: [0; 10],
            spawn_counts_index: 0,
        }
    }

    /// port: DensitySpawnPopulation.GetTargetCount — `world_size` is `TerrainMeta.Size.x`.
    #[crate::probe::hit]
    pub fn target_count(&self, world_size: f32, c: &SpawnConvars, players: u32) -> i32 {
        let mut area = world_size * world_size;
        if !self.def.scale_with_large_maps {
            area = area.min(16_000_000.0);
        }
        let mut density = self.def.current_spawn_density(c, players);
        if self.def.scale_with_spawn_filter {
            density *= self.distribution.density;
        }
        let weight = if self.prefabs.is_empty() {
            1.0
        } else {
            let sum: f32 = self
                .prefabs
                .iter()
                .map(|p| p.weight_scale.unwrap_or(1.0))
                .sum();
            sum / self.prefabs.len() as f32
        };
        round_to_int(area * density * weight)
    }

    /// port: DensitySpawnPopulation.UpdateWeights
    #[crate::probe::hit]
    pub fn update_weights(&mut self, target: i32) {
        let total: f32 = self.prefabs.iter().map(|p| p.weight).sum();
        let per_weight = crate::math::mathf::ceil_to_int(target as f32 / total);
        self.sum_to_spawn = 0;
        for (i, p) in self.prefabs.iter().enumerate() {
            let w = p.weight * p.weight_scale.unwrap_or(1.0);
            let have = self.distribution.count_of(p.id);
            let n = crate::math::mathf::floor_to_int(w * per_weight as f32 - have as f32).max(0);
            self.num_to_spawn[i] = n;
            self.sum_to_spawn += n;
        }
    }

    /// port: DensitySpawnPopulation.TryTakeRandomPrefab — an index into `prefabs`.
    #[crate::probe::hit]
    pub fn try_take_random_prefab(&mut self, ctx: &mut SpawnContext) -> Option<usize> {
        ctx.rng.site("DensitySpawnPopulation.TryTakeRandomPrefab");
        let mut r = ctx.rng.range_i(0, self.sum_to_spawn);
        for (i, n) in self.num_to_spawn.iter_mut().enumerate() {
            r -= *n;
            if r < 0 {
                *n -= 1;
                self.sum_to_spawn -= 1;
                return Some(i);
            }
        }
        None
    }

    /// port: DensitySpawnPopulation.ReturnPrefab
    #[crate::probe::hit]
    pub fn return_prefab(&mut self, i: usize) {
        self.num_to_spawn[i] += 1;
        self.sum_to_spawn += 1;
    }

    pub fn sum_to_spawn(&self) -> i32 {
        self.sum_to_spawn
    }

    /// port: SpawnPopulationBase.AvgSpawnCount
    #[crate::probe::hit]
    pub fn avg_spawn_count(&self) -> i32 {
        let filled: Vec<i32> = self
            .spawn_counts
            .iter()
            .copied()
            .take_while(|&c| c != 0)
            .collect();
        if filled.is_empty() {
            0
        } else {
            filled.iter().sum::<i32>() / filled.len() as i32
        }
    }

    /// port: SpawnHandler.SpawnInitial
    #[crate::probe::hit]
    pub fn spawn_initial(
        &mut self,
        ctx: &mut SpawnContext,
        try_spawn: &mut TrySpawn,
    ) -> Vec<SpawnDecision> {
        let target = self.target_count(ctx.world.layers().size, ctx.convars, ctx.players);
        tracing::debug!(target: "subfill", "initial {}: target {target}, have {}, prefabs {}", self.def.name, self.distribution.count, self.prefabs.len());
        self.fill(ctx, target - self.distribution.count, true, try_spawn)
    }

    /// port: SpawnHandler.SpawnRepeating
    #[crate::probe::hit]
    pub fn spawn_repeating(
        &mut self,
        ctx: &mut SpawnContext,
        try_spawn: &mut TrySpawn,
    ) -> Vec<SpawnDecision> {
        let target = self.target_count(ctx.world.layers().size, ctx.convars, ctx.players);
        let rate = self.def.current_spawn_rate(ctx.convars, ctx.players);
        let n = round_to_int((target - self.distribution.count) as f32 * rate);
        let (lo, hi) = (
            ctx.handler.min_spawns_per_tick,
            ctx.handler.max_spawns_per_tick,
        );
        ctx.rng.site("SpawnHandler.SpawnRepeating");
        let n = ctx.rng.range_i(n.min(lo), n.min(hi));
        self.fill(ctx, n, false, try_spawn)
    }

    /// port: SpawnPopulationBase.Fill — the successful spawns, already counted in `distribution`.
    #[crate::probe::hit]
    pub fn fill(
        &mut self,
        ctx: &mut SpawnContext,
        num_to_fill: i32,
        initial: bool,
        try_spawn: &mut TrySpawn,
    ) -> Vec<SpawnDecision> {
        if self.target_count(ctx.world.layers().size, ctx.convars, ctx.players) == 0
            || self.prefabs.is_empty()
        {
            return Vec::new();
        }
        let before = self.distribution.count;
        let spawned = if self.def.is_rail() {
            self.rail_sub_fill(ctx, num_to_fill, initial, try_spawn)
        } else {
            self.sub_fill(ctx, num_to_fill, initial, try_spawn)
        };
        if initial {
            return spawned;
        }
        let made = self.distribution.count - before;
        if made != num_to_fill {
            self.failed_fills_in_a_row += 1;
            self.spawn_counts[self.spawn_counts_index] = made;
            self.spawn_counts_index = (self.spawn_counts_index + 1) % self.spawn_counts.len();
        } else {
            self.failed_fills_in_a_row = 0;
            self.spawn_counts = [0; 10];
            self.spawn_counts_index = 0;
        }
        spawned
    }

    /// port: DensitySpawnPopulation.SubFill — clusters of `ClusterSizeMin..=Max` samples around one
    /// quadtree leaf, `numToFill * SpawnAttempts*` samples in all. A success is recorded in
    /// `distribution` (vanilla: `Spawnable.OnEnable` → `SpawnHandler.AddInstance`).
    #[crate::probe::hit]
    pub fn sub_fill(
        &mut self,
        ctx: &mut SpawnContext,
        mut num_to_fill: i32,
        initial: bool,
        try_spawn: &mut TrySpawn,
    ) -> Vec<SpawnDecision> {
        let def = &self.def;
        let max_per_cell = (def.cluster_size_max as f32).max(self.distribution.grid_cell_area() * def.maximum_spawn_density(ctx.convars, ctx.players));
        let target = self.target_count(ctx.world.layers().size, ctx.convars, ctx.players);
        self.update_weights(target);
        let per = if initial { self.def.spawn_attempts_initial } else { self.def.spawn_attempts_repeating };
        let mut budget = num_to_fill * per;
        let mut out = Vec::new();
        ctx.rng.enter("DensitySpawnPopulation.SubFill");
        ctx.rng.label(&self.def.name);
        tracing::debug!(target: "subfill", "SubFill {} fill {num_to_fill} cluster {} budget {budget} sum {}", self.def.name, self.def.cluster_size_max, self.sum_to_spawn);
        ctx.world.fill_check(self, ctx.handler, FillAt::Start);
        while num_to_fill >= self.def.cluster_size_max && budget > 0 && self.sum_to_spawn > 0 {
            let node = self.distribution.sample_node(ctx.rng);
            ctx.rng.site("DensitySpawnPopulation.SubFill");
            let cluster = ctx.rng.range_i(self.def.cluster_size_min, self.def.cluster_size_max + 1);
            let cluster = cluster.min(budget).min(num_to_fill).min(self.sum_to_spawn);
            for _ in 0..cluster {
                budget -= 1;
                ctx.world.fill_check(self, ctx.handler, FillAt::Sample);
                let Some((pos, rot)) = self.sample(ctx, node) else {
                    continue;
                };
                let Some(i) = self.try_take_random_prefab(ctx) else {
                    continue;
                };
                let Some((pos, rot)) = super::spawn_point_pop::spawn_pos_override(ctx, self, i, (pos, rot)) else {
                    self.return_prefab(i);
                    continue;
                };
                let decision = SpawnDecision { population: self.index, prefab_id: self.prefabs[i].id, position: pos, rotation: rot };
                let spawned = (self.distribution.count_at(pos) as f32) < max_per_cell && try_spawn(&decision);
                ctx.world.fill_check(self, ctx.handler, FillAt::Spawned(spawned));
                if spawned {
                    num_to_fill -= 1;
                    self.distribution.add_instance(decision.prefab_id, pos);
                    out.push(decision);
                } else {
                    self.return_prefab(i);
                }
            }
        }
        ctx.world.fill_check(self, ctx.handler, FillAt::End);
        out
    }

    /// `SubFill`'s per-sample position and its post-sample rejections.
    fn sample(&self, ctx: &mut SpawnContext, node: super::quadtree::Node) -> Option<(Vec3, Quat)> {
        let def = &self.def;
        let filter = Some((&def.filter, def.filter_cutoff));
        let dither = def.cluster_dithering as f32;
        let (pos, rot) = self.distribution.sample(
            ctx.world,
            ctx.rng,
            ctx.handler,
            node,
            def.align_to_normal,
            dither,
            0.0,
            filter,
        )?;
        (self.post_sample(ctx.world, pos) == PostSample::Ok).then_some((pos, rot))
    }

    /// `SubFill`'s rejections of a sampled position, in vanilla's order.
    /// TODO: FilterOutTutorialIslands, FilterOutMonuments (bounds, shore).
    pub fn post_sample(&self, world: &dyn SpawnWorld, pos: Vec3) -> PostSample {
        PostSample::FILTERS.into_iter().find(|&f| self.rejects(f, world, pos) == Some(true)).unwrap_or(PostSample::Ok)
    }

    /// One post-sample filter on its own (`None`: the population doesn't run it).
    pub fn rejects(&self, f: PostSample, world: &dyn SpawnWorld, pos: Vec3) -> Option<bool> {
        let def = &self.def;
        match f {
            PostSample::FilterRadius => (def.filter_radius > 0.0).then(|| {
                let layers = world.layers();
                let r = def.filter_radius;
                ![(0.0, r), (0.0, -r), (r, 0.0), (-r, 0.0)]
                    .iter()
                    .all(|(dx, dz)| def.filter.factor_world(layers, pos.x + dx, pos.z + dz) > 0.0)
            }),
            PostSample::Npc => (def.npc_radius_check_distance > 0.0).then(|| def.any_blocking_npc_in_radius(world, pos)),
            // Gotcha: vanilla always has TerrainTexturing; without a shore map ours skips the filter (boot warns: shore_drift::load).
            PostSample::Shore => (def.max_distance_from_water > 0.0)
                .then(|| world.coarse_distance_to_shore(pos).is_some_and(|d| d <= -def.max_distance_from_water)),
            PostSample::Ok => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostSample {
    FilterRadius,
    Npc,
    Shore,
    Ok,
}

impl PostSample {
    /// `SubFill`'s order.
    pub const FILTERS: [PostSample; 3] = [PostSample::FilterRadius, PostSample::Npc, PostSample::Shore];
}
