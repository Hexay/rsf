//! `PlanterBox`: soil water (consumption, splashes, rain), fertilizer, the time caches, and the
//! growables' water-quality work queue.

use crate::cache::TimeCached;
use crate::growth::fertilize;
use crate::math::{round_to_int, w};
use crate::model::{Effect, Env, Farm, Leaf};
use crate::quality::calculate_qualities_water;
use crate::trace::{int, none, traced};

/// port: PlanterBox.SetupTimeCaches (PlanterBoxStatic: none) — the rain invoke is the host's
/// (`InvokeRandomized(CalculateRainFactor, 20, 30, 15)`).
#[rsf_port::track]
pub fn setup_time_caches(fm: &mut Farm, p: u64) {
    let now = fm.time;
    let pl = fm.pm(p);
    if pl.is_static {
        return;
    }
    pl.sun = Some(TimeCached::new(30.0, 5.0));
    pl.art_light = Some(TimeCached::new(60.0, 5.0));
    pl.plant_temp = Some(TimeCached::new(20.0, 5.0));
    pl.plant_art_temp = Some(TimeCached::new(60.0, 5.0));
    pl.last_rain_check = now;
}

/// port: PlanterBox.ConsumeWater
#[rsf_port::track]
pub fn consume_water(fm: &mut Farm, env: &mut dyn Env, p: u64, amount: i32, ignore: Option<u64>) -> i32 {
    let args = || vec![("amount", int(amount)), ("ignoreEntity", ignore.map_or(serde_json::Value::Null, serde_json::Value::from))];
    traced(fm, env, "PlanterBox.ConsumeWater", Some(p), args, |fm, env| {
        let used = amount.min(fm.p(p).soil_saturation);
        fm.pm(p).soil_saturation -= used;
        refresh_growables(fm, env, p, ignore);
        fm.effects.push(Effect::Dirty(p));
        used
    })
}

/// port: PlanterBox.RefreshGrowables (PlanterBoxStatic: nothing) — queues each other growable.
#[rsf_port::track]
pub fn refresh_growables(fm: &mut Farm, env: &mut dyn Env, p: u64, ignore: Option<u64>) {
    let args = || vec![("ignoreEntity", ignore.map_or(serde_json::Value::Null, serde_json::Value::from))];
    traced(fm, env, "PlanterBox.RefreshGrowables", Some(p), args, |fm, _| {
        if fm.p(p).is_static {
            return;
        }
        for c in fm.p(p).children.clone() {
            if Some(c) != ignore && fm.growables.get(&c).is_some_and(|g| !g.freed) {
                queue_add(fm, c);
            }
        }
    })
}

/// port: PlanterBox.ForceLightUpdate
#[rsf_port::track]
pub fn force_light_update(fm: &mut Farm, p: u64) {
    let pl = fm.pm(p);
    for c in [&mut pl.sun, &mut pl.art_light].into_iter().flatten() {
        c.force_next_run = true;
    }
}

/// port: CeilingLight.RefreshGrowables — past its `Vis.Entities` (`found`, the host's): each
/// planter once re-samples its light, each growable recalculates with a forced artificial light
/// and sends an update.
#[rsf_port::track]
pub fn ceiling_light_refresh(fm: &mut Farm, env: &mut dyn Env, found: &[u64]) {
    let mut planters = Vec::new();
    for &id in found {
        if !fm.growables.contains_key(&id) {
            continue;
        }
        if let Some(p) = crate::exposure::get_planter(fm, env, id)
            && !planters.contains(&p)
        {
            planters.push(p);
            force_light_update(fm, p);
        }
        crate::quality::calculate_qualities(fm, env, id, false, true, false);
        fm.effects.push(Effect::Dirty(id));
    }
}

/// `ObjectWorkQueue.Add`: once per entity until it runs.
pub fn queue_add(fm: &mut Farm, id: u64) {
    if !fm.queue.contains(&id) {
        fm.queue.push_back(id);
    }
}

/// port: GrowableEntity+GrowableEntityUpdateQueue.RunJob — drained whole each frame (budget
/// `growable.framebudgetms`; the deterministic mode drains it).
#[rsf_port::track]
pub fn run_queue(fm: &mut Farm, env: &mut dyn Env) {
    while let Some(id) = fm.queue.pop_front() {
        run_job(fm, env, id);
    }
}

