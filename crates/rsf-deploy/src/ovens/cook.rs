//! The cook tick: `BaseOvenWorkQueue.RunJob` (whole 0.5 s steps), `Cook` (fuel), `IncreaseCookTime`
//! → `ItemModCookable.CycleCooking` (smelting, compost), `ConsumeFuel` (charcoal).

use serde_json::Value;

use super::items::move_to_container;
use super::slots::{can_run_with_no_fuel, cooking_temperature, find_burnable, get_temperature, smelting_speed};
use super::state::{oven_full, stop_cooking};
use super::{Kind, Oven, OvenEnv, OvenItem, UPDATE_RATE, VISUAL_UPDATE_RATE, flags, item_flags, traced};
use crate::env::traced_on;
use rsf_vectors::format::f32_val;

/// port: BaseOven.BaseOvenWorkQueue.RunJob — `lastCookUpdate` past 0.5 s cooks its whole steps
/// (the remainder kept); visual food every 0.05 s.
pub fn run_job(env: &mut dyn OvenEnv, o: &mut Oven) {
    traced_on(env, "BaseOven+BaseOvenWorkQueue.RunJob", None, &[("oven", Value::from(o.id))], |env| {
        let now = env.now();
        let since = now - o.last_cook;
        if since > UPDATE_RATE {
            let n = (since / UPDATE_RATE).floor();
            o.last_cook = now - (since - n * UPDATE_RATE);
            cook(env, o, UPDATE_RATE * n);
        }
        if o.def.visual_food && now - o.last_cook_visuals > VISUAL_UPDATE_RATE {
            o.last_cook_visuals = now;
            super::visual::cook_visuals(env, o);
        }
    })
}

/// port: BaseOven.Cook — paused does nothing; no fuel (and no running without) stops; inputs
/// flagged Cooking; `IncreaseCookTime(dt × smeltSpeed)`; the fuel burns `dt × temperature / 200`
/// and is lit; spent, `ConsumeFuel`.
pub fn cook(env: &mut dyn OvenEnv, o: &mut Oven, dt: f32) {
    let me = o.clone();
    traced(env, "BaseOven.Cook", &me, &[("deltaTime", f32_val(dt))], |env| {
        if o.has(flags::RESERVED8) {
            return;
        }
        let fuel = find_burnable(env, o);
        if fuel.is_none() && !can_run_with_no_fuel(env, o) {
            return stop_cooking(env, o);
        }
        let (lo, hi) = (o.def.input_index(), o.def.output_index());
        for i in 0..o.items.len() {
            let it = &mut o.items[i];
            if it.position >= lo && it.position < hi && it.set(item_flags::COOKING, true) {
                env.dirty(o);
            }
        }
        let speed = smelting_speed(env, o);
        increase_cook_time(env, o, dt * speed);
        env.fire_mod_cook(o, dt);
        if let Some(uid) = fuel {
            burn(env, o, uid, dt);
        }
        if env.stops_after_cook(o) {
            stop_cooking(env, o);
        }
    })
}

/// `Cook`'s fuel item: burns at the oven's temperature and is lit; spent, `ConsumeFuel`.
fn burn(env: &mut dyn OvenEnv, o: &mut Oven, uid: u64, dt: f32) {
    let t = cooking_temperature(env, o);
    let Some(i) = o.item(uid) else { return };
    let it = &mut o.items[i];
    it.fuel -= dt * (t / 200.0);
    let lit = it.set(item_flags::ON_FIRE, true);
    let spent = it.fuel <= 0.0;
    if lit {
        env.dirty(o);
    }
    if spent {
        consume_fuel(env, o, uid);
    }
}

/// port: BaseOven.IncreaseCookTime — `amount` shared between the Cooking items (removed ones
/// still listed included); each cycles.
pub fn increase_cook_time(env: &mut dyn OvenEnv, o: &mut Oven, amount: f32) {
    let me = o.clone();
    traced(env, "BaseOven.IncreaseCookTime", &me, &[("amount", f32_val(amount))], |env| {
        let cooking: Vec<u64> = o.items.iter().filter(|i| i.has(item_flags::COOKING)).map(|i| i.uid).collect();
        let delta = amount / cooking.len() as f32;
        for uid in cooking {
            cycle_cooking(env, o, uid, delta);
        }
    })
}

