//! `GrowableEntity.CalculateQualities` and its parts: light, water, ground, temperature, overall,
//! water consumption. Leaves and the cached exposures: [`crate::exposure`].

use crate::cache::TimeCached;
use crate::curve::evaluate;
use crate::exposure::*;
use crate::genes::{HARDINESS, WATER_REQUIREMENT};
use crate::math::{clamp01, min, remap_value, w};
use crate::model::{Env, Farm, Leaf};
use crate::trace::{flag, none, traced, vec3};

/// port: GrowableEntity.CalculateQualities
#[rsf_port::track]
pub fn calculate_qualities(fm: &mut Farm, env: &mut dyn Env, id: u64, first_time: bool, force_light: bool, force_temp: bool) {
    let args = || vec![("firstTime", flag(first_time)), ("forceArtificialLightUpdates", flag(force_light)), ("forceArtificialTemperatureUpdates", flag(force_temp))];
    traced(fm, env, "GrowableEntity.CalculateQualities", Some(id), args, |fm, env| {
        if fm.g(id).dead {
            return;
        }
        if fm.g(id).god() {
            set_max_growing_conditions(fm, id);
            return;
        }
        let g = fm.gm(id);
        g.sun.get_or_insert(TimeCached::new(30.0, 5.0));
        g.art_light.get_or_insert(TimeCached::new(60.0, 5.0));
        g.art_temp.get_or_insert(TimeCached::new(60.0, 5.0));
        if force_temp && let Some(c) = g.art_temp.as_mut() {
            c.force_next_run = true;
        }
        calculate_light_quality(fm, env, id, force_light || first_time);
        calculate_water_quality(fm, env, id);
        calculate_water_consumption(fm, env, id);
        calculate_ground_quality(fm, env, id, first_time);
        calculate_temperature_quality(fm, env, id);
        calculate_overall_quality(fm, env, id);
    })
}

/// port: GrowableEntity.CalculateQualities_Water (the work queue's job)
#[rsf_port::track]
pub fn calculate_qualities_water(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    calculate_water_quality(fm, env, id);
    calculate_water_consumption(fm, env, id);
    calculate_overall_quality(fm, env, id);
}

/// port: GrowableEntity.SetMaxGrowingConditions
#[rsf_port::track]
pub fn set_max_growing_conditions(fm: &mut Farm, id: u64) {
    let g = fm.gm(id);
    g.light_quality = 1.0;
    g.water_quality = 1.0;
    g.ground_quality = 1.0;
    g.temperature_quality = 1.0;
    g.overall_quality = 1.0;
}

/// port: GrowableEntity.CalculateLightQuality
#[rsf_port::track]
pub fn calculate_light_quality(fm: &mut Farm, env: &mut dyn Env, id: u64, force: bool) {
    traced(fm, env, "GrowableEntity.CalculateLightQuality", Some(id), || vec![("forceArtificalUpdate", flag(force))], |fm, env| {
        let tod = clamp01(evaluate(&fm.props(id).time_of_day_happiness, fm.hour));
        if !fm.conv.plant_light_detection {
            fm.gm(id).light_quality = tod;
            return;
        }
        let mut lq = calculate_sun_exposure(fm, env, id, force) * tod;
        fm.gm(id).light_quality = lq;
        if lq <= 0.0 {
            lq = get_artificial_light_exposure(fm, env, id, force);
            fm.gm(id).light_quality = lq;
        }
        let optimal = fm.props(id).optimal_light_quality;
        fm.gm(id).light_quality = remap_value(lq, 0.0, optimal, 0.0, 1.0);
    })
}

/// port: GrowableEntity.CalculateSunExposure
#[rsf_port::track]
fn calculate_sun_exposure(fm: &mut Farm, env: &mut dyn Env, id: u64, force: bool) -> f32 {
    if fm.is_night {
        return 0.0;
    }
    if get_planter(fm, env, id).is_some()
        && let Some(p) = get_planter(fm, env, id)
    {
        return planter_sun_exposure(fm, env, p);
    }
    cached(fm, env, id, |fm, id| &mut fm.gm(id).sun, force, |fm, env| {
        traced(fm, env, "GrowableEntity.SunRaycast", Some(id), none, |fm, env| {
            let pos = up(fm.g(id).pos);
            sun_raycast_at(fm, env, id, pos)
        })
    })
}

/// port: GrowableEntity.GetArtificialLightExposure
#[rsf_port::track]
fn get_artificial_light_exposure(fm: &mut Farm, env: &mut dyn Env, id: u64, force: bool) -> f32 {
    if get_planter(fm, env, id).is_some()
        && let Some(p) = get_planter(fm, env, id)
    {
        return planter_artificial_light(fm, env, p);
    }
    cached(fm, env, id, |fm, id| &mut fm.gm(id).art_light, force, |fm, env| {
        traced(fm, env, "GrowableEntity.CalculateArtificialLightExposure", Some(id), none, |fm, env| {
            let pos = fm.g(id).pos;
            artificial_light_at(fm, env, id, pos)
        })
    })
}

/// port: GrowableEntity.CalculateWaterQuality
#[rsf_port::track]
pub fn calculate_water_quality(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableEntity.CalculateWaterQuality", Some(id), none, |fm, env| {
        let mut wq = if get_planter(fm, env, id).is_some()
            && let Some(p) = fm.g(id).planter
        {
            let frac = fm.p(p).saturation_fraction();
            let opt = fm.conv.optimal_planter_quality_saturation;
            if frac > opt { remap_value(frac, opt, 1.0, 1.0, 0.6) } else { remap_value(frac, 0.0, opt, 0.0, 1.0) }
        } else {
            let pos = fm.g(id).pos;
            let biome = traced(fm, env, "TerrainBiomeMap.GetBiomeMaxType", None, none, |_, env| env.leaf(Leaf::Biome, id, pos) as i32);
            match biome {
                8 => 0.1,
                1 | 2 | 4 => 0.3,
                _ => 0.0,
            }
        };
        wq = clamp01(wq);
        let optimal = fm.props(id).optimal_water_quality;
        fm.gm(id).water_quality = remap_value(wq, 0.0, optimal, 0.0, 1.0);
    })
}

