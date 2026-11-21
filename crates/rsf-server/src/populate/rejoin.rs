//! A replayed window's player already in game when it opens rejoins from vanilla's live save
//! while the pins' clock is held (`hold_clock`). Vanilla's never left, so the join's own side
//! effects must not run: EnterGame's team update, and the deploy cooldown of the active item the
//! loaded sleeper re-holds on its first tick (docs/net/replay/CHECKPOINTS.md § Checkpoints).

use bevy_ecs::prelude::*;

use crate::gather::pins::SpawnPins;

/// On a rejoined player until its first active item is held again.
#[derive(Component, Debug, Clone, Copy)]
pub struct Rejoined;

pub fn rejoining(world: &World) -> bool {
    let held = world.get_resource::<SpawnPins>().is_some_and(|p| p.live_save && p.hold_clock);
    held && super::pinned::active(world) && super::pinned::clock(world).is_none()
}

/// EnterGame: marks a rejoining player.
pub fn on_enter_game(world: &mut World, player: Entity) {
    if rejoining(world) {
        world.entity_mut(player).insert(Rejoined);
    }
}

/// The first ticks after the window opens name the item the player held then.
const FIRST_TICKS: f64 = 1.0;

/// Whether `owner`'s re-hold is its rejoin's first (vanilla deployed it before the save); clears it.
pub fn take_first_hold(world: &mut World, owner: Option<Entity>) -> bool {
    let Some(o) = owner.filter(|&o| world.get::<Rejoined>(o).is_some()) else { return false };
    world.entity_mut(o).remove::<Rejoined>();
    super::pinned::clock(world).is_none_or(|c| c < FIRST_TICKS)
}
