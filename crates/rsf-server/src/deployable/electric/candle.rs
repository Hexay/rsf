//! `Candle.Burn`: a lit candle decays `burnRate / lifeTimeSeconds` of its max health every
//! `burnRate` ± 1 s. Under lockstep on vanilla's `InvokeHandler`, else ours' timer. A restored
//! lit candle's burn (`PostServerLoad`) runs only under lockstep: a window's phase is unknown.

use bevy_ecs::prelude::*;

use super::{Timer, timer};
use crate::base::flags::ON;
use crate::deployable::ctx;
use crate::entity::invoke::{Invoke, cancel, schedule};
use crate::entity::invoke_handler::{self, InvokeHandler};

pub const BURN: &str = "Candle.Burn";
const BURN_RATE: f32 = 10.0;
const LIFE_TIME_SECONDS: f32 = 7200.0;
const VARIANCE: f32 = 1.0;

/// port: Candle.UpdateInvokes
#[crate::probe::hit]
pub fn update_invokes(world: &mut World, e: Entity) {
    let lockstep = world.contains_resource::<InvokeHandler>();
    match (ctx::has(world, e, ON), lockstep) {
        (true, true) => invoke_handler::invoke_randomized(world, e, BURN, BURN_RATE, BURN_RATE, VARIANCE),
        (true, false) => schedule(world, e, Invoke::Deployable(timer(Timer::CandleBurn)), BURN_RATE),
        (false, true) => invoke_handler::cancel_invoke(world, e, BURN),
        (false, false) => cancel(world, e, Invoke::Deployable(timer(Timer::CandleBurn))),
    }
}

/// Ours' timer: the repeat's jitter drawn first, then the burn.
pub fn burn_timer(world: &mut World, e: Entity) {
    let jitter = crate::rand::range(world, BURN, -VARIANCE, VARIANCE);
    schedule(world, e, Invoke::Deployable(timer(Timer::CandleBurn)), BURN_RATE + jitter);
    burn(world, e);
}

/// port: Candle.Burn — `IsAlwaysOn` needs creative mode: never.
#[crate::probe::hit]
pub fn burn(world: &mut World, e: Entity) {
    let amount = BURN_RATE / LIFE_TIME_SECONDS * crate::combat::health_port::max_health(world, e);
    crate::combat::hurt_call::hurt_amount(world, e, amount, crate::combat::damage::DECAY, Some(e), false);
}
