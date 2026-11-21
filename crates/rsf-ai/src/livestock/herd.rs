//! `LivestockAnimal`'s herd: herd mates and dependents from `Query.Server.GetBrainsInSphere`, the
//! calf watch, the shared flee heading and personal space. Other animals reach it as [`Mate`]
//! snapshots the host takes when asked.

use super::footprint::sqr_magnitude;
use super::{AgeStage, Convars, Livestock, LivestockEnv, Species};
use crate::math::{self, V3};
use crate::timer::TimeSince;

/// What the herd code reads of another `LivestockAnimal`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mate {
    pub id: u64,
    pub position: V3,
    pub destroyed: bool,
    pub dead: bool,
    pub species: Option<Species>,
    pub prefab_id: u32,
    pub age: AgeStage,
    pub is_male: bool,
    /// `Mother` net id (`EntityRef`, set or not).
    pub mother: Option<u64>,
    /// `IsLeading()`.
    pub leading: bool,
    /// `WantsToBeAlone`.
    pub wants_to_be_alone: bool,
    pub adult_equivalent: f32,
}

impl Mate {
    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsDependent (of another animal).
    pub fn is_dependent(&self) -> bool {
        !self.is_male || self.age != AgeStage::Adult
    }
}

pub trait HerdEnv: LivestockEnv {
    fn own_prefab_id(&self) -> u32;
    /// The `LivestockAnimal`s of `Query.Server.GetBrainsInSphere(centre, radius)`, in its order.
    fn brains_in_sphere(&mut self, centre: V3, radius: f32) -> Vec<Mate>;
    /// `EntityRef<LivestockAnimal>.Get`.
    fn mate(&mut self, id: u64) -> Option<Mate>;
    /// `SenseComponent.GetOncePerceivedEntities`' animals with their `FindLKP` (None = no LKP);
    /// None = no SenseComponent.
    fn once_perceived_animals(&mut self) -> Option<Vec<(Mate, Option<V3>)>>;
    /// `GetComponent<LivestockAnimalFSM>().WantsToBeAlone` (no FSM: false).
    fn fsm_wants_to_be_alone(&mut self) -> bool;
}

/// `LivestockAnimal`'s herd fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Herd {
    pub mother: Option<u64>,
    pub last_shielded: Option<u64>,
    pub player_lingering_over_calf: bool,
    pub shield_slot_holders: Option<[Option<u64>; 3]>,
    pub shield_slot_claimed: Option<[TimeSince; 3]>,
    pub herd_flee_heading: V3,
    pub herd_flee_heading_set: TimeSince,
    pub has_herd_flee_heading: bool,
    pub herd_distress_attacker: Option<u64>,
    pub last_herd_load_target: f32,
    pub last_packing_target: f32,
    pub last_helping_from_trough: bool,
}

impl Default for Herd {
    fn default() -> Self {
        Self {
            mother: None,
            last_shielded: None,
            player_lingering_over_calf: false,
            shield_slot_holders: None,
            shield_slot_claimed: None,
            herd_flee_heading: [0.0; 3],
            herd_flee_heading_set: TimeSince::default(),
            has_herd_flee_heading: false,
            herd_distress_attacker: None,
            last_herd_load_target: 1.0,
            last_packing_target: 1.0,
            last_helping_from_trough: false,
        }
    }
}

/// Nearest by `sqrMagnitude` to `centre`, ties keep the first (`!(d >= best)`).
fn nearest(mates: impl Iterator<Item = (Mate, V3)>, centre: V3) -> Option<Mate> {
    let mut best = f32::MAX;
    let mut out = None;
    for (m, p) in mates {
        let d = sqr_magnitude(math::sub(p, centre));
        if d.is_nan() || d < best {
            out = Some(m);
            best = d;
        }
    }
    out
}

