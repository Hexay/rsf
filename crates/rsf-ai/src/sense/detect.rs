//! `SenseComponent`'s hearing, food and fire detection (the Tick steps after sight).

use crate::hazards::{FireManager, FoodManager, HazardEnv, is_on_fire};
use crate::math::{self, V3};
use crate::noise::{Intensity, NoiseEvent, NoiseManager};
use crate::senses::Senses;
use crate::vision::{Dict, Me, Sight, SightWorld};

/// What detection reads of the world beyond [`SightWorld`] and [`HazardEnv`].
pub trait DetectEnv: SightWorld + HazardEnv {
    /// `IsDestroyed` (a valid entity can be destroyed this frame).
    fn destroyed(&mut self, id: u64) -> bool;
    /// `NpcFoodManager.IsFoodImmobile`.
    fn food_immobile(&mut self, id: u64) -> bool;
    /// The `SenseComponent` team of a `BaseCorpse`'s `HeadDispenser.SourceEntity` (a prefab
    /// reference; None: not a corpse, no dispenser, no source or no SenseComponent on it).
    fn corpse_source_team(&mut self, id: u64) -> Option<String>;
    /// Our `RustNavMeshAgent.IsPositionOnNavmesh(p, out _)`.
    fn on_navmesh(&mut self, p: V3) -> bool;
    fn log_error(&mut self, msg: String);
}

/// Vanilla's `Rust.Ai.Gen2.SenseComponent.noiseRadii`.
pub fn noise_radius(i: Intensity) -> f32 {
    match i {
        Intensity::None => 0.0,
        Intensity::Low => 10.0,
        Intensity::Medium => 20.0,
        Intensity::High => 50.0,
    }
}

/// The component's hearing / food / fire fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Detect {
    pub noise_range_multiplier: f32,
    pub hearing_range: f32,
    /// `noises`: a `HashSet`, enumerated in slot order (keyed by noise id).
    pub noises: Dict<NoiseEvent>,
    pub food_range: f32,
    pub nearest_food: Option<u64>,
    pub ignored_food: Vec<u64>,
    pub fire_range: f32,
    pub nearest_fire: Option<u64>,
    pub last_melee_time: Option<f64>,
}

impl Default for Detect {
    fn default() -> Self {
        Self { noise_range_multiplier: 1.0, hearing_range: 50.0, noises: Dict::default(), food_range: 30.0, nearest_food: None, ignored_food: Vec::new(), fire_range: 20.0, nearest_fire: None, last_melee_time: None }
    }
}

fn key(n: &NoiseEvent) -> u64 {
    u64::from(n.id as u32)
}

fn targetable(senses: &Senses, w: &impl SightWorld, id: Option<u64>, now: f64) -> bool {
    senses.can_target(id.and_then(|i| w.facts(i)).as_ref(), now)
}