/// port: GrowableEntity+GrowableEntityUpdateQueue.RunJob
#[rsf_port::track]
pub fn run_job(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableEntity+GrowableEntityUpdateQueue.RunJob", None, || vec![("entity", serde_json::Value::from(id))], |fm, env| {
        if fm.growables.get(&id).is_some_and(|g| !g.freed) {
            calculate_qualities_water(fm, env, id);
        }
    })
}

/// port: PlanterBox.FertilizeGrowables
#[rsf_port::track]
pub fn fertilize_growables(fm: &mut Farm, env: &mut dyn Env, p: u64) {
    traced(fm, env, "PlanterBox.FertilizeGrowables", Some(p), none, |fm, env| {
        let mut left = fm.p(p).fertilizer.iter().map(|f| f.1).sum::<i32>();
        if left <= 0 {
            return;
        }
        for c in fm.p(p).children.clone() {
            let Some(g) = fm.growables.get(&c).filter(|g| !g.freed) else { continue };
            if !g.fertilized && consume_fertilizer(fm, p) {
                fertilize(fm, env, c);
                left -= 1;
                if left == 0 {
                    break;
                }
            }
        }
    })
}

/// port: PlanterBox.ConsumeFertilizer — one from the first fertilizer slot.
#[rsf_port::track]
fn consume_fertilizer(fm: &mut Farm, p: u64) -> bool {
    let pl = fm.pm(p);
    let Some(f) = pl.fertilizer.iter_mut().find(|f| f.1 > 0) else { return false };
    f.1 -= 1;
    let slot = f.0;
    pl.fertilizer.retain(|f| f.1 > 0);
    fm.effects.push(Effect::UseFertilizer { planter: p, slot });
    true
}

/// port: PlanterBox.CalculateRainFactor
#[rsf_port::track]
pub fn calculate_rain_factor(fm: &mut Farm, env: &mut dyn Env, p: u64) {
    traced(fm, env, "PlanterBox.CalculateRainFactor", Some(p), none, |fm, env| {
        let pos = fm.p(p).pos;
        let rain = traced(fm, env, "Climate.GetRain", None, none, |_, env| env.leaf(Leaf::Rain, p, pos));
        if rain > 0.0 && traced(fm, env, "WaterCatcher.TestIsOutside", None, none, |_, env| env.leaf(Leaf::Outside, p, pos) != 0.0) {
            let since = fm.time - fm.p(p).last_rain_check;
            let add = round_to_int((w(4.0) * w(rain) * w(since)) as f32);
            let pl = fm.pm(p);
            pl.soil_saturation = (pl.soil_saturation + add).clamp(0, pl.soil_saturation_max);
            refresh_growables(fm, env, p, None);
            fm.effects.push(Effect::Dirty(p));
        }
        fm.pm(p).last_rain_check = fm.time;
    })
}

/// What a splash carries (`WaterTypes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Water {
    Fresh,
    Salt,
    Radioactive,
}

/// port: PlanterBox.WantsSplash
#[rsf_port::track]
pub fn wants_splash(fm: &Farm, p: u64, water: Water) -> bool {
    let pl = fm.p(p);
    !pl.destroyed && (water != Water::Fresh || pl.soil_saturation < pl.soil_saturation_max)
}

/// port: PlanterBox.DoSplash — returns the amount taken.
#[rsf_port::track]
pub fn do_splash(fm: &mut Farm, env: &mut dyn Env, p: u64, water: Water, amount: i32) -> i32 {
    let taken = match water {
        Water::Salt => {
            fm.pm(p).soil_saturation = 0;
            refresh_growables(fm, env, p, None);
            amount
        }
        Water::Radioactive => {
            fm.pm(p).soil_saturation = 0;
            kill_all_plants(fm, env, p);
            amount
        }
        Water::Fresh => {
            let pl = fm.pm(p);
            let n = (pl.soil_saturation_max - pl.soil_saturation).min(amount);
            pl.soil_saturation += n;
            refresh_growables(fm, env, p, None);
            n
        }
    };
    if fm.time - fm.p(p).last_splash_network_update > 60.0 {
        fm.effects.push(Effect::Dirty(p));
        fm.pm(p).last_splash_network_update = fm.time;
    }
    taken
}

/// port: PlanterBox.KillAllPlants — `ForceRemove` from the last child down.
#[rsf_port::track]
fn kill_all_plants(fm: &mut Farm, env: &mut dyn Env, p: u64) {
    for c in fm.p(p).children.clone().into_iter().rev() {
        if fm.growables.contains_key(&c) {
            crate::harvest::force_remove(fm, env, c);
        }
    }
}
