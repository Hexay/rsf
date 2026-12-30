//! Replays: a player turret's brain beside vanilla's recorded ticks (`clocks::turret`). The tap
//! records `IdleTick` only, so ours runs `OfflineTick` (aim up) every frame while offline,
//! and `ServerDo` and `TargetTick` (0.2 s `ServerThink` grid) on vanilla's timers when the capture
//! has them ([`arm_timers`]); else `ServerDo` every frame and the grid phased from the last recorded
//! tick. `TargetScan` runs from the scan list as live. The clocks' `Turret` (save,
//! `SendAimDir`) follows the brain's aim. See docs/server/TURRETS.md § Player turrets: brain.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::{Brain, aim, realtime, scan, schedule, tick, with_brain};
use crate::clocks::pins::Turret;
use crate::clocks::sentry::trigger::Event;
use crate::entity::Networkable;
use crate::gather::pins::SpawnPins;

const TICK: f32 = 0.2;
const DO_REPEAT: f32 = 0.03;
const DO_RANDOM: f32 = 0.05;
const SERVER_INIT: &str = "AutoTurret.ServerInit";

fn player_brain(world: &World, e: Entity) -> bool {
    world.get::<Brain>(e).is_some_and(|b| b.player)
}

/// A recorded `RunScheduledTick` at `at`: `TargetTick` when ours has a target (true), else the
/// caller runs the recorded `IdleTick` and hands its aim to [`idled`].
pub fn scheduled_tick(world: &mut World, e: Entity, at: f32) -> bool {
    if !player_brain(world, e) {
        return false;
    }
    with_brain(world, e, |w, b| {
        if !b.replay_think_armed {
            b.replay_next_tick = at + TICK;
        } else if b.replay_next_tick <= at {
            b.replay_next_tick = crate::entity::invoke_tick::reschedule(at, b.replay_next_tick, TICK);
        }
        b.last_tick_time = at;
        let targeting = scan::has_target(w, b);
        if targeting {
            tick::target_tick(w, e, b);
        }
        targeting
    })
    .unwrap_or(false)
}

/// The trigger's contents from vanilla's recorded entries (`clocks::sentry::trigger`), with what each does to the
/// scan (`lastScanTime`, `OnEntityEnterTrigger`); `None`: the capture has none.
pub(super) fn recorded_contents(world: &mut World, e: Entity, b: &mut Brain) -> Option<Vec<Entity>> {
    let id = world.get::<Networkable>(e)?.id.0.to_string();
    let now = super::time(world);
    let clocks = &mut world.get_resource_mut::<SpawnPins>()?.clocks;
    if !b.player || !clocks.sentries.follow_triggers(&clocks.real_read) {
        return None;
    }
    let mut reads = clocks.real_read.remove(&id).unwrap_or_default();
    let changes = b.recorded.take(world, &mut reads, now);
    if !reads.is_empty() {
        world.resource_mut::<SpawnPins>().clocks.real_read.insert(id, reads);
    }
    for change in changes {
        match change.event {
            Event::Marked { scanned, dirty } => {
                b.last_scan = scanned;
                scan::set_auth_dirty(world, e, b, dirty);
            }
            Event::Entered(t) => scan::on_entered(world, e, b, &[t]),
            Event::Other => {}
        }
    }
    Some(b.recorded.entities(world))
}

/// The recorded `IdleTick`'s aim becomes the brain's.
pub fn idled(world: &mut World, e: Entity, st: &Turret) {
    if let Some(mut b) = world.get_mut::<Brain>(e).filter(|b| b.player) {
        b.aim_dir = st.aim;
    }
}

/// A recorded `SendAimDir`: the brain's aim and whether it targets; `None`: no player brain.
pub fn send_state(world: &World, e: Entity, st: &mut Turret) -> Option<bool> {
    let b = world.get::<Brain>(e).filter(|b| b.player)?;
    st.aim = b.aim_dir;
    Some(scan::has_target(world, b))
}