impl Detect {
    /// port: Rust.Ai.Gen2.SenseComponent.TickHearing
    /// Returns the noises heard this tick (`ISimpleHearingReceiver.OnHeardNoise`, in order).
    pub fn tick_hearing(&mut self, sight: &mut Sight, senses: &Senses, w: &mut impl DetectEnv, me: &Me, mgr: &NoiseManager) -> Vec<NoiseEvent> {
        let now = me.now;
        let mut heard = Vec::new();
        if self.noise_range_multiplier > 0.0 {
            let mut around = Vec::new();
            mgr.get_noises_around(me.position, self.hearing_range, &mut around);
            for n in around {
                if self.noises.get(key(&n)) == Some(&n) || n.initiator == Some(me.id) || !targetable(senses, w, n.initiator, now) || now - n.event_time > 5.0 {
                    continue;
                }
                let range = (w_(noise_radius(n.intensity)) * w_(self.noise_range_multiplier)) as f32;
                if math::distance(n.position, me.position) > range.min(self.hearing_range) {
                    continue;
                }
                self.noises.insert(key(&n), n);
                heard.push(n);
                if let Some(i) = n.initiator {
                    sight.simulate_sighting(w, me, i, n.guessed_initiator_position);
                }
            }
        }
        let stale: Vec<u64> = self.noises.iter().filter(|(_, n)| !targetable(senses, w, n.initiator, now) || now - n.event_time > 5.0).map(|(k, _)| k).collect();
        for k in stale {
            self.noises.remove(k);
        }
        heard
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindMostRelevantNoise
    pub fn find_most_relevant_noise(&self, senses: &Senses, w: &impl SightWorld, now: f64) -> Option<NoiseEvent> {
        let mut best: Option<&NoiseEvent> = None;
        for (_, n) in self.noises.iter() {
            if targetable(senses, w, n.initiator, now) && now - n.event_time <= 5.0 && best.is_none_or(|b| n.intensity > b.intensity) {
                best = Some(n);
            }
        }
        best.copied()
    }

    /// port: Rust.Ai.Gen2.SenseComponent.ForgetAllNoises
    pub fn forget_all_noises(&mut self) {
        self.noises = Dict::default();
    }

    /// port: Rust.Ai.Gen2.SenseComponent.IgnoreFood
    pub fn ignore_food(&mut self, food: u64) {
        if !self.ignored_food.contains(&food) {
            self.ignored_food.push(food);
        }
        if self.nearest_food == Some(food) {
            self.nearest_food = None;
        }
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindFood
    pub fn find_food(&self, w: &mut impl DetectEnv, mgr: &FoodManager) -> Option<u64> {
        let f = self.nearest_food?;
        (w.is_valid(f) && !w.destroyed(f) && mgr.contains(w, f)).then_some(f)
    }

    /// port: Rust.Ai.Gen2.SenseComponent.TickFoodDetection
    pub fn tick_food_detection(&mut self, senses: &Senses, w: &mut impl DetectEnv, me: &Me, mgr: &FoodManager) {
        self.nearest_food = None;
        if self.food_range <= 0.0 {
            return;
        }
        let max = self.food_range * self.food_range;
        let mut best = f32::MAX;
        let mut around = Vec::new();
        mgr.get_food_around(me.position, self.food_range, &mut around);
        self.forget_vanished_ignored_food(w);
        for item in around {
            let d = math::sqr_magnitude(math::sub(HazardEnv::position(w, item), me.position));
            if d >= best || d >= max || !w.food_immobile(item) || self.ignored_food.contains(&item) {
                continue;
            }
            let own_kill = w.corpse_source_team(item).is_some_and(|t| senses.in_same_team_as(Some(&t)));
            let at = HazardEnv::position(w, item);
            if own_kill || !w.on_navmesh(at) {
                continue;
            }
            self.nearest_food = Some(item);
            best = d;
        }
    }

    /// port: Rust.Ai.Gen2.SenseComponent.ForgetVanishedIgnoredFood
    pub fn forget_vanished_ignored_food(&mut self, w: &mut impl DetectEnv) {
        self.ignored_food.retain(|&f| w.is_valid(f) && !w.destroyed(f));
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindFire
    pub fn find_fire(&mut self, w: &mut impl DetectEnv) -> Option<u64> {
        if let Some(f) = self.nearest_fire
            && (!w.is_valid(f) || w.destroyed(f) || !is_on_fire(w, f))
        {
            self.nearest_fire = None;
        }
        self.nearest_fire
    }

    /// port: Rust.Ai.Gen2.SenseComponent.TickFireDetection
    /// Returns whether `onFireMelee` fired.
    pub fn tick_fire_detection(&mut self, senses: &Senses, w: &mut impl DetectEnv, me: &Me, mgr: &FireManager) -> bool {
        if self.fire_range <= 0.0 {
            return false;
        }
        let mut fired = false;
        if let Some(t) = senses.target
            && let Some(m) = mgr.did_melee_with_fire_recently(w, me.id, t, 10.0)
            && self.last_melee_time != Some(m)
        {
            self.last_melee_time = Some(m);
            fired = true;
        }
        let mut around = Vec::new();
        mgr.get_fires_around(w, me.position, self.fire_range, &mut around);
        let max = self.fire_range * self.fire_range;
        let (mut found, mut best) = (None, f32::MAX);
        for item in around {
            let d = math::sqr_magnitude(math::sub(HazardEnv::position(w, item), me.position));
            if d < best && d < max {
                found = Some(item);
                best = d;
            }
        }
        if found.is_some() {
            self.nearest_fire = found;
        }
        fired
    }
}

fn w_(x: f32) -> f64 {
    f64::from(x)
}
