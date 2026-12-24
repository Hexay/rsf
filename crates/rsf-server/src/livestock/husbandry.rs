//! The figures `RequestAnimalStats` reports, from the animal's prefab, genes, health and timers:
//! trust tiers, age, yield, dung and sale value (`LivestockAnimal`, `Cow`, `Sheep`).

use rsf_ai::livestock::Convars;

use super::genes::{self, Gene};
use crate::math::mathf::{clamp01, inverse_lerp_exact, lerp_exact};
use crate::truth::livestock::LivestockFields;

/// `Livestock.trustToFollow`, `trustToTolerate`, `trustToLead`, `maxTrust` (convars).
pub fn trust(world: &bevy_ecs::world::World) -> [f32; 4] {
    thresholds(&super::convars::of(world))
}

/// [`trust`] of a convar set.
pub fn thresholds(c: &Convars) -> [f32; 4] {
    [c.trust_to_follow, c.trust_to_tolerate, c.trust_to_lead, c.max_trust]
}

/// port: Rust.Ai.Gen2.LivestockAnimal.TierFor — Stranger 0 … Herd 4 (`trust`: the four thresholds).
#[crate::probe::hit]
pub fn tier_for(seconds: f32, trust: &[f32; 4]) -> i32 {
    trust.iter().rposition(|&t| seconds >= t).map_or(0, |i| i as i32 + 1)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.ThresholdFor
#[crate::probe::hit]
fn threshold_for(tier: i32, trust: &[f32; 4]) -> f32 {
    usize::try_from(tier - 1).ok().and_then(|i| trust.get(i)).copied().unwrap_or(0.0)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.ProgressInTier
#[crate::probe::hit]
pub fn progress_in_tier(seconds: f32, trust: &[f32; 4]) -> f32 {
    let tier = tier_for(seconds, trust);
    if tier == 4 {
        return 1.0;
    }
    let (lo, hi) = (threshold_for(tier, trust), threshold_for(tier + 1, trust));
    if hi > lo { clamp01((seconds - lo) / (hi - lo)) } else { 0.0 }
}

/// What one `TryGetYield` reports.
#[derive(Debug, Clone, PartialEq)]
pub struct Yield {
    pub item: String,
    pub amount: i32,
    pub interval: f32,
    pub best_of_breed: f32,
}

pub(super) use crate::math::mathf::round_to_int;

pub struct Animal<'a> {
    pub f: &'a LivestockFields,
    pub genes: i32,
    /// `Condition`: health (plus `TickCondition`'s unsent part) over max health.
    pub condition: f32,
    /// `ageTimer.Remaining` while it runs.
    pub age_left: Option<f32>,
    /// `IsBred`: a mother is set.
    pub bred: bool,
    /// `SpeciesSaleScale()`.
    pub species_sale: f32,
    pub cv: &'a Convars,
}

impl Animal<'_> {
    fn scale(&self, g: Gene) -> f32 {
        genes::scale(self.genes, g, self.cv)
    }

    /// `AgeLifetime` = TimeToGrow × LifespanScale (adults: the Longevity gene) × `ageScale`.
    fn age_lifetime(&self) -> f32 {
        let span = if self.f.adult { self.scale(Gene::Longevity) } else { 1.0 };
        self.f.time_to_grow * span * self.cv.age_scale
    }

    /// How far `condition` is from `floor` to `full` (at least 0.01 above it).
    fn condition_band(&self, floor: f32, full: f32) -> f32 {
        inverse_lerp_exact(floor, full.max(floor + 0.01), self.condition)
    }

    fn aging_enabled(&self) -> bool {
        self.f.time_to_grow > 0.0 && self.cv.age_scale > 0.0
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.AgeSeconds
    #[crate::probe::hit]
    pub fn age_seconds(&self) -> f32 {
        match self.age_left.filter(|_| self.aging_enabled()) {
            Some(left) => (self.age_lifetime() - left).max(0.0),
            None => 0.0,
        }
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.AgeFraction
    #[crate::probe::hit]
    pub fn age_fraction(&self) -> f32 {
        let life = self.age_lifetime();
        match self.age_left.filter(|_| self.aging_enabled() && self.f.adult && life > 0.0) {
            Some(left) => clamp01(1.0 - left / life),
            None => 0.0,
        }
    }

    /// port: Cow.TryGetYield (`geneYieldGood` sets the best of breed).
    /// port: Sheep.TryGetYield
    #[crate::probe::hit]
    pub fn yield_now(&self) -> Option<Yield> {
        let (s, good) = (self.scale(Gene::Yield), genes::good(Gene::Yield, self.cv).max(0.01));
        if let Some((item, milk, cooldown)) = &self.f.milk {
            let amount = round_to_int(*milk as f32 * s).max(1);
            let interval = cooldown / s;
            let best_amount = round_to_int(*milk as f32 * good).max(1);
            let best_interval = cooldown / good;
            let best_of_breed = if interval > 0.0 && best_interval > 0.0 {
                clamp01(amount as f32 / interval / (best_amount as f32 / best_interval))
            } else {
                0.0
            };
            return (interval > 0.0).then(|| Yield { item: item.clone(), amount, interval, best_of_breed });
        }
        let (cooldown, items) = self.f.shear.as_ref()?;
        let interval = cooldown / s;
        let (mut best, mut amount, mut best_amount) = (None, 0, 0);
        for (item, n) in items {
            let fleece = if *n <= 0.0 { 0 } else { round_to_int(n * s) };
            if fleece > amount {
                (best, amount, best_amount) = (Some(item), fleece, round_to_int(n * good));
            }
        }
        let best_interval = cooldown / good;
        let best_of_breed = if interval > 0.0 && best_interval > 0.0 && best_amount > 0 {
            clamp01(amount as f32 / interval / (best_amount as f32 / best_interval))
        } else {
            0.0
        };
        best.filter(|_| interval > 0.0).map(|i| Yield { item: i.clone(), amount, interval, best_of_breed })
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.NextDungInterval, when `DungEnabled`.
    /// port: Rust.Ai.Gen2.LivestockAnimal.DungBestOfBreed
    #[crate::probe::hit]
    pub fn dung(&self) -> Option<(&str, f32, f32)> {
        let item = self.f.dung_item.as_deref().filter(|_| self.f.dung_interval > 0.0)?;
        let cv = self.cv;
        // DungIntervalConditionScale
        let slow = lerp_exact(cv.dung_slowest_scale.max(1.0), 1.0, self.condition_band(cv.dung_condition_floor, cv.dung_condition_full));
        let next = (f64::from(self.f.dung_interval) / f64::from(self.scale(Gene::Dung)) * f64::from(slow)) as f32;
        let best = self.f.dung_interval / genes::good(Gene::Dung, cv).max(0.01);
        Some((item, next, if next > 0.0 { clamp01(best / next) } else { 0.0 }))
    }

    /// `SaleValueScale`'s product: species × genes × condition × age × origin (the port is
    /// `stats::sale_value_scale`).
    pub fn sale_value(&self) -> f32 {
        let cv = self.cv;
        let condition = lerp_exact(clamp01(cv.price_worst_scale), 1.0, self.condition_band(cv.price_condition_floor, cv.price_condition_full));
        let age = lerp_exact(1.0, clamp01(cv.price_oldest_scale), inverse_lerp_exact(clamp01(cv.price_age_prime), 1.0, self.age_fraction()));
        let origin = if self.bred { 1.0 } else { clamp01(1.0 - cv.price_wild_penalty) };
        let v = f64::from(self.species_sale)
            * f64::from(genes::sale_scale(self.genes, cv))
            * f64::from(condition)
            * f64::from(age)
            * f64::from(origin);
        v as f32
    }
}
