//! A dropped item's `NetworkPositionTick`: `DroppedItem` has `syncPosition`, so `ServerInit`
//! starts `InvokeRandomized(NetworkPositionTick, 0.1, 0.095, 0.005)`; each run while the transform
//! changed (and six more after it stops) is a `TransformChanged` → `EntityPosition` stamped with
//! `Time.fixedTime` (`DroppedItem.GetNetworkTime`), plus the 5 s group update. The 2026-10-27 M5
//! capture shows that cadence (docs/server/METABOLISM.md § Dropped items).

use bevy_ecs::prelude::*;

use super::PhysicsClock;
use crate::entity::network::{GROUP_UPDATE_DELAY, PendingGroupUpdate, send_position_at};
use crate::sim::SimTime;

/// `BaseEntity.PositionTickRate`: the first run.
const FIRST: f32 = 0.1;
/// `PositionTickRate - PositionTickRate * 0.05`; the ±0.005 `Random.Range` per run is left out
/// (its mean; no draw on the shared stream).
const REPEAT: f32 = 0.095;
/// `NetworkPositionTick`'s `ticksSinceStopped` limit.
const TICKS_AFTER_STOP: u8 = 6;

/// The invoke's state; `changed` stands for `transform.hasChanged` (a fixed step of an awake body
/// writes its pose back).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct PositionTick {
    pub next: f32,
    pub stopped: u8,
    pub changed: bool,
}

/// port: BaseEntity.ToggleNetworkPositionTick — from `ServerInit` (`syncPosition`).
pub fn start(world: &mut World, e: Entity) {
    let now = world.resource::<SimTime>().seconds();
    world.entity_mut(e).insert(PositionTick { next: now + FIRST, stopped: 0, changed: true });
}

/// Runs the ticks due this frame, after the fixed steps (Unity: FixedUpdate before the invokes).
pub fn run(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = world
        .query::<(Entity, &crate::entity::Networkable, &PositionTick)>()
        .iter(world)
        .filter(|(_, _, t)| t.next <= now)
        .map(|(e, n, _)| (n.id.0, e))
        .collect();
    due.sort_by_key(|&(id, _)| id);
    for (_, e) in due {
        let Some(mut t) = world.get_mut::<PositionTick>(e) else { continue };
        t.next = now + REPEAT - (now - t.next) % REPEAT;
        if tick(&mut t) {
            transform_changed(world, e);
        }
    }
}

/// port: BaseEntity.NetworkPositionTick — whether `TransformChanged` runs.
fn tick(t: &mut PositionTick) -> bool {
    if t.changed {
        t.stopped = 0;
    } else if t.stopped >= TICKS_AFTER_STOP {
        return false;
    } else {
        t.stopped += 1;
    }
    t.changed = false;
    true
}

/// port: DroppedItem.TransformChanged — `TryScheduleUpdateNetworkGroup`, then
/// (`ShouldUpdateNetworkPosition`: the rigidbody is never kinematic here) the position.
fn transform_changed(world: &mut World, e: Entity) {
    let now = world.resource::<SimTime>().seconds();
    if world.get::<PendingGroupUpdate>(e).is_none() {
        world.entity_mut(e).insert(PendingGroupUpdate { at: now + GROUP_UPDATE_DELAY });
    }
    let fixed = world.get_resource::<PhysicsClock>().map_or(now, |c| c.0);
    send_position_at(world, e, fixed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_ticks_follow_the_last_change() {
        let mut t = PositionTick { next: 0.0, stopped: 0, changed: true };
        assert!(tick(&mut t));
        let sent = (0..10).filter(|_| tick(&mut t)).count();
        assert_eq!(sent, 6);
        t.changed = true;
        assert!(tick(&mut t));
        assert_eq!(t.stopped, 0);
    }
}
