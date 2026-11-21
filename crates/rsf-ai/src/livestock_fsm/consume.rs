//! `Trans_IsConsumeLocationInRange` (graze / drink search: open terrain first, then troughs and
//! barrels) and `State_ConsumeAtLocation` (walk there, eat or drink) with their subclasses.

use super::geo::{self, gait, nearest_beyond, yaw};
use super::{LivestockFsmEnv, Mind, move_with_ramped_speed, time};
use crate::animal::env::Gait;
use crate::fsm::Status;
use crate::livestock::footprint::{Footprint, clearance_of, is_clear};
use crate::math::{self, V3, add, sub};
use crate::timer::TimeUntil;

/// `Trans_IsConsumeLocationInRange.DeployableSearch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeployableSearch {
    None,
    Found,
    NothingToGain,
    Busy,
}

/// The subclass: `Trans_IsGrazeLocationInRange` or `Trans_IsDrinkSourceInRange`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Need {
    Graze { search_radius: f32, grazing_splats: i32, grazing_biomes: i32 },
    Drink,
}

const MUZZLE_HEIGHT: f32 = 0.8;
const CONSUME_BLOCKERS: i32 = 2162688;
const STANDING_BEARINGS: [f32; 13] = [0.0, 15.0, -15.0, 30.0, -30.0, 45.0, -45.0, 60.0, -60.0, 75.0, -75.0, 90.0, -90.0];

/// `Trans_IsConsumeLocationInRange`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConsumeSearch {
    pub need: Need,
    pub standoff: f32,
    pub retry_delay: f32,
    /// `TerrainTopology.Enum`.
    pub topology: i32,
    pub next_terrain_search: TimeUntil,
}

impl ConsumeSearch {
    /// `Trans_IsGrazeLocationInRange()`: Field | Forest | Forestside; splats 48; Arid | Temperate |
    /// Tundra | Jungle.
    pub fn graze() -> Self {
        Self::new(Need::Graze { search_radius: 10.0, grazing_splats: 48, grazing_biomes: 0x1 | 0x2 | 0x4 | 0x10 }, 0x1 | 0x20 | 0x40)
    }

    /// `Trans_IsDrinkSourceInRange()`: River | Riverside | Lake | Lakeside.
    pub fn drink() -> Self {
        Self::new(Need::Drink, 0x4000 | 0x8000 | 0x10000 | 0x20000)
    }

