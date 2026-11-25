//! On/off: `StartCooking`, `StopCooking`, `UpdateIsCooking`, `UpdateAutoState`, `OvenFull` and
//! ElectricOven's `PauseCooking`.

use super::slots::{can_run_with_no_fuel, cooking_temperature, find_burnable, has_input_items};
use super::{Kind, Oven, OvenEnv, Update, flags, item_flags, set_flags, traced};

/// port: BaseOven.StartCooking — with fuel (or able to run without): the container at the cooking
/// temperature, into the cook queue (both `TimeSince`s 0), `On` (SendNetworkUpdate), an open
/// flame into NpcFireManager, `UpdateIsCooking`.
pub fn start_cooking(env: &mut dyn OvenEnv, o: &mut Oven) {
    let me = o.clone();
    traced(env, "BaseOven.StartCooking", &me, &[], |env| {
        if find_burnable(env, o).is_none() && !can_run_with_no_fuel(env, o) {
            return;
        }
        o.temperature = cooking_temperature(env, o);
        o.queued = true;
        let now = env.now();
        o.last_cook = now;
        o.last_cook_visuals = now;
        set_flags(env, o, &[(flags::ON, true)], Some(Update::Full));
        if o.def.has_open_flame {
            env.npc_fire(o, true);
        }
        update_is_cooking(env, o);
    })
}

/// port: BaseOven.StopCooking — 15° again, every item's OnFire (else Cooking) cleared, out of the
/// queue, `On` / `Reserved10` off (SendNetworkUpdate_Flags), an open flame out of NpcFireManager.
pub fn stop_cooking(env: &mut dyn OvenEnv, o: &mut Oven) {
    let me = o.clone();
    traced(env, "BaseOven.StopCooking", &me, &[], |env| {
        o.temperature = 15.0;
        for i in 0..o.items.len() {
            let it = &mut o.items[i];
            let changed = if it.has(item_flags::ON_FIRE) { it.set(item_flags::ON_FIRE, false) } else { it.set(item_flags::COOKING, false) };
            if changed {
                env.dirty(o);
            }
        }
        o.queued = false;
        set_flags(env, o, &[(flags::ON, false), (flags::RESERVED10, false)], Some(Update::Flags));
        if o.def.has_open_flame {
            env.npc_fire(o, false);
        }
    })
}

/// port: BaseOven.UpdateIsCooking — `Reserved10` = on with input items (SetFlagLocal), then
/// `SendNetworkUpdate_Flags` every time.
pub fn update_is_cooking(env: &mut dyn OvenEnv, o: &mut Oven) {
    let me = o.clone();
    traced(env, "BaseOven.UpdateIsCooking", &me, &[], |env| {
        let on = o.is_on() && has_input_items(env, o);
        set_flags(env, o, &[(flags::RESERVED10, on)], None);
        env.send_flags(o);
    })
}

/// port: BaseOven.UpdateAutoState — input items start it, none stop it (+ SendNetworkUpdate).
pub fn update_auto_state(env: &mut dyn OvenEnv, o: &mut Oven) {
    let me = o.clone();
    traced(env, "BaseOven.UpdateAutoState", &me, &[], |env| {
        let has = has_input_items(env, o);
        if has && !o.is_on() {
            start_cooking(env, o);
        } else if !has && o.is_on() {
            stop_cooking(env, o);
            env.send_update(o);
        }
    })
}

/// port: BaseOven.OvenFull (StopCooking) + ElectricOven's (`Invoke(PauseCooking, 0)`).
pub fn oven_full(env: &mut dyn OvenEnv, o: &mut Oven) {
    let me = o.clone();
    if o.def.kind == Kind::Electric {
        return traced(env, "ElectricOven.OvenFull", &me, &[], |env| env.invoke(o, "PauseCooking", 0.0));
    }
    traced(env, "BaseOven.OvenFull", &me, &[], |env| stop_cooking(env, o))
}

/// port: ElectricOven.PauseCooking — 15°, OnFire and Cooking cleared, `Reserved8` (paused) on.
pub fn pause_cooking(env: &mut dyn OvenEnv, o: &mut Oven) {
    let me = o.clone();
    traced(env, "ElectricOven.PauseCooking", &me, &[], |env| {
        o.temperature = 15.0;
        for i in 0..o.items.len() {
            let it = &mut o.items[i];
            let a = it.set(item_flags::ON_FIRE, false);
            let b = it.set(item_flags::COOKING, false);
            if a || b {
                env.dirty(o);
            }
        }
        set_flags(env, o, &[(flags::RESERVED8, true)], Some(Update::Full));
    })
}
