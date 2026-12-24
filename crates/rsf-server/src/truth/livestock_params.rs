//! A `LivestockAnimal` prefab's serialized fields as rsf-ai's [`Params`]: what its ported members
//! read (`ServerInit`, aging, dung, herd). Absent fields keep the C# initialisers (`Params::default`).

use rsf_ai::livestock::Params;
use serde_json::Value;

fn has_item(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| !s.is_empty())
}

pub fn parse(v: &Value) -> Params {
    let mut p = Params::default();
    let f = |k: &str| v.get(k).and_then(Value::as_f64).map(|x| x as f32);
    let i = |k: &str| v.get(k).and_then(Value::as_i64).and_then(|x| i32::try_from(x).ok());
    for (k, slot) in [
        ("StarvingThreshold", &mut p.starving_threshold),
        ("DayBudgetWindow", &mut p.day_budget_window),
        ("OldAgeSlowFraction", &mut p.old_age_slow_fraction),
        ("OldAgeVerySlowFraction", &mut p.old_age_very_slow_fraction),
        ("OldAgeRangeFactor", &mut p.old_age_range_factor),
        ("OldAgeRestDurationScale", &mut p.old_age_rest_duration_scale),
        ("LieDownDuration", &mut p.lie_down_duration),
        ("BedDownDuration", &mut p.bed_down_duration),
        ("RaiseHeadDuration", &mut p.raise_head_duration),
        ("CalvingLieDownSeconds", &mut p.calving_lie_down_seconds),
        ("TimeToGrow", &mut p.time_to_grow),
        ("GrowTimeVariance", &mut p.grow_time_variance),
        ("DungInterval", &mut p.dung_interval),
        ("DungIntervalVariance", &mut p.dung_interval_variance),
        ("SleepTimeVariance", &mut p.sleep_time_variance),
        ("HerdGatherDistance", &mut p.herd_gather_distance),
        ("ConsumeThreshold", &mut p.consume_threshold),
        ("ComfortablePacking", &mut p.comfortable_packing),
        ("CrowdedPacking", &mut p.crowded_packing),
        ("SeverePacking", &mut p.severe_packing),
        ("SocialSearchRadius", &mut p.social_search_radius),
        ("PackingRadius", &mut p.packing_radius),
        ("PackingHeight", &mut p.packing_height),
        ("AdultEquivalent", &mut p.adult_equivalent),
        ("PersonalSpaceChangeRate", &mut p.personal_space_change_rate),
        ("DistressRadius", &mut p.distress_radius),
        ("RegroupSearchRadius", &mut p.regroup_search_radius),
        ("CalfThreatDistance", &mut p.calf_threat_distance),
        ("MotherShelterDistance", &mut p.mother_shelter_distance),
        ("FullnessDecayRate", &mut p.fullness_decay_rate),
        ("HydrationDecayRate", &mut p.hydration_decay_rate),
        ("TroughFullnessCeiling", &mut p.trough_fullness_ceiling),
        ("TroughFullnessPerCalorie", &mut p.trough_fullness_per_calorie),
        ("MinStandingWaterDepth", &mut p.min_standing_water_depth),
        ("MaxStandingWaterDepth", &mut p.max_standing_water_depth),
        ("StartingFullness", &mut p.starting_fullness),
        ("StartingHydration", &mut p.starting_hydration),
        ("StandUpDuration", &mut p.stand_up_duration),
        ("WakeUpDuration", &mut p.wake_up_duration),
        ("ConsumeSearchRadius", &mut p.consume_search_radius),
    ] {
        if let Some(x) = f(k) {
            *slot = x;
        }
    }
    for (k, slot) in [
        ("BarrelWaterPerDrink", &mut p.barrel_water_per_drink),
        ("ComfortableHerdSize", &mut p.comfortable_herd_size),
        ("CrowdedHerdSize", &mut p.crowded_herd_size),
    ] {
        if let Some(x) = i(k) {
            *slot = x;
        }
    }
    p.form = super::livestock_specials::sex_form(v.get("Form"));
    p.has_dung_item = has_item(v.get("DungItem"));
    p
}
