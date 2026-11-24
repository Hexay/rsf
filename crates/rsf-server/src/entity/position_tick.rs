//! A player's `BaseEntity.NetworkPositionTick`, run by every `BasePlayer.MovePosition` (players
//! have no repeating position invoke: `PositionTickRate` −1). A call with the transform changed,
//! and the next six without, run `TransformChanged`: an `EntityPosition` (same bytes, a fresh
//! stamp) and `TryScheduleUpdateNetworkGroup`. A rider's per-frame `MountedPlayerSync` keeps
//! that tail going after its mount stops (deaths-npchits-s14 player 22664 on mortar 34116: last
//! change 18.248, six more sends to 18.285; the 18.26 group invoke reschedules from them).
//! Vectors: `data/vectors/server/position-tick/` (`super::position_tick_vector`).

use bevy_ecs::prelude::*;

/// `BaseEntity.ticksSinceStopped`.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct TicksSinceStopped(pub u8);

/// `NetworkPositionTick`'s limit on sends after the transform stops changing.
pub(crate) const TICKS_AFTER_STOP: u8 = 6;

/// `NetworkPositionTick`'s count: reset on a change, else one more up to the limit; whether
/// `TransformChanged` runs. Shared with physics bodies' invoke (`item_physics::net_position`).
pub fn step(stopped: &mut u8, changed: bool) -> bool {
    if changed {
        *stopped = 0;
    } else if *stopped >= TICKS_AFTER_STOP {
        return false;
    } else {
        *stopped += 1;
    }
    true
}

/// The position at the player's last `NetworkPositionTick`.
#[derive(Component, Debug, Clone, Copy)]
pub struct TickedAt(pub crate::math::Vec3);

/// [`runs`] with `transform.hasChanged` = moved since the last tick, so a respawn's or teleport's
/// write before this `MovePosition` counts (combat-kill-s3 player 22661's respawn send at 78.88);
/// a run's `TransformChanged` starts with `InvalidateNetworkCache` (the caller does the rest).
/// Gotcha: a write back to the same spot is no change here (Unity's flag would be set).
pub fn tick(world: &mut World, e: Entity) -> bool {
    let at = world.get::<super::Transform>(e).map(|t| t.position);
    let last = world.get::<TickedAt>(e).map(|t| t.0);
    if let Some(at) = at {
        world.entity_mut(e).insert(TickedAt(at));
    }
    let ran = runs(world, e, at.is_some() && at != last);
    if ran {
        super::net_cache::invalidate(world, e);
    }
    ran
}

/// port: BaseEntity.NetworkPositionTick — whether this call runs `TransformChanged`.
#[crate::probe::hit(vector = super::position_tick_vector::network_position_tick)]
pub fn runs(world: &mut World, e: Entity, changed: bool) -> bool {
    let mut ent = world.entity_mut(e);
    let mut stopped = ent.get::<TicksSinceStopped>().map_or(0, |t| t.0);
    let ran = step(&mut stopped, changed);
    if ran {
        ent.insert(TicksSinceStopped(stopped));
    }
    ran
}
