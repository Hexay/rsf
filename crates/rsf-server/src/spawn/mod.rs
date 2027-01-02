//! Spawn populations: ports of `SpawnHandler`, `DensitySpawnPopulation`, `SpawnDistribution`,
//! `SpawnFilter` and `ByteQuadtree`. Pure logic; the environment (RNG, terrain, physics) comes in
//! through [`SpawnRng`] and [`SpawnWorld`], and the caller performs each spawn
//! ([`population::SpawnDecision`]).

pub mod decor;
pub mod def;
pub mod distribution;
pub mod filter;
pub mod handler;
pub mod spawnable_port;
pub mod population;
pub mod prefabs;
pub mod checks_port;
pub mod nav_ready_port;
pub mod quadtree;
pub mod quat;
pub mod siding_pop;
pub mod spawn_point_pop;

pub use def::PopulationDef;
pub use distribution::SpawnDistribution;
pub use filter::SpawnFilter;
pub use handler::SpawnHandler;
pub use population::{Population, SpawnDecision};
pub use quat::Quat;

use crate::math::Vec3;
use crate::world::layers::TerrainLayers;

/// `UnityEngine.Random`.
pub trait SpawnRng {
    /// `Random.value`: `[0, 1]`, both ends inclusive.
    fn value(&mut self) -> f32;
    /// `Random.Range(float, float)`: both ends inclusive.
    fn range_f(&mut self, min: f32, max: f32) -> f32;
    /// `Random.Range(int, int)`: `max` exclusive; `min` when `max <= min`.
    fn range_i(&mut self, min: i32, max: i32) -> i32;
    /// The vanilla method (`Type.Method`) the next draws are made in.
    fn site(&mut self, _site: &'static str) {}
    /// A new call of `site` begins (a pinned recording's previous call of it ends here).
    fn enter(&mut self, site: &'static str) {
        self.site(site);
    }
    /// Who draws in this call (a population's name), for a pinned recording's spill log.
    fn label(&mut self, _name: &str) {}
}

/// Where in a `SubFill` a [`SpawnWorld::fill_check`] runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillAt {
    Start,
    Sample,
    /// The sample's spawn attempt (density check and `TrySpawn`) ended; true when it placed one.
    Spawned(bool),
    End,
}

/// `TerrainMeta` and `UnityEngine.Physics` as spawning sees them.
pub trait SpawnWorld {
    fn layers(&self) -> &TerrainLayers;
    /// `TerrainHeightMap.GetHeight(Vector3)`: world x/z in, world y out.
    fn height(&self, x: f32, z: f32) -> f32;
    /// `TerrainHeightMap.GetNormal(Vector3)`.
    fn normal(&self, x: f32, z: f32) -> Vec3;
    /// `TerrainHeightMap.GetSlope01(Vector3)` (DecorAlign only).
    fn slope01(&self, x: f32, z: f32) -> f32;
    /// `Physics.Raycast` (radius 0) or `Physics.SphereCast` straight down from `origin` over
    /// `dist`: the hit point's y and the hit collider's GameObject layer.
    fn placement_cast(&self, origin: Vec3, dist: f32, radius: f32, mask: u32) -> Option<(f32, u8)>;
    /// `Physics.CheckSphere`.
    fn check_sphere(&self, pos: Vec3, radius: f32, mask: u32) -> bool;
    /// `BaseEntity.Query.Server.GetBrainsInSphere<BaseNPC2>` (by centre): each one's
    /// `Spawnable.Population`.
    fn brains_in_sphere(&self, _pos: Vec3, _radius: f32) -> Vec<Option<u32>> {
        Vec::new()
    }
    /// `TerrainTexturing.Instance.GetCoarseDistanceToShore` (`None`: no shore map loaded).
    fn coarse_distance_to_shore(&self, _pos: Vec3) -> Option<f32> {
        None
    }
    /// `+rsf.fillcheck`: checks vanilla's recorded samples against `pop` (`populate::fillcheck`).
    fn fill_check(&self, _pop: &population::Population, _handler: &HandlerSettings, _at: FillAt) {}
    /// `BaseSpawnPoint.IsAvailableTo(prefab)` on the live world (`false` without one).
    fn spawn_point_available(&self, _point: &crate::truth::spawn_points::SpawnPoint, _prefab: u32, _handler_mask: u32) -> bool {
        false
    }
    /// `BaseSpawnPoint.DropToGround` on the live world.
    fn drop_to_ground(&self, _pos: &mut Vec3, _rot: &mut Quat) {}
    /// `TrainTrackSpline.SidingSplines`
    fn sidings(&self) -> Vec<siding_pop::Siding> {
        Vec::new()
    }
    /// `GetPointAndTangentCubicHermiteWorld` on one of [`SpawnWorld::sidings`].
    fn siding_point(&self, _siding: usize, _distance: f32) -> (Vec3, Vec3) {
        (Vec3::default(), Vec3::default())
    }
    /// `GamePhysics.OverlapSphere` over Vehicle_World finds anything (no triggers).
    fn vehicle_in_sphere(&self, _pos: Vec3, _radius: f32) -> bool {
        false
    }
}

