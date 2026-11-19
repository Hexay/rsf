//! Pin: an unsaved container's items are not in the save, but their held entities can be (crate
//! 30502's pager 30506, rotport-canrotate-s36). Vanilla's `Kill` cascade names them
//! (`WorldPin::held`); the container's `Item.Remove`s kill them with it.

use bevy_ecs::prelude::*;

use crate::entity::{NetId, NetIndex};

/// The saved held entities of the container's unsaved items.
#[derive(Component, Debug, Clone)]
pub struct UnsavedHeld(pub Vec<NetId>);

/// Marks pinned container `e` as holding `held`.
pub fn attach(world: &mut World, e: Entity, held: &[u64]) {
    if !held.is_empty() {
        world.entity_mut(e).insert(UnsavedHeld(held.iter().map(|&u| NetId(u)).collect()));
    }
}

/// port: Item.Remove's held entity `Kill` for a container's pinned items, in the cascade's order.
#[crate::probe::hit]
pub fn kill(world: &mut World, e: Entity) {
    let Some(UnsavedHeld(held)) = world.entity_mut(e).take::<UnsavedHeld>() else { return };
    for id in held {
        if let Some(h) = world.resource::<NetIndex>().0.get(&id).copied() {
            crate::entity::kill::kill(world, h);
        }
    }
}
