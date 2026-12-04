//! `BaseEntity.IsUnderground`'s cache, on the player (`Player::underground`): readers hold `&World`,
//! and a component insert would move the archetype.

use std::sync::atomic::{AtomicU64, Ordering};

use bevy_ecs::prelude::*;

use super::Transform;
use super::player::Player;
use crate::world::env_volumes::{UNDERGROUND, check};

/// `(nextHeightCheckTime, cachedUnderground)`: f32 bits high, the flag low. Starts at (0, false).
#[derive(Debug, Default)]
pub struct Cache(AtomicU64);

impl Cache {
    fn get(&self) -> (f32, bool) {
        let v = self.0.load(Ordering::Relaxed);
        (f32::from_bits((v >> 32) as u32), v & 1 != 0)
    }

    fn set(&self, next: f32, under: bool) {
        self.0.store(u64::from(next.to_bits()) << 32 | u64::from(under), Ordering::Relaxed);
    }
}

/// port: BaseEntity.IsUnderground — `EnvironmentManager.Check(position, Underground)`, re-run once
/// `realtimeSinceStartup` passes the cached time (then 5 s on). TODO(exact): a non-player's cache.
#[crate::probe::hit]
pub fn is_underground(world: &World, e: Entity, cached: bool) -> bool {
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position.into()) else { return false };
    let Some(cache) = world.get::<Player>(e).map(|p| &p.underground) else { return check(world, pos, UNDERGROUND, 0.01) };
    let now = crate::sim::realtime(world);
    let (next, under) = cache.get();
    if cached && now <= next {
        return under;
    }
    let under = check(world, pos, UNDERGROUND, 0.01);
    cache.set(now + 5.0, under);
    under
}
