//! Which clock runs a refresh countdown's `Invoke(c.action, length)`: under lockstep vanilla's
//! `InvokeHandler` (a one-shot, LateUpdate's slot and list order), else ours' `entity::invoke`.
//! Either way the `Invoke::SpawnLoot` entry stays the countdown's record (`refresh::running`);
//! under lockstep it never comes due itself. Any container kind with a `Countdown` uses these.

use bevy_ecs::prelude::*;

use super::refresh::Countdown;
use crate::determinism::boot_queue::{self, Row};
use crate::entity::invoke::{self, Invoke, Invokes};
use crate::entity::invoke_handler::{self, InvokeAction, InvokeHandler, Key};

/// `LootContainer`'s countdown action.
pub const SPAWN_LOOT: &str = "LootContainer.SpawnLoot";

/// `Invoke(c.action, delay)` with `c` as the running countdown.
pub fn invoke_countdown(world: &mut World, e: Entity, c: Countdown, delay: f32) {
    if world.contains_resource::<InvokeHandler>() {
        invoke::schedule(world, e, Invoke::SpawnLoot(c), f32::INFINITY);
        invoke_handler::invoke_randomized(world, e, c.action, delay, -1.0, 0.0);
    } else {
        invoke::schedule(world, e, Invoke::SpawnLoot(c), delay);
    }
}

/// Lockstep's handler running a countdown's action: its record ends with the invoke, as ours'
/// clock's does.
pub fn end_lockstep_record(world: &mut World, e: Entity) {
    invoke::cancel(world, e, Invoke::SpawnLoot(Countdown::default()));
}

/// Lockstep's handler running `LootContainer.SpawnLoot`.
pub fn lockstep_spawn_loot(world: &mut World, e: Entity) {
    end_lockstep_record(world, e);
    super::refresh::countdown_ran_out(world, e);
}

/// The countdowns ours' clock holds when lockstep starts, moved onto its start list as one-shots
/// due when they would have run (the fill's and the loaded containers', as vanilla's list has).
pub fn take_start_rows(world: &mut World) -> Vec<Row> {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let pending: Vec<(Entity, f32, Countdown)> = world
        .query::<(Entity, &Invokes)>()
        .iter(world)
        .flat_map(|(e, inv)| {
            inv.0.iter().filter_map(move |&(at, k)| match k {
                Invoke::SpawnLoot(c) => Some((e, at, c)),
                _ => None,
            })
        })
        .collect();
    let mut rows = Vec::new();
    for (e, at, c) in pending {
        let Some(id) = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0) else { continue };
        invoke::schedule(world, e, Invoke::SpawnLoot(c), f32::INFINITY);
        let a = InvokeAction { key: Key { sender: e, method: c.action }, id, initial: at - now, repeat: -1.0, random: 0.0 };
        rows.extend(boot_queue::row(world, a));
    }
    rows
}
