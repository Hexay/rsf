//! `BasePlayer.OfflineMetabolism`: StartSleeping's `InvokeRandomized(OfflineMetabolism, 1, 1, 0.1)`
//! (cancelled by EndSleeping) adds `server.metabolismtick` to `timeSinceLastMetabolism` each run,
//! so a sleeper — connected while it loads or lies after a respawn, or offline — still ticks; vanilla
//! probes show those ticks as `delta` 2.0 (two runs) or mixed with the per-player update's 1/16 s.

use bevy_ecs::prelude::*;

use super::Metabolism;
use crate::combat::convars::METABOLISM_TICK;
use crate::entity::invoke_handler::{self, InvokeHandler, Key};
use crate::entity::net_cached::with_query;
use crate::entity::player::{Player, flags};
use crate::entity::{NetId, Networkable};

pub const METHOD: &str = "BasePlayer.OfflineMetabolism";

/// port: BasePlayer.RunOfflineMetabolism — on lockstep's handler; [`run`] is ours' clock.
#[crate::probe::hit(vector = skip("lockstep handler state"))]
pub fn run_offline_metabolism(world: &mut World, e: Entity, state: bool) {
    if state && world.contains_resource::<InvokeHandler>() {
        invoke_handler::invoke_randomized(world, e, METHOD, METABOLISM_TICK, METABOLISM_TICK, METABOLISM_TICK / 10.0);
    } else if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.cancel_running(Key::named(e, METHOD));
    }
}

/// The handler's OfflineMetabolism (a loaded NPC's is cadence only: it has no [`Metabolism`]).
pub fn handler_run(world: &mut World, e: Entity) {
    if world.get::<Metabolism>(e).is_some() {
        let now = world.resource::<crate::sim::SimTime>().seconds();
        tick(world, e, now, now);
    }
}

/// port: BasePlayer.OfflineMetabolism — every frame (the invoke, `Metabolism::offline_next`): a
/// sleeper gets its invoke the frame it is first seen asleep, a woken one loses it. A replay runs
/// vanilla's pinned ticks instead, at their time (`super::pins::due_ticks`). Not ported: `containerWear.OnCycle(1)` (cooking in the wear container).
/// TODO(exact): under lockstep only a sleeper from the save still runs here (no start-list row).
#[crate::probe::hit]
pub fn run(world: &mut World) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let mut players: Vec<(NetId, Entity, bool, Option<f32>)> =
        with_query::<(Entity, &Networkable, &Player, &Metabolism), (), _>(world, |q, world| {
            q.iter(world).map(|(e, n, p, m)| (n.id, e, p.has(flags::SLEEPING), m.offline_next)).collect()
        });
    // the sleepers draw their jitter from one stream
    players.sort_unstable_by_key(|p| p.0);
    for (_, e, sleeping, next) in players {
        if invoke_handler::is_invoking(world, e, METHOD) {
            continue;
        }
        match (sleeping, next) {
            (false, Some(_)) => super::get_mut(world, e).offline_next = None,
            (true, None) => super::get_mut(world, e).offline_next = Some(now + METABOLISM_TICK),
            (true, Some(next)) => tick(world, e, next, now),
            (false, None) => {}
        }
    }
}

fn tick(world: &mut World, e: Entity, next: f32, now: f32) {
    let upto = super::get_mut(world, e).pinned_upto;
    let due: Vec<f32> = match super::pins::due_ticks(world, e, upto) {
        Some(ticks) => {
            if let Some(&(t, _)) = ticks.last() {
                super::get_mut(world, e).pinned_upto = t;
            }
            ticks.into_iter().map(|(_, delta)| delta).collect()
        }
        None if now >= next => {
            let next = crate::entity::invoke_lockstep::next_jittered(world, e, METHOD, next, (METABOLISM_TICK, METABOLISM_TICK / 10.0));
            let mut m = super::get_mut(world, e);
            m.offline_next = Some(next);
            m.since_tick += METABOLISM_TICK;
            if m.since_tick > METABOLISM_TICK { vec![m.since_tick] } else { Vec::new() }
        }
        None => Vec::new(),
    };
    for delta in due {
        super::get_mut(world, e).since_tick = 0.0;
        super::update::run_tick(world, e, delta);
        if world.get::<Player>(e).is_some_and(|p| p.owner.is_some()) {
            super::send::send_changes(world, e);
        }
    }
}
