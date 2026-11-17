//! A fireball's own timers (no lockstep `InvokeHandler`, or a recording's pins): its `Think`s,
//! `TryToSpread` and `Extinguish` run in the Inbound schedule, due ones in time order.

use bevy_ecs::prelude::*;

use super::{FireBall, think, try_to_spread};
use crate::entity::kill;
use crate::entity::net_cached::with_query;
use crate::sim::SimTime;

/// A pinned fireball's timers, once the pins' clock runs: the next `Think` on its grid.
fn resolve_clock(world: &mut World) {
    let Some(clock) = crate::populate::pinned::clock(world) else { return };
    let now = world.resource::<SimTime>().seconds();
    with_query::<&mut FireBall, (), _>(world, |q, world| {
        for mut f in q.iter_mut(world) {
            let Some((think, die)) = f.on_clock.take() else { continue };
            let tick = f64::from(f.fields.tick_rate);
            f.next_think = now + think.map_or(tick, |t| (t - clock).rem_euclid(tick)) as f32;
            f.die_at = die.map_or(f32::INFINITY, |d| now + (d - clock) as f32);
        }
    });
}

/// The next `Think`, `TryToSpread` or `Extinguish` of any fireball on its own timers.
pub fn next_due(world: &mut World) -> Option<f32> {
    let spread = super::super::fire_pins::spread_next_due(world);
    with_query::<&FireBall, (), _>(world, |q, world| {
        q.iter(world)
            .flat_map(|f| [(f.next_think < f.die_at).then_some(f.next_think), Some(f.die_at), f.spread_at])
            .flatten()
            .chain(spread)
            .filter(|t| t.is_finite())
            .min_by(f32::total_cmp)
    })
}

/// Every frame: each fireball's `Think`s and `TryToSpread` due, then its `Extinguish`.
pub fn tick(world: &mut World) {
    resolve_clock(world);
    super::super::fire_pins::spread_frame(world);
    let now = world.resource::<SimTime>().seconds();
    // a later Think's query syncs an earlier spread (pose_sync)
    let mut due: Vec<(f32, u8, Entity)> = with_query::<(Entity, &FireBall), (), _>(world, |q, world| {
        q.iter(world)
            .flat_map(|(e, f)| [(f.next_think < f.die_at).then_some((f.next_think, 0, e)), f.spread_at.map(|t| (t, 1, e)), Some((f.die_at, 2, e))])
            .flatten()
            .filter(|&(t, _, _)| t <= now)
            .collect()
    });
    due.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, kind, e) in due {
        match kind {
            0 => {
                while world.get::<FireBall>(e).is_some_and(|f| f.next_think <= now && f.next_think < f.die_at) {
                    think(world, e);
                }
            }
            1 => try_to_spread(world, e),
            _ if world.get::<FireBall>(e).is_some_and(|f| f.die_at <= now) => kill::kill(world, e),
            _ => {}
        }
    }
}
