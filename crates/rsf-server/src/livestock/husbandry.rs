//! The figures `RequestAnimalStats` reports, from the animal's prefab, genes, health and timers:
//! trust tiers, age, yield, dung and sale value (`LivestockAnimal`, `Cow`, `Sheep`).

use super::genes::{self, Gene};
use crate::math::mathf::{clamp01, inverse_lerp_exact, lerp_exact};
use crate::truth::livestock::LivestockFields;

/// `Livestock.trustToFollow`, `trustToTolerate`, `trustToLead`, `maxTrust`.
pub const TRUST: [f32; 4] = [5.0, 30.0, 300.0, 900.0];

/// port: LivestockAnimal.TierFor — Stranger 0 … Herd 4.
#[crate::probe::hit]
pub fn tier_for(seconds: f32) -> i32 {
    TRUST.iter().rposition(|&t| seconds >= t).map_or(0, |i| i as i32 + 1)
}

/// port: LivestockAnimal.ThresholdFor
#[crate::probe::hit]
fn threshold_for(tier: i32) -> f32 {
    usize::try_from(tier - 1).ok().and_then(|i| TRUST.get(i)).copied().unwrap_or(0.0)
}

/// port: LivestockAnimal.ProgressInTier
#[crate::probe::hit]
pub fn progress_in_tier(seconds: f32) -> f32 {
    let tier = tier_for(seconds);
    if tier == 4 {
        return 1.0;
    }
    let (lo, hi) = (threshold_for(tier), threshold_for(tier + 1));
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

/// `Mathf.RoundToInt` (banker's rounding).
pub(super) fn round_to_int(v: f32) -> i32 {
    v.round_ties_even() as i32
}

pub struct Animal<'a> {
    pub f: &'a LivestockFields,
    pub genes: i32,
    /// `Condition`: health over max health (the unsent part `TickCondition` holds back is not
    /// ported, so 0).
    pub condition: f32,
    /// `ageTimer.Remaining` while it runs.
    pub age_left: Option<f32>,
    /// `IsBred`: a mother is set.
    pub bred: bool,
}

impl Animal<'_> {
    fn scale(&self, g: Gene) -> f32 {
        genes::scale(self.genes, g)
    }

    /// `AgeLifetime` = TimeToGrow × LifespanScale (adults: the Longevity gene) × `ageScale` 1;
    /// `AgingEnabled` = TimeToGrow > 0.
    fn age_lifetime(&self) -> f32 {
        let span = if self.f.adult { self.scale(Gene::Longevity) } else { 1.0 };
        self.f.time_to_grow * span
    }

    /// port: LivestockAnimal.AgeSeconds
    #[crate::probe::hit]
    pub fn age_seconds(&self) -> f32 {
        match self.age_left.filter(|_| self.f.time_to_grow > 0.0) {
            Some(left) => (self.age_lifetime() - left).max(0.0),
            None => 0.0,
        }
    }

    /// port: LivestockAnimal.AgeFraction
    #[crate::probe::hit]
    pub fn age_fraction(&self) -> f32 {
        let life = self.age_lifetime();
        match self.age_left.filter(|_| self.f.time_to_grow > 0.0 && self.f.adult && life > 0.0) {
            Some(left) => clamp01(1.0 - left / life),
            None => 0.0,
        }
    }

    /// port: Cow.TryGetYield / Sheep.TryGetYield (`geneYieldGood` sets the best of breed).
    #[crate::probe::hit]
    pub fn yield_now(&self) -> Option<Yield> {
        let (s, good) = (self.scale(Gene::Yield), genes::good(Gene::Yield).max(0.01));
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

    /// port: LivestockAnimal.NextDungInterval and DungBestOfBreed, when `DungEnabled`.
    #[crate::probe::hit]
    pub fn dung(&self) -> Option<(&str, f32, f32)> {
        let item = self.f.dung_item.as_deref().filter(|_| self.f.dung_interval > 0.0)?;
        // DungIntervalConditionScale: dungSlowestScale 3 at dungConditionFloor 0.15, 1 at 0.8.
        let slow = lerp_exact(3.0, 1.0, inverse_lerp_exact(0.15, 0.8, self.condition));
        let next = (f64::from(self.f.dung_interval) / f64::from(self.scale(Gene::Dung)) * f64::from(slow)) as f32;
        let best = self.f.dung_interval / genes::good(Gene::Dung).max(0.01);
        Some((item, next, if next > 0.0 { clamp01(best / next) } else { 0.0 }))
    }

    /// port: LivestockAnimal.SaleValueScale — species (`LivestockSpecies.SaleValueScale`, 1 for
    /// the cow's: hunt-10 s7's calf payload) × genes × condition × age × origin.
    #[crate::probe::hit]
    pub fn sale_value(&self) -> f32 {
        let condition = lerp_exact(0.4, 1.0, inverse_lerp_exact(0.15, 0.8, self.condition));
        let age = lerp_exact(1.0, 0.5, inverse_lerp_exact(0.5, 1.0, self.age_fraction()));
        let origin = if self.bred { 1.0 } else { clamp01(1.0 - 0.85) };
        let v = f64::from(genes::sale_scale(self.genes)) * f64::from(condition) * f64::from(age) * f64::from(origin);
        v as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wild_calf_reports_vanillas_yield_and_sale_value() {
        let v = serde_json::json!({"Age": "Infant", "TimeToGrow": 3600.0, "DungInterval": 600.0, "MilkDef": "item:milk", "MilkAmount": 1, "MilkCooldown": 300.0});
        let f = crate::truth::livestock::parse(&v, &["Cow".into(), "LivestockAnimal".into()]).unwrap();
        let a = Animal { f: &f, genes: 0x041A_D659, condition: 1.0, age_left: None, bred: false };
        let y = a.yield_now().unwrap();
        assert_eq!((y.amount, y.interval, y.best_of_breed), (1, 300.0, 0.3125));
        assert_eq!(a.dung(), None, "a calf has no DungItem");
        assert_eq!(a.sale_value().to_bits(), 0x3e21_47ac, "hunt-10 s7 calfmale 33309");
        assert_eq!((tier_for(0.2), tier_for(30.0), tier_for(900.0)), (0, 2, 4));
        assert_eq!(progress_in_tier(165.0), 0.5);
    }
}
