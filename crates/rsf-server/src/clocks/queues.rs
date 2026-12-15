//! The budgeted work queues and slow invokes of world entities, on vanilla's recorded ticks:
//! `MonumentBlocker.DecayTick` and `LivestockAnimal`'s needs queue (the spoil queue: `spoil`).
//! Their phase and per-job dt come from vanilla's frame times (`TimeSince` is `Time.time`).

use bevy_ecs::prelude::*;

use super::pins::{Needs, Tick};
use crate::math::mathf;
use crate::truth::livestock::LivestockFields;

const SLEEPING: u8 = 1;
const GRAZING: u8 = 2;
const TROUGH: u8 = 4;
pub const DRINKING: u8 = 8;

/// port: MonumentBlocker.DecayTick — the grace timer only: the decay hit past
/// `DecayGracePeriodMinutes` (720 min) is not ported.
#[crate::probe::hit]
pub fn decay_tick(timer: &mut f32, dt: f32) {
    *timer += dt;
}

/// port: NPCVendingMachine.HourCheck — the countdown only; the interval's end (`while < 0`:
/// `IntervalSeconds` from the wipe-scaled convars, sales data, map marker) is not ported.
#[crate::probe::hit]
pub fn hour_check(left: f32, since: f32) -> f32 {
    left - since
}

/// The loaded record's needs (`TickableNeed.LoadFrom`); a record without livestock state is a
/// fresh spawn: `InitShared`'s Fullness, PersonalSpace and Hydration at their starting values,
/// each due at once.
pub fn loaded_needs(world: &World, e: Entity) -> Needs {
    let saved = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.livestock_animal.as_deref());
    if let Some(l) = saved {
        return l.needs.iter().map(|n| (n.need_value, n.need_tick)).collect();
    }
    let f = world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.livestock.as_ref());
    f.map(|f| vec![(f.starting_fullness.clamp(0.0, 1.0), 0.0), (1.0, 0.0), (f.starting_hydration.clamp(0.0, 1.0), 0.0)])
        .unwrap_or_default()
}

/// port: Rust.Ai.Gen2.LivestockAnimal.TickNeeds — the countdowns, decay and the grazing/drinking fill, with
/// the AI's state as recorded (`TickCondition` runs before it: `livestock::condition`). Not
/// ported: `TickPersonalSpace` (need 1: its
/// value stays), a trough's fill (`TakeTroughFullness`), and the queue's Familiarity, Frailty and
/// Lead ticks.
#[crate::probe::hit]
pub fn tick_needs(needs: &mut Needs, f: &LivestockFields, tick: &Tick, dt: f32) {
    let scale = if tick.has(SLEEPING) { f.sleeping_decay_scale } else { 1.0 };
    for (i, (value, next)) in needs.iter_mut().enumerate() {
        *next -= dt;
        if *next > 0.0 {
            continue;
        }
        let elapsed = f.need_tick_frequency - *next;
        *next = f.need_tick_frequency;
        let rate = match i {
            0 => f.fullness_decay_rate.max(0.0),
            2 => f.hydration_decay_rate.max(0.0),
            _ => continue,
        };
        let step = (f64::from(rate) * f64::from(elapsed) * f64::from(scale)) as f32;
        *value = mathf::move_towards(*value, 0.0, step);
    }
    if tick.has(GRAZING) && !tick.has(TROUGH)
        && let Some((value, _)) = needs.first_mut()
        && *value < 1.0
    {
        *value += (f.fullness_fill_rate * dt).min(1.0 - *value);
    }
    if tick.has(DRINKING)
        && let Some((value, _)) = needs.get_mut(2)
    {
        *value = mathf::move_towards(*value, 1.0, f.hydration_fill_rate * dt);
    }
}
