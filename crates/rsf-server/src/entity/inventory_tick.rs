//! `BasePlayer.InventoryUpdate`'s invoke: started on wake, rescheduled on the invoke grid, or run
//! at vanilla's recorded runs (ClockTap `inventory`) when the capture has them.

use bevy_ecs::prelude::*;

use super::inventory::{INVENTORY_UPDATE_PERIOD, PlayerInventory, server_update_by};
use super::player::Player;
use crate::sim::SimTime;

const INVENTORY_UPDATE_DELAY: f32 = 1.0;

/// port: BasePlayer.EndSleeping's `InvokeRepeating(InventoryUpdate, 1f, repeat)` — `repeat` is
/// its draw; a replay's fitted one for this wake replaces it. Gotcha: a replay without a fit runs
/// 0.1, the draw's middle (ours' draw is not vanilla's).
#[crate::probe::hit]
pub fn start_inventory_updates(world: &mut World, player: Entity, repeat: f32) {
    let now = world.resource::<SimTime>().seconds();
    let user = world.get::<Player>(player).map_or(0, |p| p.userid);
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>();
    // A wake while the pins' clock is held (players in game when the window opens) is at its start.
    let at = crate::populate::pinned::clock(world).unwrap_or(0.0);
    let fitted = pins.and_then(|pins| pins.inventory.period_of(user, at));
    let repeat = fitted.unwrap_or(if pins.is_some() { INVENTORY_UPDATE_PERIOD } else { repeat });
    let (first, run) = pinned_tick(world, player, now, None, now + INVENTORY_UPDATE_DELAY);
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        (inv.next_update, inv.next_run) = (first, run);
        inv.update_period = repeat;
    }
}

/// port: BasePlayer.InventoryUpdate (the invoke, every frame: Inbound) → PlayerInventory.ServerUpdate(0.1).
#[crate::probe::hit]
pub fn inventory_update(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    for e in super::network::subscribers_in_order(world) {
        let Some((at, run, repeat)) = world.get::<PlayerInventory>(e).and_then(|i| Some((i.next_update?, i.next_run, i.update_period))) else {
            continue;
        };
        if at > now {
            continue;
        }
        let alive = world
            .get::<Player>(e)
            .is_some_and(|p| p.lifestate == super::player::life::ALIVE);
        // InvokeHandlerBase.DoTick: the next run stays on the invoke's grid.
        let (next, next_run) = pinned_tick(world, e, now, run, super::invoke_handler::reschedule(now, at, repeat));
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(e) {
            (inv.next_update, inv.next_run) = (next, next_run);
        }
        if alive {
            let temperature = crate::metabolism::environment::late_temperature(world, e);
            server_update_by(world, e, INVENTORY_UPDATE_PERIOD, temperature);
        }
    }
}

/// The next run (sim seconds) and its recorded `Time.time`. With the capture's runs of this
/// player (ClockTap `inventory`): the first after both vanilla's frame clock now
/// (`frames::vanilla_now`, which recorded frames and these runs share) and the run just taken,
/// moved onto the sim clock; none past the last. Else the observed run nearest `next` (within
/// half a period: `inventory_ticks`); else `next`.
fn pinned_tick(world: &World, player: Entity, now: f32, taken: Option<f32>, next: f32) -> (Option<f32>, Option<f32>) {
    let Some(pins) = world.get_resource::<crate::gather::pins::SpawnPins>() else {
        return (Some(next), None);
    };
    let user = world.get::<Player>(player).map_or(0, |p| p.userid);
    let vanilla = crate::clocks::frames::vanilla_now(world).map_or(now, |v| v as f32);
    let after = taken.map_or(vanilla, |t| t.max(vanilla));
    if let Some(run) = pins.clocks.inventory_run_after(user, after) {
        return (run.map(|tt| tt + (now - vanilla)), run);
    }
    let ticks = pins.inventory.ticks_of(user);
    let tick = crate::populate::pinned::nearest_tick(world, ticks, next, INVENTORY_UPDATE_PERIOD / 2.0);
    (Some(tick.unwrap_or(next)), None)
}