/// port: GrowableEntity.CurrentTemperature
#[rsf_port::track]
fn current_temperature(fm: &mut Farm, env: &mut dyn Env, id: u64) -> f32 {
    if get_planter(fm, env, id).is_some()
        && let Some(p) = get_planter(fm, env, id)
    {
        return planter_plant_temperature(fm, env, p);
    }
    let pos = fm.g(id).pos;
    let climate = climate_temperature(fm, env, id, pos);
    let art = cached(fm, env, id, |fm, id| &mut fm.gm(id).art_temp, false, |fm, env| {
        traced(fm, env, "GrowableEntity.CalculateArtificialTemperature", Some(id), none, |fm, env| {
            let pos = fm.g(id).pos;
            artificial_temperature_at(fm, env, id, pos)
        })
    });
    climate + art
}

/// port: GrowableEntity.CalculateWaterConsumption
#[rsf_port::track]
pub fn calculate_water_consumption(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableEntity.CalculateWaterConsumption", Some(id), none, |fm, env| {
        let t = current_temperature(fm, env, id);
        let mult = evaluate(&fm.props(id).temperature_water_requirement_multiplier, t);
        let genes = (1.0 + f64::from(fm.g(id).genes.count(WATER_REQUIREMENT) as f32) * w(0.1)) as f32;
        let intake = fm.props(id).water_intake;
        fm.gm(id).water_consumption = (w(intake) * w(mult) * w(genes)) as f32;
    })
}

/// port: GrowableEntity.CalculateGroundQuality
#[rsf_port::track]
pub fn calculate_ground_quality(fm: &mut Farm, env: &mut dyn Env, id: u64, first_check: bool) {
    traced(fm, env, "GrowableEntity.CalculateGroundQuality", Some(id), || vec![("firstCheck", flag(first_check))], |fm, env| {
        if fm.g(id).under_water && !first_check {
            fm.gm(id).ground_quality = 0.0;
            return;
        }
        if first_check && !first_ground_check(fm, env, id) {
            fm.gm(id).ground_quality = 0.0;
            return;
        }
        let gq = if get_planter(fm, env, id).is_some() {
            0.6 + if fm.g(id).fertilized { 0.4 } else { 0.0 }
        } else {
            let g = fm.g(id);
            let hardiness = g.genes.count(HARDINESS) as f32 * 0.2;
            min(0.6, g.terrain_type_value + hardiness)
        };
        let optimal = fm.props(id).optimal_ground_quality;
        fm.gm(id).ground_quality = remap_value(gq, 0.0, optimal, 0.0, 1.0);
    })
}

/// `CalculateGroundQuality(firstCheck: true)`'s caches: `underWater`, else `terrainTypeValue`.
/// False when under water. A restored plant needs them too (`restore_ground_caches`).
fn first_ground_check(fm: &mut Farm, env: &mut dyn Env, id: u64) -> bool {
    let pos = fm.g(id).pos;
    if traced(fm, env, "WaterLevel.Test", None, none, |_, env| env.leaf(Leaf::UnderWater, id, pos) != 0.0) {
        fm.gm(id).under_water = true;
        return false;
    }
    fm.gm(id).under_water = false;
    let v = traced(fm, env, "GrowableEntity.GetGroundTypeValue", Some(id), || vec![("pos", vec3(pos))], |_, env| env.leaf(Leaf::GroundType, id, pos));
    fm.gm(id).terrain_type_value = v;
    true
}

/// A restored plant's `underWater`/`terrainTypeValue`, unsaved: vanilla's plant holds them from its
/// first check (ServerInit, or PostServerLoad on a restart), which a window replay's load skips.
pub fn restore_ground_caches(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    first_ground_check(fm, env, id);
}

/// port: GrowableEntity.CalculateTemperatureQuality
#[rsf_port::track]
pub fn calculate_temperature_quality(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableEntity.CalculateTemperatureQuality", Some(id), none, |fm, env| {
        let t = current_temperature(fm, env, id);
        let tq = clamp01(evaluate(&fm.props(id).temperature_happiness, t));
        let hardiness = fm.g(id).genes.count(HARDINESS) as f32 * 0.05;
        let tq = clamp01(tq + hardiness);
        let optimal = fm.props(id).optimal_temperature_quality;
        fm.gm(id).temperature_quality = remap_value(tq, 0.0, optimal, 0.0, 1.0);
    })
}

/// port: GrowableEntity.CalculateOverallQuality
#[rsf_port::track]
pub fn calculate_overall_quality(fm: &mut Farm, env: &mut dyn Env, id: u64) -> f32 {
    traced(fm, env, "GrowableEntity.CalculateOverallQuality", Some(id), none, |fm, _| {
        let g = fm.g(id);
        let q = if fm.conv.use_minimum_plant_condition {
            [g.light_quality, g.water_quality, g.ground_quality, g.temperature_quality].into_iter().fold(1.0, min)
        } else {
            (w(g.light_quality) * w(g.water_quality) * w(g.ground_quality) * w(g.temperature_quality)) as f32
        };
        fm.gm(id).overall_quality = q;
        q
    })
}
