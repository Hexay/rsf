//! The farm world: growables and planters by net id, the clock, Random, convars, the quality
//! work queue, the engine leaves ([`Env`]) and the effects a host applies ([`Effect`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use rsf_cast::MonoClamp;
use std::sync::Arc;

use rsf_vectors::Trace;

use crate::cache::TimeCached;
use crate::genes::Genes;
use crate::props::{PlantProperties, Plants};
use crate::rng::{Rand, Seek, UnityRandom};

/// `BaseEntity.Flags.Reserved1` = `GrowableEntity.GodSpawn`.
pub const GOD_SPAWN: i32 = 0x80;

/// `ConVar.Server` plant convars, vanilla defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Convars {
    pub planttick: f32,
    pub planttickscale: f32,
    pub use_minimum_plant_condition: bool,
    pub non_planter_death_chance_per_tick: f32,
    pub optimal_planter_quality_saturation: f32,
    pub plant_light_detection: bool,
}

impl Default for Convars {
    fn default() -> Self {
        Self {
            planttick: 60.0,
            planttickscale: 1.0,
            use_minimum_plant_condition: true,
            non_planter_death_chance_per_tick: 0.005,
            optimal_planter_quality_saturation: 0.6,
            plant_light_detection: true,
        }
    }
}

/// An engine read farming makes. Positions are the asking entity's (`transform.position`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaf {
    /// `GrowableEntity.SunRaycast(pos + up)`: 1 when nothing blocks the way to the sun, else 0.
    SunRaycast,
    /// `GrowableEntity.CalculateArtificialLightExposure(transform)`: 1 = a lit ceiling light in range.
    ArtificialLight,
    /// `GrowableEntity.CalculateArtificialTemperature(transform)`: the strongest heat source.
    ArtificialTemperature,
    /// `Climate.GetTemperature(pos)`
    Temperature,
    /// `Climate.GetRain(pos)`
    Rain,
    /// `WaterCatcher.TestIsOutside(transform, up, 0.5, PlanterBox.outsideTestDistance)`: 1/0.
    Outside,
    /// `GrowableEntity.GetGroundTypeValue(pos)`
    GroundType,
    /// `TerrainMeta.BiomeMap.GetBiomeMaxType(pos)` (the enum's value)
    Biome,
    /// `WaterLevel.Test(pos, waves: true, volumes: true, this)`: 1/0.
    UnderWater,
}

/// The host answers [`Leaf`]s from its world; the vector harness from the records.
pub trait Env {
    fn leaf(&mut self, leaf: Leaf, ent: u64, pos: [f32; 3]) -> f32;
    /// A harvest `Item.Drop` (no receiver) just happened. The `DroppedItem` it spawns is the host's,
    /// with its own draws; a host applying [`Effect::Give`] later does nothing here.
    fn dropped(&mut self, _rng: &mut UnityRandom, _trace: Option<&mut Trace>) {}
}

#[derive(Debug, Clone, PartialEq)]
pub struct Growable {
    pub prefab: u32,
    pub pos: [f32; 3],
    /// `parentEntity`; `planter` is vanilla's cache of it as a PlanterBox (`GetPlanter`).
    pub parent: Option<u64>,
    pub planter: Option<u64>,
    pub flags: i32,
    pub health: f32,
    /// `MaxHealth()` (`_maxHealth`, 100 for every plant prefab)
    pub max_health: f32,
    pub dead: bool,
    pub destroyed: bool,
    /// Kill finished: `net` freed, so `IsValid()` is false (mid kill cascade it is still valid).
    pub freed: bool,
    pub under_water: bool,
    pub seasons: i32,
    pub harvests: i32,
    pub terrain_type_value: f32,
    pub yield_pool: f32,
    pub stage_age: f32,
    pub state: i32,
    pub age: f32,
    pub light_quality: f32,
    pub ground_quality: f32,
    pub water_quality: f32,
    pub water_consumption: f32,
    pub fertilized: bool,
    pub temperature_quality: f32,
    pub overall_quality: f32,
    pub yield_: f32,
    pub genes: Genes,
    pub sun: Option<TimeCached>,
    pub art_light: Option<TimeCached>,
    pub art_temp: Option<TimeCached>,
}

impl Growable {
    pub fn new(prefab: u32, pos: [f32; 3], parent: Option<u64>) -> Self {
        Self {
            prefab,
            pos,
            parent,
            planter: None,
            flags: 0,
            health: 0.0,
            max_health: 100.0,
            dead: false,
            destroyed: false,
            freed: false,
            under_water: false,
            seasons: 0,
            harvests: 0,
            terrain_type_value: 0.0,
            yield_pool: 0.0,
            stage_age: 0.0,
            state: 0,
            age: 0.0,
            light_quality: 0.0,
            ground_quality: 1.0,
            water_quality: 0.0,
            water_consumption: 0.0,
            fertilized: false,
            temperature_quality: 0.0,
            overall_quality: 0.0,
            yield_: 0.0,
            genes: Genes::default(),
            sun: None,
            art_light: None,
            art_temp: None,
        }
    }

    pub fn god(&self) -> bool {
        self.flags & GOD_SPAWN != 0
    }