/// port: ItemModCookable.CycleCooking (via `Item.OnCycle`; compostable in a composter) — at the
/// item's temperature: `cookTimeLeft -= delta`; past zero, `1 + ⌊overflow / cookTime⌋` items cook
/// into `amountOfBecome` each (a fractional remainder rolled `Random.value`), onto a stack with
/// room or a new item (moved in twice, else dropped and `OvenFull`).
fn cycle_cooking(env: &mut dyn OvenEnv, o: &mut Oven, uid: u64, delta: f32) {
    let Some(i) = o.item(uid) else { return };
    let info = env.item_info(o.items[i].itemid);
    if !info.is_some_and(|d| d.cycles) {
        return;
    }
    let c = if o.def.kind == Kind::Composter { info.and_then(|d| d.compostable) } else { info.and_then(|d| d.cookable) };
    let Some(c) = c else { return };
    let temp = get_temperature(env, o, o.items[i].position);
    let it = &mut o.items[i];
    if !c.can_be_cooked_at(temp) || it.cook_time_left < 0.0 {
        if c.set_cooking_flag && it.set(item_flags::COOKING, false) {
            env.dirty(o);
        }
        return;
    }
    let mut dirty = c.set_cooking_flag && it.set(item_flags::COOKING, true);
    let before = (it.cook_time_left / 5.0).floor();
    it.cook_time_left -= delta;
    if it.cook_time_left > 0.0 {
        if (it.cook_time_left / 5.0).floor() != before {
            dirty = true;
        }
        if dirty {
            env.dirty(o);
        }
        return;
    }
    if dirty {
        env.dirty(o);
    }
    let it = &mut o.items[i];
    let over = -it.cook_time_left;
    let a = 1 + rsf_unity::mathf::floor_to_int(over / c.cook_time);
    it.cook_time_left = c.cook_time - over % c.cook_time;
    let a = a.min(it.amount);
    if it.amount > a {
        it.amount -= a;
        env.dirty(o);
    } else {
        remove(&mut o.items[i]);
    }
    let Some(become_id) = c.become_on_cooked else { return };
    let total = c.amount_of_become * a as f32;
    let mut n = rsf_unity::mathf::floor_to_int(total);
    if total != n as f32 && env.random_value() < total - n as f32 {
        n += 1;
    }
    if n == 0 {
        return;
    }
    if stack_onto(env, o, become_id, n) {
        return;
    }
    let item = env.create_item(become_id, n);
    let back = match move_to_container(env, o, item, -1, None) {
        Ok(()) => return,
        Err(item) => move_to_container(env, o, item, -1, None),
    };
    if let Err(item) = back {
        env.drop_item(o, item);
        oven_full(env, o);
    }
}

/// The first listed item of `itemid` with `amount + n < stackable` takes `n`.
fn stack_onto(env: &mut dyn OvenEnv, o: &mut Oven, itemid: i32, n: i32) -> bool {
    let stack = env.item_info(itemid).map_or(1, |d| d.stackable);
    let Some(s) = o.items.iter_mut().find(|s| s.itemid == itemid && s.amount + n < stack) else { return false };
    s.amount += n;
    env.dirty(o);
    true
}

/// port: Item.Remove — queued: amount 0, position -1, still listed until the engine's DoRemove.
pub fn remove(it: &mut OvenItem) {
    if it.removed {
        return;
    }
    it.removed = true;
    it.position = -1;
    it.amount = 0;
}

/// port: BaseOven.ConsumeFuel — the byproduct when `Random.Range(0, 1) > byproductChance` (onto a
/// stack with room, else a new item; none fits: `OvenFull`, dropped); the last unit removes the
/// fuel, else `fuel = fuelAmount` and one is used.
pub fn consume_fuel(env: &mut dyn OvenEnv, o: &mut Oven, uid: u64) {
    let Some(i) = o.item(uid) else { return };
    if env.on_fuel_consume(o, &o.items[i]) {
        return;
    }
    let me = o.clone();
    let args = [("fuel.position", Value::from(o.items[i].position))];
    traced(env, "BaseOven.ConsumeFuel", &me, &args, |env| {
        let Some(b) = env.item_info(o.items[i].itemid).and_then(|d| d.burnable) else { return };
        if o.def.allow_byproduct_creation
            && let Some(by) = b.byproduct_item
            && env.random_range(0.0, 1.0) > b.byproduct_chance
        {
            let n = b.byproduct_amount;
            if !stack_onto(env, o, by, n) {
                let item = env.create_item(by, n);
                if let Err(item) = move_to_container(env, o, item, -1, None) {
                    oven_full(env, o);
                    env.drop_item(o, item);
                }
            }
        }
        let Some(i) = o.item(uid) else { return };
        let it = &mut o.items[i];
        if it.amount <= 1 {
            return remove(it);
        }
        it.fuel = b.fuel_amount;
        it.amount -= 1;
        env.dirty(o);
    })
}
