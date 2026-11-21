//! Which clock runs a refresh countdown's `Invoke(c.action, length)`: under lockstep vanilla's
//! `InvokeHandler` (a one-shot, LateUpdate's slot and list order), else ours' `entity::invoke`.
//! Either way the `Invoke::SpawnLoot` entry stays the countdown's record (`refresh::running`);
//! under lockstep it never comes due itself. Any container kind with a `Countdown` uses these;
//! the start-list carry is `entity::invoke_lockstep::take_start_rows`.

use bevy_ecs::prelude::*;

use super::refresh::Countdown;
use crate::entity::invoke::{self, Invoke};
use crate::entity::invoke_handler::{self, InvokeHandler};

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
