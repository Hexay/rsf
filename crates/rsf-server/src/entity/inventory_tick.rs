//! `BasePlayer.InventoryUpdate`'s invoke: started on wake, rescheduled on the invoke grid, or run
//! at vanilla's recorded runs (ClockTap `inventory`) when the capture has them. Under lockstep the
//! `InvokeHandler` runs it (`super::invoke_actions`).

use bevy_ecs::prelude::*;

use super::inventory::{INVENTORY_UPDATE_PERIOD, PlayerInventory, server_update_by};
use super::invoke_handler::cancel_invoke;
use super::player::Player;
use crate::sim::SimTime;

pub const INVENTORY_UPDATE: &str = "BasePlayer.InventoryUpdate";
pub const TEAM_UPDATE: &str = "BasePlayer.TeamUpdate";
pub const UPDATE_CLAN_LAST_SEEN: &str = "BasePlayer.UpdateClanLastSeen";
const INVENTORY_UPDATE_DELAY: f32 = 1.0;

/// port: BasePlayer.EndSleeping's `InvokeRepeating(InventoryUpdate, 1f, repeat)` — `repeat` is
/// its draw. Gotcha: a replay runs 0.1, the draw's middle (ours' draw is not vanilla's; the
/// per-wake fit was worse: gather::inventory_pins).
#[crate::probe::hit]
pub fn start_inventory_updates(world: &mut World, player: Entity, repeat: f32) {
    let now = world.resource::<SimTime>().seconds();
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>();
    let repeat = if pins.is_some() { INVENTORY_UPDATE_PERIOD } else { repeat };
    let first = pinned_tick(world, player, now, None, now + INVENTORY_UPDATE_DELAY);
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        first.store(&mut inv);
        inv.update_period = repeat;
    }
}

/// StartSleeping's `CancelInvoke`s.
pub fn cancel_updates(world: &mut World, player: Entity) {
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        inv.next_update = None;
    }
    for method in [INVENTORY_UPDATE, TEAM_UPDATE, UPDATE_CLAN_LAST_SEEN] {
        cancel_invoke(world, player, method);
    }
}

/// The due [`inventory_update`]s off lockstep, every frame (Inbound), after its packets.
pub fn run_due_updates(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    run_where(world, now, |at, recorded| at <= if recorded { now + rounding(now) } else { now });
}

fn recorded(world: &World) -> impl Iterator<Item = (f32, f32)> + '_ {
    super::network::subscribers_in_order(world).into_iter().filter_map(|e| world.get::<PlayerInventory>(e).and_then(|i| Some((i.next_update?, i.next_run?))))
}

/// The next recorded run, a loop deadline (`Sim::next_deadline`), so it goes out when vanilla's did.
/// Gotcha: past the rounding, so never a step before the packets it follows.
pub fn next_due(world: &World) -> Option<std::time::Duration> {
    let at = recorded(world).map(|(at, _)| at).filter(|at| at.is_finite()).min_by(f32::total_cmp)?.max(0.0);
    Some(std::time::Duration::from_secs_f64(f64::from(at + rounding(at))))
}

/// The `Time.time` of the vanilla frame stepped now, when a recorded run is due in it.
pub fn recorded_frame(world: &World) -> Option<f32> {
    let now = world.resource::<SimTime>().seconds();
    recorded(world).filter(|&(at, _)| at <= now + rounding(now)).map(|(_, frame)| frame).max_by(f32::total_cmp)
}

/// Before the step's packets: the recorded runs due before both `limit` and the step's own time, which no
/// step took (one coarser than [`next_due`]).
pub fn run_overdue(world: &mut World, limit: f32) {
    let now = world.resource::<SimTime>().seconds();
    run_before(world, limit.min(now - rounding(now)));
}

/// The recorded runs due before `limit`, sim seconds with the packets' delay, though it may lie past the step's own time.
pub fn run_before(world: &mut World, limit: f32) {
    if world.contains_resource::<crate::determinism::start::StartFrame>() {
        return;
    }
    let now = world.resource::<SimTime>().seconds();
    run_where(world, now, |at, recorded| recorded && at < limit);
}

/// How far two f32 clocks' sums for one instant lie apart at most: each is rounded once.
fn rounding(now: f32) -> f32 {
    2.0 * (now.next_up() - now)
}

/// Runs each player's update whose (due time, comes from the recording) `take` accepts.
fn run_where(world: &mut World, now: f32, take: impl Fn(f32, bool) -> bool) {
    for e in super::network::subscribers_in_order(world) {
        let Some((at, run, sent, repeat)) = world.get::<PlayerInventory>(e).and_then(|i| Some((i.next_update?, i.next_run, i.sent_frame, i.update_period))) else {
            continue;
        };
        if !take(at, run.is_some()) {
            continue;
        }
        // InvokeHandlerBase.DoTick: the next run stays on the invoke's grid.
        let next = pinned_tick(world, e, now, run, super::invoke_handler::reschedule(now, at, repeat));
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(e) {
            next.store(&mut inv);
        }
        inventory_update(world, e, run.or(sent));
    }
}

/// port: BasePlayer.InventoryUpdate → PlayerInventory.ServerUpdate(0.1). `frame`: a recorded run's `Time.time`.
#[crate::probe::hit]
pub fn inventory_update(world: &mut World, e: Entity, frame: Option<f32>) {
    use crate::metabolism::environment::{late_temperature, temperature_in_frame};
    let runs = world.get::<Player>(e).is_some_and(|p| p.owner.is_some() && p.lifestate == super::player::life::ALIVE);
    if runs {
        let temperature = match frame {
            Some(frame) => temperature_in_frame(world, e, frame),
            None => late_temperature(world, e),
        };
        server_update_by(world, e, INVENTORY_UPDATE_PERIOD, temperature);
    }
}

/// A next run: `PlayerInventory`'s `next_update`, `next_run` and `sent_frame`.
struct Next {
    at: Option<f32>,
    run: Option<f32>,
    sent: Option<f32>,
}

impl Next {
    fn store(self, inv: &mut PlayerInventory) {
        (inv.next_update, inv.next_run, inv.sent_frame) = (self.at, self.run, self.sent);
    }
}

/// The next run. With the capture's runs of this
/// player (ClockTap `inventory`): the one after the run just taken, else after vanilla's frame clock
/// now (`frames::vanilla_now`, which recorded frames and these runs share), moved onto the sim clock (`ClockPins::run_due`); none past the last. Else the observed run nearest `next` (within
/// half a period: `inventory_ticks`); else `next`.
fn pinned_tick(world: &World, player: Entity, now: f32, taken: Option<f32>, next: f32) -> Next {
    let unpinned = Next { at: Some(next), run: None, sent: None };
    let Some(pins) = world.get_resource::<crate::gather::pins::SpawnPins>() else {
        return unpinned;
    };
    let user = world.get::<Player>(player).map_or(0, |p| p.userid);
    let vanilla = crate::clocks::frames::vanilla_now(world).unwrap_or(f64::from(now));
    if let Some(run) = pins.clocks.next_inventory_run(user, taken, vanilla as f32) {
        let grid = crate::clocks::grid::steps(world);
        return Next { at: run.map(|r| pins.clocks.run_due(r, f64::from(now) - vanilla, grid)), run: run.map(|r| r.at()), sent: None };
    }
    let ticks = pins.inventory.ticks_of(user);
    match crate::populate::pinned::nearest_run(world, ticks, next, INVENTORY_UPDATE_PERIOD / 2.0) {
        Some((i, at)) => Next { at: Some(at), run: None, sent: pins.inventory.frame_of(user, i) },
        None => unpinned,
    }
}