/// `AutoTurret.ServerInit`'s timers on a replay (called from `schedule::server_init`): `InvokeRepeating(ServerThink, Random.Range(0, 1), 0.2)` and
/// `InvokeRandomized(ServerDo, Random.Range(0, 1), 0.03, 0.05)` when the capture has their timers:
/// each window-save due (`invoke_at`), else ServerInit's pinned draws (decayVariance, think, do, aim). Without them
/// [`frame`] runs `ServerDo` every frame and the target ticks from the recorded tick's phase.
pub fn arm_timers(world: &mut World, e: Entity, loading: bool) {
    if !player_brain(world, e) {
        return;
    }
    let now = super::time(world);
    let saved = |w: &World, m| crate::entity::invoke_lockstep::saved_delay(w, e, m);
    let (think, server_do) = (saved(world, schedule::SERVER_THINK), saved(world, schedule::SERVER_DO));
    let drawn = (think.is_none() || server_do.is_none()) && !loading && crate::rand::recorded(world, SERVER_INIT);
    let d: Option<[f32; 3]> = drawn.then(|| {
        // the recorded stream opens with base DecayEntity.ServerInit's decayVariance draw
        // TODO(exact): ours' variance still comes from its own stream (`privilege::decay::draw_variance`)
        crate::rand::range(world, SERVER_INIT, 0.95, 1.0);
        std::array::from_fn(|_| crate::rand::range(world, SERVER_INIT, 0.0, 1.0))
    });
    let think = think.or(d.map(|d| d[0]));
    let server_do = server_do.or(d.map(|d| d[1]));
    if let Some(mut b) = world.get_mut::<Brain>(e) {
        b.replay_do_due = server_do.map(|d| now + d);
        if let Some(d) = think {
            b.replay_next_tick = now + d;
            b.replay_think_armed = true;
        }
    }
}

/// `ServerDo`'s turn at `now` on its timer (always without one), rescheduled as `InvokeHandlerBase.DoTick`.
fn server_do_due(world: &mut World, e: Entity, now: f32) -> bool {
    let Some(due) = world.get::<Brain>(e).and_then(|b| b.replay_do_due) else { return true };
    if now < due {
        return false;
    }
    let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    let next = crate::entity::invoke_tick::reschedule(now, due, DO_REPEAT)
        + match crate::rand::jitter::pinned(world, schedule::SERVER_DO, id, DO_RANDOM) {
            Some(j) => j,
            // TODO(exact): past the recorded draws ours' own stream stands in
            None => crate::rand::unpinned_range(world, schedule::SERVER_DO, -DO_RANDOM, DO_RANDOM),
        };
    if let Some(mut b) = world.get_mut::<Brain>(e) {
        b.replay_do_due = Some(next);
    }
    true
}

/// Every frame, each player turret on the scan list (spawn order): `OfflineTick`, `ServerDo` (on
/// its timer when armed), the unrecorded target ticks; then the clocks' aim follows.
pub fn frame(world: &mut World, turrets: &mut HashMap<u64, Turret>, now: f32) {
    for e in schedule::scan_list(world) {
        if !player_brain(world, e) {
            continue;
        }
        let rt = realtime(world);
        let online = scan::is_online(world, e);
        let run_do = server_do_due(world, e, now);
        let aim_dir = with_brain(world, e, |w, b| {
            if !online {
                aim::offline_tick(b);
            }
            if run_do {
                let dt = (rt - b.last_server_tick) as f32;
                b.last_server_tick = rt;
                aim::update_facing_to_target(w, e, b, dt);
            }
            let due = b.replay_next_tick > 0.0 && b.replay_next_tick <= now;
            let targeting = online && scan::has_target(w, b);
            if b.replay_think_armed && due {
                b.replay_next_tick = crate::entity::invoke_tick::reschedule(now, b.replay_next_tick, TICK);
            } else if targeting && due {
                b.replay_next_tick += TICK;
            } else {
                return b.aim_dir;
            }
            if targeting {
                b.last_tick_time = now;
                tick::target_tick(w, e, b);
            }
            b.aim_dir
        });
        let id = world.get::<Networkable>(e).map(|n| n.id.0);
        if let (Some(aim), Some(st)) = (aim_dir, id.and_then(|id| turrets.get_mut(&id))) {
            st.aim = aim;
        }
    }
}