    /// port: BaseCombatEntity.health (set) — clamped to [0, MaxHealth].
    pub fn set_health(&mut self, v: f32) {
        self.health = v.mono_clamp(0.0, self.max_health);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Planter {
    pub prefab: u32,
    pub pos: [f32; 3],
    /// `PlanterBoxStatic`: no time caches, no RefreshGrowables.
    pub is_static: bool,
    pub soil_saturation: i32,
    pub soil_saturation_max: i32,
    /// `children` in order (growables and anything else parented).
    pub children: Vec<u64>,
    /// Fertilizer stacks by inventory slot: (slot, amount).
    pub fertilizer: Vec<(i32, i32)>,
    pub sun: Option<TimeCached>,
    pub art_light: Option<TimeCached>,
    pub plant_temp: Option<TimeCached>,
    pub plant_art_temp: Option<TimeCached>,
    /// `TimeSince` stamps.
    pub last_splash_network_update: f32,
    pub last_rain_check: f32,
    pub destroyed: bool,
}

impl Planter {
    pub fn new(prefab: u32, pos: [f32; 3], soil_saturation_max: i32, is_static: bool) -> Self {
        Self {
            prefab,
            pos,
            is_static,
            soil_saturation: 0,
            soil_saturation_max,
            children: Vec::new(),
            fertilizer: Vec::new(),
            sun: None,
            art_light: None,
            plant_temp: None,
            plant_art_temp: None,
            last_splash_network_update: 0.0,
            last_rain_check: 0.0,
            destroyed: false,
        }
    }

    /// port: PlanterBox.soilSaturationFraction
    pub fn saturation_fraction(&self) -> f32 {
        self.soil_saturation as f32 / self.soil_saturation_max as f32
    }
}

/// What the host applies after a call.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// `SendNetworkUpdate`
    Dirty(u64),
    /// `BaseCombatEntity.Die` (the plant is killed; the host removes it from its parent).
    Die(u64),
    /// An item to a player (`None`: dropped at the plant, `pos + up * 0.5`, velocity up).
    Give { from: u64, player: Option<u64>, item: String, amount: i32, genes: Option<i32>, condition: Option<f32> },
    /// `ItemModConsume.DoAction` on a fresh item (RPC_EatFruit).
    Eat { from: u64, player: u64, item: String, amount: i32 },
    /// `Effect.server.Run(path, pos, up)`
    Fx { path: String, pos: [f32; 3] },
    /// One fertilizer used from an inventory slot.
    UseFertilizer { planter: u64, slot: i32 },
}

#[derive(Default)]
pub struct Farm {
    pub plants: Arc<Plants>,
    pub growables: BTreeMap<u64, Growable>,
    pub planters: BTreeMap<u64, Planter>,
    /// `Time.time`
    pub time: f32,
    pub rng: UnityRandom,
    /// The host's [`Seek`] while it lends its own stream (lockstep).
    pub seeker: Option<Box<dyn Seek>>,
    pub conv: Convars,
    /// `TOD_Sky.Instance.Cycle.Hour` / `.IsNight`
    pub hour: f32,
    pub is_night: bool,
    /// `Rust.Application.isLoadingSave`
    pub loading_save: bool,
    /// `GrowableEntity.growableEntityUpdateQueue` (queue order; membership = the HashSet).
    pub queue: VecDeque<u64>,
    /// Item shortnames whose definition has `condition.enabled` (fruit given one per unit).
    pub condition_items: BTreeSet<String>,
    pub effects: Vec<Effect>,
    pub trace: Option<Trace>,
}

impl Farm {
    pub fn g(&self, id: u64) -> &Growable {
        &self.growables[&id]
    }

    pub fn gm(&mut self, id: u64) -> &mut Growable {
        self.growables.get_mut(&id).unwrap_or_else(|| panic!("no growable {id}"))
    }

    pub fn p(&self, id: u64) -> &Planter {
        &self.planters[&id]
    }

    pub fn pm(&mut self, id: u64) -> &mut Planter {
        self.planters.get_mut(&id).unwrap_or_else(|| panic!("no planter {id}"))
    }

    /// The growable's `Properties` (a growable without one is not in `plants`).
    pub fn props(&self, id: u64) -> &PlantProperties {
        let prefab = self.g(id).prefab;
        self.plants.get(prefab).unwrap_or_else(|| panic!("no plant properties for {prefab}"))
    }

    /// port: GrowableEntity.get_currentStage — `Properties.stages[State]`.
    pub fn stage(&self, id: u64) -> crate::props::Stage {
        crate::trace::mark("GrowableEntity.get_currentStage");
        self.props(id).stages[self.g(id).state as usize]
    }

    /// `growDeltaTime` = planttick × planttickscale.
    pub fn grow_dt(&self) -> f32 {
        self.conv.planttick * self.conv.planttickscale
    }

    /// [`Self::rng`] for a keyed draw (through [`Self::seeker`]).
    pub fn draws(&mut self) -> Rand<'_> {
        Rand { g: &mut self.rng, seek: self.seeker.as_deref_mut().map(|s| s as &mut dyn Seek) }
    }
}