impl Livestock {
    /// port: Rust.Ai.Gen2.LivestockAnimal.IsSameSpeciesAs — `other` vs this animal.
    pub fn is_same_species_as(&self, env: &impl HerdEnv, other: &Mate) -> bool {
        if self.species.is_some() || other.species.is_some() {
            return self.species == other.species;
        }
        env.own_prefab_id() == other.prefab_id
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsHerdMate
    pub fn is_herd_mate(&self, env: &impl HerdEnv, c: &Mate) -> bool {
        if c.id == env.own_id() || c.destroyed || c.dead {
            return false;
        }
        self.is_same_species_as(env, c)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsMyDependent
    pub fn is_my_dependent(&self, env: &impl HerdEnv, c: &Mate) -> bool {
        if !self.is_herd_mate(env, c) || !c.is_dependent() || self.is_infant() || Self::is_leading(env) {
            return false;
        }
        if self.is_male {
            return true;
        }
        c.age == AgeStage::Infant && c.mother == Some(env.own_id())
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.CountHerdMates
    pub fn count_herd_mates(&mut self, env: &mut impl HerdEnv, cv: &Convars) -> i32 {
        if self.params.social_search_radius <= 0.0 {
            return 0;
        }
        let here = env.own_position();
        let mates = env.brains_in_sphere(here, self.params.social_search_radius);
        let mut n = 0;
        let mut dependents = Vec::new();
        for m in mates {
            if !self.is_herd_mate(env, &m) {
                continue;
            }
            n += 1;
            if self.is_my_dependent(env, &m) {
                dependents.push((m, m.position));
            }
        }
        let nearest = nearest(dependents.into_iter(), here);
        if let Some(d) = nearest {
            self.remember_shielded(Some(d.id));
        }
        self.tick_calf_proximity(env, cv, nearest);
        n
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TickCalfProximity
    fn tick_calf_proximity(&mut self, env: &mut impl HerdEnv, cv: &Convars, dependent: Option<Mate>) {
        if self.is_male {
            return;
        }
        let threat = dependent.is_some_and(|d| {
            self.params.calf_threat_distance > 0.0
                && self.try_get_remembered_aggressor(env, cv).is_some_and(|a| {
                    env.entity_position(a).is_some_and(|p| math::distance(p, d.position) <= self.params.calf_threat_distance)
                })
        });
        if threat && self.herd.player_lingering_over_calf {
            self.on_calf_threatened(env.time());
        }
        self.herd.player_lingering_over_calf = threat;
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_IsProtectiveOfCalf
    pub fn is_protective_of_calf(&self, env: &mut impl HerdEnv, cv: &Convars) -> bool {
        let d = cv.motherly_duration;
        if d > 0.0 && self.calf_ever_threatened && self.last_calf_threat.get(env.time()) < d {
            return self.has_dependents_nearby(env);
        }
        false
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.get_StandsItsGround
    pub fn stands_its_ground(&self, env: &mut impl HerdEnv, cv: &Convars) -> bool {
        self.is_adult() && (self.is_male || self.is_protective_of_calf(env, cv))
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.HasDependentsNearby
    pub fn has_dependents_nearby(&self, env: &mut impl HerdEnv) -> bool {
        self.find_nearest_dependent(env, self.params.social_search_radius).is_some()
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FindNearestDependent(Single)
    pub fn find_nearest_dependent(&self, env: &mut impl HerdEnv, radius: f32) -> Option<Mate> {
        let here = env.own_position();
        self.find_nearest_dependent_around(env, here, radius)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FindNearestDependent(Vector3,Single)
    pub fn find_nearest_dependent_around(&self, env: &mut impl HerdEnv, centre: V3, radius: f32) -> Option<Mate> {
        if radius <= 0.0 {
            return None;
        }
        let mates = env.brains_in_sphere(centre, radius);
        let deps: Vec<_> = mates.into_iter().filter(|m| self.is_my_dependent(env, m)).map(|m| (m, m.position)).collect();
        nearest(deps.into_iter(), centre)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.RememberShielded
    pub fn remember_shielded(&mut self, animal: Option<u64>) {
        if animal.is_some() {
            self.herd.last_shielded = animal;
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.ClaimShieldSlot
    pub fn claim_shield_slot(&mut self, env: &mut impl HerdEnv, defender: Option<u64>) -> i32 {
        let Some(defender) = defender else { return 0 };
        let now = env.time();
        let holders = self.herd.shield_slot_holders.get_or_insert([None; 3]);
        let claimed = self.herd.shield_slot_claimed.get_or_insert([TimeSince::default(); 3]);
        let mut free = -1;
        for i in 0..3 {
            let h = holders[i].and_then(|id| env.mate(id));
            if h.is_some_and(|m| m.id == defender) {
                claimed[i].set(now, 0.0);
                return i as i32;
            }
            if free < 0 && (h.is_none_or(|m| m.dead) || claimed[i].get(now) > 5.0) {
                free = i as i32;
            }
        }
        if free < 0 {
            return 0;
        }
        holders[free as usize] = Some(defender);
        claimed[free as usize].set(now, 0.0);
        free
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FindHerdToReturnTo
    pub fn find_herd_to_return_to(&self, env: &mut impl HerdEnv) -> Option<Mate> {
        let r = self.params.regroup_search_radius;
        if self.is_infant() {
            return self.find_nearest_herd_mate(env, r);
        }
        if let Some(m) = self.find_my_led_dependent(env) {
            return Some(m);
        }
        if let Some(m) = self.herd.last_shielded.and_then(|id| env.mate(id))
            && !m.dead
            && !m.destroyed
            && self.is_my_dependent(env, &m)
        {
            return Some(m);
        }
        if let Some(m) = self.find_remembered_dependent(env) {
            return Some(m);
        }
        self.find_nearest_herd_mate(env, r)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FindMyLedDependent
    pub fn find_my_led_dependent(&self, env: &mut impl HerdEnv) -> Option<Mate> {
        let r = self.params.regroup_search_radius;
        if r <= 0.0 {
            return None;
        }
        let here = env.own_position();
        let mates = env.brains_in_sphere(here, r);
        let led: Vec<_> = mates.into_iter().filter(|m| m.leading && self.is_my_dependent(env, m)).map(|m| (m, m.position)).collect();
        nearest(led.into_iter(), here)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FindNearestHerdMate
    pub fn find_nearest_herd_mate(&self, env: &mut impl HerdEnv, radius: f32) -> Option<Mate> {
        if radius <= 0.0 {
            return None;
        }
        let here = env.own_position();
        let mates = env.brains_in_sphere(here, radius);
        let ok: Vec<_> = mates.into_iter().filter(|m| self.is_herd_mate(env, m) && !m.wants_to_be_alone).map(|m| (m, m.position)).collect();
        nearest(ok.into_iter(), here)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FindRememberedDependent
    fn find_remembered_dependent(&self, env: &mut impl HerdEnv) -> Option<Mate> {
        let seen = env.once_perceived_animals()?;
        let here = env.own_position();
        let deps: Vec<_> = seen
            .into_iter()
            .filter(|(m, lkp)| self.is_my_dependent(env, m) && lkp.is_some())
            .map(|(m, lkp)| (m, lkp.unwrap_or_default()))
            .collect();
        nearest(deps.into_iter(), here)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.TryGetHerdCentroid
    pub fn try_get_herd_centroid(&self, env: &mut impl HerdEnv) -> (bool, V3) {
        let here = env.own_position();
        if self.params.social_search_radius <= 0.0 {
            return (false, here);
        }
        let mates = env.brains_in_sphere(here, self.params.social_search_radius);
        let mut sum = here;
        let mut n = 1;
        for m in mates {
            if self.is_herd_mate(env, &m) && !m.wants_to_be_alone {
                sum = math::add(sum, m.position);
                n += 1;
            }
        }
        if n <= 1 {
            return (false, here);
        }
        let k = n as f32;
        // TODO(exact): Env → rsf_server::math::unity (no Vector3 operator/ port; per-component f32 assumed)
        (true, [sum[0] / k, sum[1] / k, sum[2] / k])
    }
}
