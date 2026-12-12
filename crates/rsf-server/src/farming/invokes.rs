//! The farm's repeating invokes, `GrowableEntity.RunUpdate` and `PlanterBox.CalculateRainFactor`:
//! under lockstep on vanilla's `InvokeHandler` (`entity::invoke_handler`: its due grid and keyed
//! jitter draws), else ours' timers, each run drawing its jitter and rescheduling itself.

use bevy_ecs::prelude::*;

use super::{FarmConvars, Growable, net_id, pins, with_farm};
use crate::deployable::{Timer as DeployTimer, farm::Timer};
use crate::entity::invoke::{Invoke, cancel, due_at, schedule};
use crate::entity::invoke_handler::{self, InvokeHandler};

const RUN_UPDATE: &str = "GrowableEntity.RunUpdate";
const RAIN_FACTOR: &str = "PlanterBox.CalculateRainFactor";

fn planttick(world: &World) -> f32 {
    world.get_resource::<FarmConvars>().map_or(60.0, |c| c.0.planttick)
}

fn invoke_randomized(world: &mut World, e: Entity, method: &'static str, t: Timer, initial: f32, repeat: f32, random: f32) {
    if world.contains_resource::<InvokeHandler>() {
        invoke_handler::invoke_randomized(world, e, method, initial, repeat, random);
    } else {
        schedule(world, e, Invoke::Deployable(DeployTimer::Farm(t)), initial);
    }
}

/// port: GrowableEntity.SetGrowing — `InvokeRandomized(RunUpdate, planttick, planttick,
/// planttick × 0.1)` unless already invoking; `false` cancels it.
#[crate::probe::hit]
pub fn set_growing(world: &mut World, e: Entity, state: bool) {
    let kind = Invoke::Deployable(DeployTimer::Farm(Timer::RunUpdate));
    let lockstep = world.contains_resource::<InvokeHandler>();
    if !state {
        if lockstep {
            invoke_handler::cancel_invoke(world, e, RUN_UPDATE);
        } else {
            cancel(world, e, kind);
        }
        return;
    }
    let invoking = if lockstep { invoke_handler::is_invoking(world, e, RUN_UPDATE) } else { due_at(world, e, kind).is_some() };
    if !invoking {
        let tick = planttick(world);
        invoke_randomized(world, e, RUN_UPDATE, Timer::RunUpdate, tick, tick, tick * 0.1);
    }
}

/// `PlanterBox.ServerInit`'s `InvokeRandomized(CalculateRainFactor, 20, 30, 15)`.
pub fn start_rain_factor(world: &mut World, e: Entity) {
    invoke_randomized(world, e, RAIN_FACTOR, Timer::RainFactor, 20.0, 30.0, 15.0);
}

/// Lockstep's handler running `method` on `e`; false when it isn't the farm's.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    let Some(id) = net_id(world, e) else { return matches!(method, RUN_UPDATE | RAIN_FACTOR) };
    match method {
        RUN_UPDATE => {
            with_farm(world, |fm, env| {
                if fm.growables.contains_key(&id) {
                    rsf_farm::growth::run_update(fm, env, id);
                }
            });
        }
        RAIN_FACTOR => {
            with_farm(world, |fm, env| rsf_farm::planter::calculate_rain_factor(fm, env, id));
        }
        _ => return false,
    }
    true
}

/// port: GrowableEntity.RunUpdate on ours' timer — the repeat's jitter is drawn first, as
/// InvokeHandler draws it.
#[crate::probe::hit]
pub fn run_update(world: &mut World, e: Entity) {
    let Some(id) = net_id(world, e) else { return };
    let tick = planttick(world);
    let next = with_farm(world, |fm, env| {
        if !fm.growables.contains_key(&id) {
            return None;
        }
        // TODO(exact): in a window the farm Random is unseeded relative to vanilla's, so a run past the plant_ticks recording lands by chance; det scenarios decide it
        let jitter = fm.rng.range(-tick * 0.1, tick * 0.1);
        rsf_farm::growth::run_update(fm, env, id);
        Some(tick + jitter)
    });
    if let Some(Some(next)) = next
        && world.get_entity(e).is_ok()
        && world.get::<Growable>(e).is_some()
    {
        let next = pins::next_delay(world, id, next);
        schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::RunUpdate)), next);
    }
}

/// port: PlanterBox.CalculateRainFactor on ours' timer.
#[crate::probe::hit]
pub fn rain_factor(world: &mut World, e: Entity) {
    let Some(id) = net_id(world, e) else { return };
    let next = with_farm(world, |fm, env| {
        let jitter = fm.rng.range(-15.0, 15.0);
        rsf_farm::planter::calculate_rain_factor(fm, env, id);
        30.0 + jitter
    });
    if let Some(next) = next {
        schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::RainFactor)), next);
    }
}
