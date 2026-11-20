//! The engine leaves farming asks (traced under vanilla's names), the time-cached reads over them,
//! `GetPlanter`, and the planter's cached sun, light and temperature.

use crate::cache::TimeCached;
use crate::model::{Env, Farm, Leaf};
use crate::trace::{none, traced, vec3};

type Slot = fn(&mut Farm, u64) -> &mut Option<TimeCached>;

/// A `TimeCachedValue.Get` on an entity's cache; `update` runs only on a refresh, after the draw.
/// An unset cache (`?.Get() ?? 0f`) is 0.
pub fn cached(fm: &mut Farm, env: &mut dyn Env, id: u64, slot: Slot, force: bool, update: impl FnOnce(&mut Farm, &mut dyn Env) -> f32) -> f32 {
    let now = fm.time;
    let Some(mut c) = *slot(fm, id) else { return 0.0 };
    if !c.due(now, force) {
        return c.cached;
    }
    if let Some(s) = fm.seeker.as_deref_mut() {
        s.seek_unkeyed(&mut fm.rng);
    }
    c.begin_refresh(now, &mut fm.rng);
    *slot(fm, id) = Some(c);
    let v = update(fm, env);
    if let Some(c) = slot(fm, id).as_mut() {
        c.cached = v;
    }
    v
}

pub fn up(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[1] + 1.0, p[2]]
}

/// port: GrowableEntity.SunRaycast() — from a metre above the plant.
pub fn sun_raycast(fm: &mut Farm, env: &mut dyn Env, id: u64) -> f32 {
    traced(fm, env, "GrowableEntity.SunRaycast", Some(id), none, |fm, env| {
        let pos = up(fm.g(id).pos);
        sun_raycast_at(fm, env, id, pos)
    })
}

/// port: GrowableEntity.SunRaycast(Vector3) — `ent` = the asking entity (the leaf's context).
pub fn sun_raycast_at(fm: &mut Farm, env: &mut dyn Env, ent: u64, check: [f32; 3]) -> f32 {
    traced(fm, env, "GrowableEntity.SunRaycast", None, || vec![("checkPosition", vec3(check))], |_, env| env.leaf(Leaf::SunRaycast, ent, check))
}

/// port: GrowableEntity.CalculateArtificialLightExposure(Transform)
pub fn artificial_light_at(fm: &mut Farm, env: &mut dyn Env, ent: u64, pos: [f32; 3]) -> f32 {
    traced(fm, env, "GrowableEntity.CalculateArtificialLightExposure", None, none, |_, env| env.leaf(Leaf::ArtificialLight, ent, pos))
}

/// port: GrowableEntity.CalculateArtificialTemperature(Transform)
pub fn artificial_temperature_at(fm: &mut Farm, env: &mut dyn Env, ent: u64, pos: [f32; 3]) -> f32 {
    traced(fm, env, "GrowableEntity.CalculateArtificialTemperature", None, none, |_, env| env.leaf(Leaf::ArtificialTemperature, ent, pos))
}

/// port: Climate.GetTemperature
pub fn climate_temperature(fm: &mut Farm, env: &mut dyn Env, ent: u64, pos: [f32; 3]) -> f32 {
    traced(fm, env, "Climate.GetTemperature", None, || vec![("position", vec3(pos))], |_, env| env.leaf(Leaf::Temperature, ent, pos))
}

/// The parent as a PlanterBox (`GetParentEntity() as PlanterBox`): a planter still in the farm,
/// even mid-kill (`IsDestroyed`, net not yet freed).
pub fn parent_planter(fm: &Farm, id: u64) -> Option<u64> {
    fm.g(id).parent.filter(|p| fm.planters.contains_key(p))
}

/// port: GrowableEntity.GetPlanter — `planter` caches the parent as a PlanterBox. Entities are
/// pooled, never Unity-null, so a set cache sticks; one the host dropped reads as null.
pub fn get_planter(fm: &mut Farm, env: &mut dyn Env, id: u64) -> Option<u64> {
    traced(fm, env, "GrowableEntity.GetPlanter", Some(id), none, |fm, _| {
        if fm.g(id).planter.is_none_or(|p| !fm.planters.contains_key(&p)) {
            fm.gm(id).planter = parent_planter(fm, id);
        }
        fm.g(id).planter
    })
}

/// port: PlanterBox.GetSunExposure
pub fn planter_sun_exposure(fm: &mut Farm, env: &mut dyn Env, p: u64) -> f32 {
    traced(fm, env, "PlanterBox.GetSunExposure", Some(p), none, |fm, env| {
        cached(fm, env, p, |fm, p| &mut fm.pm(p).sun, false, |fm, env| {
            let pos = up(fm.p(p).pos);
            sun_raycast_at(fm, env, p, pos)
        })
    })
}

/// port: PlanterBox.GetArtificialLightExposure
pub fn planter_artificial_light(fm: &mut Farm, env: &mut dyn Env, p: u64) -> f32 {
    traced(fm, env, "PlanterBox.GetArtificialLightExposure", Some(p), none, |fm, env| {
        cached(fm, env, p, |fm, p| &mut fm.pm(p).art_light, false, |fm, env| {
            let pos = fm.p(p).pos;
            artificial_light_at(fm, env, p, pos)
        })
    })
}

/// port: PlanterBox.GetPlantTemperature — `CalculatePlantTemperature` = Max(climate, 15).
pub fn planter_plant_temperature(fm: &mut Farm, env: &mut dyn Env, p: u64) -> f32 {
    traced(fm, env, "PlanterBox.GetPlantTemperature", Some(p), none, |fm, env| {
        let base = cached(fm, env, p, |fm, p| &mut fm.pm(p).plant_temp, false, |fm, env| {
            let pos = fm.p(p).pos;
            crate::math::max(climate_temperature(fm, env, p, pos), 15.0)
        });
        let art = cached(fm, env, p, |fm, p| &mut fm.pm(p).plant_art_temp, false, |fm, env| {
            let pos = fm.p(p).pos;
            artificial_temperature_at(fm, env, p, pos)
        });
        base + art
    })
}
