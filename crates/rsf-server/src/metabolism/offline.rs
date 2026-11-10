//! `BasePlayer.OfflineMetabolism`: StartSleeping's `InvokeRandomized(OfflineMetabolism, 1, 1, 0.1)`
//! (cancelled by EndSleeping) adds `server.metabolismtick` to `timeSinceLastMetabolism` each run,
//! so a sleeper — connected while it loads or lies after a respawn, or offline — still ticks; vanilla
//! probes show those ticks as `delta` 2.0 (two runs) or mixed with the per-player update's 1/16 s.

use bevy_ecs::prelude::*;

use super::Metabolism;
use crate::combat::convars::METABOLISM_TICK;
use crate::entity::player::{Player, flags};

/// The invoke's next run (sim seconds); present while asleep.
#[derive(Component, Debug, Clone, Copy)]
pub struct OfflineMetabolism {
    next: f32,
}

/// port: BasePlayer.OfflineMetabolism — every frame (the invoke): a sleeper gets its invoke the
/// frame it is first seen asleep, a woken one loses it. The ±0.1 s jitter is left out (its mean).
/// A replay runs vanilla's pinned ticks instead, at their time (`super::pins::due_ticks`).
/// Not ported: `containerWear.OnCycle(1)` (cooking in the wear container).
pub fn run(world: &mut World) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let players: Vec<(Entity, bool, Option<OfflineMetabolism>)> = world
        .query_filtered::<(Entity, &Player, Option<&OfflineMetabolism>), With<Metabolism>>()
        .iter(world)
        .map(|(e, p, o)| (e, p.has(flags::SLEEPING), o.copied()))
        .collect();
    for (e, sleeping, invoke) in players {
        match (sleeping, invoke) {
            (false, Some(_)) => {
                world.entity_mut(e).remove::<OfflineMetabolism>();
            }
            (true, None) => {
                world.entity_mut(e).insert(OfflineMetabolism { next: now + METABOLISM_TICK });
            }
            (true, Some(o)) => tick(world, e, o, now),
            (false, None) => {}
        }
    }
}

fn tick(world: &mut World, e: Entity, mut o: OfflineMetabolism, now: f32) {
    let upto = super::get_mut(world, e).pinned_upto;
    let due: Vec<f32> = match super::pins::due_ticks(world, e, upto) {
        Some(ticks) => {
            if let Some(&(t, _)) = ticks.last() {
                super::get_mut(world, e).pinned_upto = t;
            }
            ticks.into_iter().map(|(_, delta)| delta).collect()
        }
        None if now >= o.next => {
            o.next += METABOLISM_TICK;
            world.entity_mut(e).insert(o);
            let mut m = super::get_mut(world, e);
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
