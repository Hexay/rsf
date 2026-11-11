//! Crafting (docs/server/CRAFTING.md): `ItemCrafter`'s queue, timing and refunds over the
//! truth dump's blueprints (`truth::blueprints`), the `craft.*` console commands, and the
//! crafting level workbenches give.

pub mod console;
pub mod crafter;
pub mod take;
pub mod update;
pub mod workbench;

use bevy_ecs::prelude::*;

use crate::entity::player::{Player, flags};

/// port: PlayerInventory.ServerUpdate's `crafting.ServerUpdate(delta)` — awake players only.
#[crate::probe::hit]
pub fn inventory_tick(world: &mut World, player: Entity) {
    let awake = world
        .get::<Player>(player)
        .is_some_and(|p| !p.has(flags::SLEEPING));
    if awake {
        update::server_update(world, player);
    }
}
