//! `GrowableEntity.RunUpdate` (the tick) and the state machine: age, health and yield, stages,
//! seasons, water use, crossbreeding, death.

use crate::genes::{GROWTH_SPEED, YIELD};
use crate::math::{ceil_to_int, max, min, w};
use crate::model::{Effect, Env, Farm};
use crate::props::{CROSSBREED, DYING};
use crate::exposure::{get_planter, parent_planter};
use crate::quality::{calculate_overall_quality, calculate_qualities};
use crate::trace::{flag, int, none, traced};

/// port: GrowableEntity.RunUpdate (InvokeRandomized every `planttick` s)
#[rsf_port::track]
pub fn run_update(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableEntity.RunUpdate", Some(id), none, |fm, env| {
        if fm.g(id).dead {
            return;
        }
        calculate_qualities(fm, env, id, false, false, false);
        let overall = calculate_overall_quality(fm, env, id);
        let increase = update_age(fm, env, id, overall);
        update_health_and_yield(fm, env, id, overall, increase);
        if fm.g(id).health <= 0.0 {
            tell_planter(fm, env, id);
            die(fm, env, id);
        } else {
            update_state(fm, env, id);
            consume_water(fm, env, id);
            fm.effects.push(Effect::Dirty(id));
        }
    })
}

/// port: GrowableEntity.UpdateAge
#[rsf_port::track]
pub fn update_age(fm: &mut Farm, env: &mut dyn Env, id: u64, overall: f32) -> f32 {
    traced(fm, env, "GrowableEntity.UpdateAge", Some(id), || vec![("overallQuality", crate::trace::float(overall))], |fm, _| {
        let dt = fm.grow_dt();
        fm.gm(id).age += dt;
        let rate = if fm.stage(id).ignore_conditions { 1.0 } else { max(overall, 0.0) * growth_bonus(fm, id, overall) };
        let inc = dt * rate;
        fm.gm(id).stage_age += inc;
        inc
    })
}

/// port: GrowableEntity.GetGrowthBonus
#[rsf_port::track]
fn growth_bonus(fm: &Farm, id: u64, overall: f32) -> f32 {
    let bonus = (1.0 + f64::from(fm.g(id).genes.count(GROWTH_SPEED) as f32) * w(0.25)) as f32;
    if overall <= 0.0 { 1.0 } else { bonus }
}

/// port: GrowableEntity.UpdateHealthAndYield
#[rsf_port::track]
pub fn update_health_and_yield(fm: &mut Farm, env: &mut dyn Env, id: u64, overall: f32, increase: f32) {
    let args = || vec![("overallQuality", crate::trace::float(overall)), ("actualStageAgeIncrease", crate::trace::float(increase))];
    traced(fm, env, "GrowableEntity.UpdateHealthAndYield", Some(id), args, |fm, env| {
        if get_planter(fm, env, id).is_none() && fm.draws().range("GrowableEntity.UpdateHealthAndYield", 0.0, 1.0) <= fm.conv.non_planter_death_chance_per_tick {
            fm.gm(id).health = 0.0;
            return;
        }
        if overall <= 0.0 {
            apply_death_rate(fm, id);
        }
        let dt = fm.grow_dt();
        let stage = fm.stage(id);
        let g = fm.gm(id);
        g.set_health((w(g.health) + w(overall) * w(stage.health) * w(dt)) as f32);
        if g.yield_pool > 0.0 {
            let per_tick = (w(stage.yield_) / w(stage.life_length_seconds() / dt)) as f32;
            let gained = min(g.yield_pool, (w(per_tick) * (w(increase) / w(dt))) as f32);
            g.yield_pool -= per_tick;
            let bonus = (1.0 + f64::from(g.genes.count(YIELD) as f32) * w(0.25)) as f32;
            g.yield_ = (w(g.yield_) + w(gained) * 1.0 * w(bonus)) as f32;
        }
    })
}

/// port: GrowableEntity.ApplyDeathRate
#[rsf_port::track]
fn apply_death_rate(fm: &mut Farm, id: u64) {
    let g = fm.gm(id);
    let mut rate = 0.0f32;
    for q in [g.water_quality, g.light_quality, g.ground_quality, g.temperature_quality] {
        if q <= 0.0 {
            rate += 0.1;
        }
    }
    g.set_health(g.health - rate);
}

/// port: GrowableEntity.UpdateState
#[rsf_port::track]
pub fn update_state(fm: &mut Farm, env: &mut dyn Env, id: u64) -> i32 {
    traced(fm, env, "GrowableEntity.UpdateState", Some(id), none, |fm, env| {
        let stage = fm.stage(id);
        let state = fm.g(id).state;
        if fm.g(id).stage_age <= stage.life_length_seconds() {
            return state;
        }
        if state == DYING {
            tell_planter(fm, env, id);
            die(fm, env, id);
            return DYING;
        }
        if stage.next_state <= state {
            fm.gm(id).seasons += 1;
        }
        if fm.g(id).seasons >= fm.props(id).max_seasons {
            change_state(fm, env, id, DYING, true, false);
        } else {
            change_state(fm, env, id, stage.next_state, true, false);
        }
        fm.g(id).state
    })
}

