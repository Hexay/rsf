//! `BasePlayer.sleepStartTime`: set by `StartSleeping` (`Load` of a sleeper runs it too), cleared
//! by `EndSleeping`; never saved.

use bevy_ecs::prelude::*;

use super::player::{Player, flags};

#[derive(Component, Debug, Clone, Copy)]
pub struct SleepStart(pub f32);

/// `StartSleeping`'s `sleepStartTime = Time.time`.
pub fn on_start_sleeping(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    if let Ok(mut ent) = world.get_entity_mut(e) {
        ent.insert(SleepStart(now));
    }
}

/// `EndSleeping`'s `sleepStartTime = -1`.
pub fn on_end_sleeping(world: &mut World, e: Entity) {
    if let Ok(mut ent) = world.get_entity_mut(e) {
        ent.remove::<SleepStart>();
    }
}

/// port: BasePlayer.get_secondsSleeping
#[crate::probe::hit]
pub fn seconds_sleeping(world: &World, e: Entity) -> f32 {
    let asleep = world.get::<Player>(e).is_some_and(|p| p.has(flags::SLEEPING));
    match world.get::<SleepStart>(e) {
        Some(s) if asleep => crate::determinism::start::time(world) - s.0,
        _ => 0.0,
    }
}