/// `ConVar.Spawn` values the populations read, plus `server.maxplayers`. Defaults are vanilla's
/// (out/truth/<build>/convars.json).
#[derive(Debug, Clone)]
pub struct SpawnConvars {
    pub min_density: f32,
    pub max_density: f32,
    pub min_rate: f32,
    pub max_rate: f32,
    pub player_base: f32,
    pub population_cap_rate: i32,
    pub tick_populations: f32,
    pub max_players: i32,
    /// The groups' respawn delay divisor's scalar (`SpawnGroup.GetSpawnDelta`).
    pub player_scale: f32,
    pub loot_population_test: i32,
}

impl Default for SpawnConvars {
    fn default() -> Self {
        Self {
            min_density: 0.5,
            max_density: 1.0,
            min_rate: 0.5,
            max_rate: 1.0,
            player_base: 100.0,
            population_cap_rate: 300,
            tick_populations: 60.0,
            max_players: 500,
            player_scale: 2.0,
            loot_population_test: 0,
        }
    }
}

impl SpawnConvars {
    /// port: SpawnHandler.PlayerFraction
    #[crate::probe::hit]
    pub fn player_fraction(&self, players: u32) -> f32 {
        let mut cap = self.max_players.max(1) as f32;
        if self.population_cap_rate > 0 && self.max_players > self.population_cap_rate {
            cap = self.population_cap_rate as f32;
        }
        (players as f32 / cap).clamp(0.0, 1.0)
    }

    /// port: SpawnHandler.PlayerLerp
    #[crate::probe::hit]
    pub fn player_lerp(&self, min: f32, max: f32, players: u32) -> f32 {
        crate::math::mathf::lerp(min, max, self.player_fraction(players))
    }

    /// port: SpawnHandler.PlayerExcess
    #[crate::probe::hit]
    pub fn player_excess(&self, players: u32) -> f32 {
        let base = self.player_base.max(1.0);
        let mut n = players as f32;
        if self.population_cap_rate > 0 && n > self.population_cap_rate as f32 {
            n = self.population_cap_rate as f32;
        }
        if n <= base { 0.0 } else { (n - base) / base }
    }
}

/// The `SpawnHandler` component's serialized fields (spawns.json `handler`). Masks are
/// `LayerMask` bits.
#[derive(Debug, Clone)]
pub struct HandlerSettings {
    pub placement_mask: u32,
    pub placement_check_mask: u32,
    pub placement_check_height: f32,
    pub radius_check_mask: u32,
    pub radius_check_distance: f32,
    pub bounds_check_mask: u32,
    pub min_spawns_per_tick: i32,
    pub max_spawns_per_tick: i32,
    pub tick_interval: f32,
    /// `CharacterSpawn` and `CharacterSpawnCutoff`: where players spawn.
    pub character_spawn: SpawnFilter,
    pub character_spawn_cutoff: f32,
    /// `JungleLoadouts`: scriptables.json names (`spawn_group::jungle`).
    pub jungle_loadouts: Vec<String>,
}

impl Default for HandlerSettings {
    fn default() -> Self {
        Self {
            placement_mask: 0,
            placement_check_mask: 0,
            placement_check_height: 25.0,
            radius_check_mask: 0,
            radius_check_distance: 5.0,
            bounds_check_mask: 0,
            min_spawns_per_tick: 100,
            max_spawns_per_tick: 100,
            tick_interval: 60.0,
            character_spawn: SpawnFilter::default(),
            character_spawn_cutoff: 0.0,
            jungle_loadouts: Vec::new(),
        }
    }
}

/// Everything one fill reads besides the population itself.
pub struct SpawnContext<'a> {
    pub world: &'a dyn SpawnWorld,
    pub rng: &'a mut dyn SpawnRng,
    pub handler: &'a HandlerSettings,
    pub convars: &'a SpawnConvars,
    /// `BasePlayer.activePlayerList.Count` (or `spawn.loot_population_test`).
    pub players: u32,
}

pub(crate) use crate::math::mathf::round_to_int;

/// A [`SpawnRng`] over `SeedRandom.Xorshift`; not Unity's generator, so streams differ.
#[derive(Debug, Clone)]
pub struct XorshiftRng(pub u32);

impl XorshiftRng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
}

impl SpawnRng for XorshiftRng {
    fn value(&mut self) -> f32 {
        self.next() as f32 * 2.328_306_4e-10
    }

    fn range_f(&mut self, min: f32, max: f32) -> f32 {
        min + self.value() * (max - min)
    }

    fn range_i(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }
        min + (self.next() % (max - min) as u32) as i32
    }
}