/// port: GrowableEntity.ChangeState
#[rsf_port::track]
pub fn change_state(fm: &mut Farm, env: &mut dyn Env, id: u64, state: i32, reset_age: bool, loading: bool) {
    let args = || vec![("state", int(state)), ("resetAge", flag(reset_age)), ("loading", flag(loading))];
    traced(fm, env, "GrowableEntity.ChangeState", Some(id), args, |fm, env| {
        if fm.g(id).state == state {
            return;
        }
        fm.gm(id).state = state;
        if !loading {
            let stage = fm.stage(id);
            if stage.resources > 0.0 {
                fm.gm(id).yield_pool = stage.yield_;
            }
            if state == CROSSBREED {
                if let Some(path) = fm.props(id).cross_breed_effect.clone() {
                    let pos = fm.g(id).pos;
                    fm.effects.push(Effect::Fx { path, pos });
                }
                cross_breed(fm, env, id);
            }
            fm.effects.push(Effect::Dirty(id));
        }
        if reset_age {
            fm.gm(id).stage_age = 0.0;
        }
    })
}

/// port: GrowableEntity.ConsumeWater
#[rsf_port::track]
pub fn consume_water(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableEntity.ConsumeWater", Some(id), none, |fm, env| {
        if fm.g(id).state == DYING || get_planter(fm, env, id).is_none() {
            return;
        }
        let Some(p) = fm.g(id).planter else { return };
        let amount = ceil_to_int(min(fm.p(p).soil_saturation as f32, fm.g(id).water_consumption));
        if amount as f32 > 0.0 {
            crate::planter::consume_water(fm, env, p, amount, Some(id));
        }
    })
}

/// port: GrowableEntity.Fertilize
#[rsf_port::track]
pub fn fertilize(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableEntity.Fertilize", Some(id), none, |fm, env| {
        if fm.g(id).fertilized {
            return;
        }
        fm.gm(id).fertilized = true;
        calculate_qualities(fm, env, id, false, false, false);
        fm.effects.push(Effect::Dirty(id));
    })
}

/// port: GrowableEntity.ResetSeason
#[rsf_port::track]
pub fn reset_season(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableEntity.ResetSeason", Some(id), none, |fm, _| {
        let g = fm.gm(id);
        g.yield_ = 0.0;
        g.yield_pool = 0.0;
    })
}

/// port: GrowableEntity.TellPlanter — `PlanterBox.OnPlantRemoved` is empty.
#[rsf_port::track]
pub fn tell_planter(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    if let Some(p) = parent_planter(fm, id) {
        traced(fm, env, "PlanterBox.OnPlantRemoved", Some(p), || vec![("entity", serde_json::Value::from(id)), ("byPlayer", serde_json::Value::Null)], |_, _| ());
    }
}

/// port: BaseCombatEntity.Die + OnDied's `Kill(Gib)`: dead, destroyed, unparented
/// (`SetParent(null)`: RemoveChild, then OnParentChanging), net freed.
#[rsf_port::track]
pub fn die(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    if fm.g(id).dead {
        return;
    }
    let g = fm.gm(id);
    g.health = 0.0;
    g.dead = true;
    g.destroyed = true;
    if let Some(p) = g.parent {
        if let Some(pl) = fm.planters.get_mut(&p) {
            pl.children.retain(|c| *c != id);
        }
        crate::lifecycle::on_parent_changing(fm, env, id, None);
    }
    fm.gm(id).freed = true;
    fm.queue.retain(|q| *q != id);
    fm.effects.push(Effect::Die(id));
}

/// port: GrowableGenetics.CrossBreed — each slot takes the neighbours' dominant gene when its
/// summed crossbreeding weight beats this gene's own.
#[rsf_port::track]
pub fn cross_breed(fm: &mut Farm, env: &mut dyn Env, id: u64) {
    traced(fm, env, "GrowableGenetics.CrossBreed", None, || vec![("growable", serde_json::Value::from(id))], |fm, env| {
        if get_planter(fm, env, id).is_none() {
            return;
        }
        let Some(p) = get_planter(fm, env, id) else { return };
        let me = fm.g(id).pos;
        let neighbours: Vec<u64> = fm.p(p).children.clone().into_iter().filter(|c| fm.growables.get(c).is_some_and(|n| distance(n.pos, me) <= 1.5)).collect();
        let mut changed = false;
        for slot in 0..crate::genes::SLOTS {
            let (weight, ty) = dominant(fm, env, id, p, &neighbours, slot);
            let own = fm.g(id).genes.0[slot].ty;
            let threshold = fm.props(id).genes.map_or(0.0, |g| g[own as usize].cross_breeding);
            if weight > threshold {
                changed = true;
                fm.gm(id).genes.0[slot].set(ty, false);
            }
        }
        if changed {
            fm.effects.push(Effect::Dirty(id));
        }
    })
}

/// port: GrowableGenetics.GetDominantGeneWeighting — `dominant` is a static whose type outlives a
/// call, but it is read only when its weight (reset to 0) beat the gene's: then this call set it.
#[rsf_port::track]
fn dominant(fm: &mut Farm, env: &mut dyn Env, id: u64, p: u64, neighbours: &[u64], slot: usize) -> (f32, i32) {
    if get_planter(fm, env, id).is_none() {
        return (-1.0, crate::genes::EMPTY);
    }
    let mut weights = [0f32; 5];
    let mut best = (0.0f32, crate::genes::EMPTY);
    for &n in neighbours {
        if get_planter(fm, env, n) != Some(p) || n == id || fm.g(n).prefab != fm.g(id).prefab || fm.g(n).dead {
            continue;
        }
        let ty = fm.g(n).genes.0[slot].ty;
        let cw = fm.props(n).genes.map_or(0.0, |g| g[ty as usize].cross_breeding);
        weights[ty as usize] += cw;
        if weights[ty as usize] > best.0 {
            best = (weights[ty as usize], ty);
        }
    }
    best
}

/// `Vector3.Distance`: sqrt of the f32 squared sum (Unity's managed math, wide).
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (x, y, z) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    (w(x) * w(x) + w(y) * w(y) + w(z) * w(z)).sqrt() as f32
}