    fn new(need: Need, topology: i32) -> Self {
        Self { need, standoff: 1.5, retry_delay: 30.0, topology, next_terrain_search: TimeUntil::default() }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsGrazeLocationInRange.IsInNeed
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsDrinkSourceInRange.IsInNeed
    pub fn is_in_need(&self, env: &mut impl LivestockFsmEnv) -> bool {
        match self.need {
            Need::Graze { .. } => env.needs_food(),
            Need::Drink => env.needs_water(),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsGrazeLocationInRange.FindDeployables
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsDrinkSourceInRange.FindDeployables
    pub fn find_deployables(&self, env: &mut impl LivestockFsmEnv) -> Vec<u64> {
        match self.need {
            Need::Graze { .. } => env.find_food_troughs(),
            Need::Drink => env.find_drink_barrels(),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsGrazeLocationInRange.IsUsableTerrain
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsDrinkSourceInRange.IsUsableTerrain
    pub fn is_usable_terrain(&self, env: &mut impl LivestockFsmEnv, p: V3) -> bool {
        match self.need {
            Need::Graze { grazing_splats, grazing_biomes, .. } => {
                env.is_splat(p, grazing_splats) && env.is_biome(p, grazing_biomes) && !env.is_overgrazed(p)
            }
            Need::Drink => env.is_drinkable_shore(p),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsGrazeLocationInRange.TerrainSearchRadius
    pub fn terrain_search_radius(&self, env: &mut impl LivestockFsmEnv) -> f32 {
        match self.need {
            Need::Graze { search_radius, .. } => search_radius,
            Need::Drink => env.consume_search_radius(),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsGrazeLocationInRange.OnTerrainSearchFailed
    pub fn on_terrain_search_failed(&self, env: &impl LivestockFsmEnv, mind: &mut Mind) {
        if let Need::Graze { .. } = self.need {
            mind.last_food_search_failed.set(time(env), 0.0);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsGrazeLocationInRange.CanGainFromDeployables
    pub fn can_gain_from_deployables(&self, env: &mut impl LivestockFsmEnv) -> bool {
        match self.need {
            Need::Graze { .. } => env.fullness() < env.trough_fullness_ceiling(),
            Need::Drink => true,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsGrazeLocationInRange.OnNothingToGainFromDeployables
    pub fn on_nothing_to_gain_from_deployables(&self, env: &mut impl LivestockFsmEnv) {
        if let Need::Graze { .. } = self.need {
            env.record_helping_source(true);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsConsumeLocationInRange.EvaluateInternal
    pub fn evaluate(&mut self, env: &mut impl LivestockFsmEnv, mind: &mut Mind) -> bool {
        if env.is_night() || !self.is_in_need(env) {
            return false;
        }
        let (found, searched) = self.try_find_terrain(env, mind);
        if found {
            return true;
        }
        match self.try_find_deployable(env, mind) {
            DeployableSearch::Found => true,
            DeployableSearch::NothingToGain => {
                self.on_nothing_to_gain_from_deployables(env);
                false
            }
            DeployableSearch::Busy => false,
            DeployableSearch::None => {
                if searched {
                    self.on_terrain_search_failed(env, mind);
                }
                false
            }
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsConsumeLocationInRange.TryFindDeployable
    pub fn try_find_deployable(&self, env: &mut impl LivestockFsmEnv, mind: &mut Mind) -> DeployableSearch {
        let list = self.find_deployables(env);
        if !list.is_empty() && !self.can_gain_from_deployables(env) {
            return DeployableSearch::NothingToGain;
        }
        let here = env.position();
        let taken = env.gather_resting_footprints(here);
        let mut positions = Vec::with_capacity(list.len());
        for &d in &list {
            positions.push(if env.entity_exists(d) { Some(env.entity_position(d)) } else { None });
        }
        let mut beyond = -1.0;
        let mut best: Option<(u64, V3)> = None;
        let mut best_clearance = f32::MIN;
        for _ in 0..3 {
            let (i, d) = nearest_beyond(positions.iter().copied().enumerate(), here, beyond);
            beyond = d;
            let Some(i) = i else { break };
            let dep = list[i];
            if let Some((spot, clearance)) = self.try_find_standing_spot(env, dep, &taken) {
                if is_clear(clearance) {
                    return found(mind, dep, spot);
                }
                if clearance > best_clearance {
                    best = Some((dep, spot));
                    best_clearance = clearance;
                }
            }
        }
        let Some((dep, spot)) = best else { return DeployableSearch::None };
        if best_clearance < 0.0 { DeployableSearch::Busy } else { found(mind, dep, spot) }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsConsumeLocationInRange.TryFindStandingSpot
    /// (spot, clearance).
    pub fn try_find_standing_spot(&self, env: &mut impl LivestockFsmEnv, deployable: u64, taken: &[Footprint]) -> Option<(V3, f32)> {
        let dep = env.entity_position(deployable);
        let d = sub(env.position(), dep);
        let flat = [d[0], 0.0, d[2]];
        let dir = if math::sqr_magnitude(flat) > 0.01 { math::normalized(flat) } else { env.forward() };
        let stopping = env.agent_stopping_distance();
        let mut spots = Vec::new();
        let mut clear = Vec::new();
        for y in STANDING_BEARINGS {
            let p = add(dep, geo::scale(yaw(y, dir), self.standoff));
            if let Some(hit) = env.sample_position(p, 2.0) {
                spots.push(hit);
                let fp = env.resting_footprint_for(hit, stopping);
                clear.push(clearance_of(taken, &fp));
            }
        }
        for j in 0..spots.len() {
            if is_clear(clear[j]) {
                if self.can_use_from(env, deployable, spots[j]) {
                    return Some((spots[j], clear[j]));
                }
                clear[j] = f32::MIN;
            }
        }
        loop {
            let mut best: Option<usize> = None;
            for k in 0..spots.len() {
                if clear[k] > f32::MIN && best.is_none_or(|b| clear[k] > clear[b]) {
                    best = Some(k);
                }
            }
            let b = best?;
            if self.can_use_from(env, deployable, spots[b]) {
                return Some((spots[b], clear[b]));
            }
            clear[b] = f32::MIN;
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsConsumeLocationInRange.CanUseFrom
    pub fn can_use_from(&self, env: &mut impl LivestockFsmEnv, deployable: u64, spot: V3) -> bool {
        if !env.agent_can_reach(spot) {
            return false;
        }
        let root = root_of(env, deployable);
        let centre = env.center_point(root);
        env.line_of_sight(add(spot, [0.0, MUZZLE_HEIGHT, 0.0]), centre, CONSUME_BLOCKERS, root)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsConsumeLocationInRange.TryFindTerrain
    /// (found, searched).
    pub fn try_find_terrain(&mut self, env: &mut impl LivestockFsmEnv, mind: &mut Mind) -> (bool, bool) {
        if self.next_terrain_search.get(time(env)) > 0.0 {
            return (false, false);
        }
        let mut from = env.nav_position();
        if env.is_infant()
            && let Some(m) = env.mother()
        {
            from = env.mother_next_position(m);
        }
        let r = self.terrain_search_radius(env);
        let (points, _) = crate::animal::eqs::sample_navigable(env, from, r, r * 0.25, 16);
        let footprints = env.gather_resting_footprints(from);
        let stopping = env.agent_stopping_distance();
        let mut any = false;
        let mut best_clear = false;
        let mut best_sqr = f32::MAX;
        let mut best_clearance = f32::MIN;
        for item in points {
            let Some(hit) = env.sample_position(item, 10.0) else { continue };
            if !(env.is_at_topology(hit, self.topology) && is_on_open_ground(env, hit) && self.is_usable_terrain(env, hit)) {
                continue;
            }
            let fp = env.resting_footprint_for(hit, stopping);
            let clearance = clearance_of(&footprints, &fp);
            let clear = is_clear(clearance);
            let sqr = math::sqr_magnitude(sub(hit, from));
            let better = if clear != best_clear { clear } else if clear { sqr < best_sqr } else { clearance > best_clearance };
            if better {
                best_sqr = sqr;
                best_clearance = clearance;
                best_clear = clear;
                mind.consume_location = Some(hit);
                mind.consume_source = None;
                any = true;
            }
        }
        if any
            && let Some(at) = mind.consume_location
            && env.agent_can_reach(at)
        {
            return (true, true);
        }
        mind.consume_location = None;
        self.next_terrain_search.set(time(env), self.retry_delay);
        (false, true)
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsConsumeLocationInRange.RootOf
pub fn root_of(env: &mut impl LivestockFsmEnv, entity: u64) -> u64 {
    let mut e = entity;
    while let Some(p) = env.parent_entity(e) {
        e = p;
    }
    e
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsConsumeLocationInRange.Found
fn found(mind: &mut Mind, deployable: u64, spot: V3) -> DeployableSearch {
    mind.consume_location = Some(spot);
    mind.consume_source = Some(deployable);
    DeployableSearch::Found
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsConsumeLocationInRange.IsOnOpenGround
pub fn is_on_open_ground(env: &mut impl LivestockFsmEnv, p: V3) -> bool {
    !env.check_sphere(sub(p, [0.0, 0.2, 0.0]), 0.25, 2097408)
}

/// `State_ConsumeAtLocation`'s subclass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Consumes {
    Graze,
    Drink,
}

/// `State_ConsumeAtLocation`; `consuming` = its `Phase.Consuming`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsumeAtLocation {
    pub kind: Consumes,
    pub distance_range: [f32; 2],
    pub max_speed: Gait,
    pub duration_range: [f32; 2],
    pub post_animation_duration: f32,
    pub min_speed: Gait,
    pub consuming: bool,
    pub end_time: TimeUntil,
    pub source: Option<u64>,
}

impl ConsumeAtLocation {
    pub fn new(kind: Consumes) -> Self {
        Self {
            kind,
            distance_range: [10.0, 20.0],
            max_speed: gait::SPRINT,
            duration_range: [5.0, 15.0],
            post_animation_duration: 3.0,
            min_speed: gait::SNEAK,
            consuming: false,
            end_time: TimeUntil::default(),
            source: None,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ConsumeAtLocation.OnStateEnter
    pub fn enter(&mut self, env: &mut impl LivestockFsmEnv, mind: &mut Mind) -> Status {
        let Some(at) = mind.consume_location else { return Status::FAILURE };
        self.source = mind.consume_source;
        mind.consume_location = None;
        mind.consume_source = None;
        let Some(hit) = env.sample_position(at, 10.0) else { return Status::FAILURE };
        if !move_with_ramped_speed(env, hit, self.distance_range[1], self.min_speed, self.max_speed) {
            return Status::FAILURE;
        }
        self.consuming = false;
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ConsumeAtLocation.OnStateUpdate
    pub fn update(&mut self, env: &mut impl LivestockFsmEnv) -> Status {
        if !self.consuming {
            if env.has_path() {
                return Status::NONE;
            }
            let src = self.source.filter(|&s| env.entity_exists(s));
            if let Some(s) = src
                && !self.can_consume_from(env, s)
            {
                return Status::FAILURE;
            }
            self.consume(env, src);
            self.consuming = true;
            let d = env.draw_range("LivestockAnimalFSM+State_ConsumeAtLocation.OnStateUpdate", self.duration_range[0], self.duration_range[1]);
            self.end_time.set(time(env), d);
            self.set_consuming(env, true);
            return Status::NONE;
        }
        if self.has_nothing_left_to_gain(env) {
            self.set_consuming(env, false);
            return Status::SUCCESS;
        }
        let left = self.end_time.get(time(env));
        if left <= self.post_animation_duration {
            self.set_consuming(env, false);
        }
        if left <= 0.0 { Status::SUCCESS } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_ConsumeAtLocation.OnStateExit
    pub fn exit(&mut self, env: &mut impl LivestockFsmEnv) {
        env.reset_path();
        self.source = None;
        self.set_consuming(env, false);
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Graze.CanConsumeFrom
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Drink.CanConsumeFrom
    pub fn can_consume_from(&self, env: &mut impl LivestockFsmEnv, source: u64) -> bool {
        match self.kind {
            Consumes::Graze => env.can_eat_from(source),
            Consumes::Drink => env.can_drink_from(source),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Graze.Consume
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Drink.Consume
    pub fn consume(&self, env: &mut impl LivestockFsmEnv, source: Option<u64>) {
        match self.kind {
            Consumes::Graze => {
                let trough = source.filter(|&s| env.is_hitch_trough(s));
                env.set_grazing_from_trough(trough);
                env.record_helping_source(trough.is_some());
                if trough.is_none() {
                    let here = env.position();
                    env.register_graze(here);
                }
            }
            Consumes::Drink => {
                if let Some(s) = source {
                    env.consume_from_barrel(s);
                }
            }
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Graze.SetConsuming
    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Drink.SetConsuming
    pub fn set_consuming(&self, env: &mut impl LivestockFsmEnv, consuming: bool) {
        match self.kind {
            Consumes::Graze => {
                env.set_grazing(consuming);
                if !consuming {
                    env.set_grazing_from_trough(None);
                }
            }
            Consumes::Drink => env.set_drinking(consuming),
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimalFSM+State_Graze.HasNothingLeftToGain
    /// (`State_Drink` keeps the base's false.)
    pub fn has_nothing_left_to_gain(&self, env: &mut impl LivestockFsmEnv) -> bool {
        match self.kind {
            Consumes::Graze => {
                if !env.is_grazing_from_trough() {
                    return env.fullness() >= 1.0;
                }
                if !(env.fullness() >= env.trough_fullness_ceiling()) {
                    return !env.has_trough_food_left();
                }
                true
            }
            Consumes::Drink => false,
        }
    }
}
