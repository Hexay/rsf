//! `PlayerBelt` (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::inventory::PlayerInventory;
use super::{NetId, NetIndex};

/// `Item.Flag.IsOn`.
const IS_ON: i32 = 2;

/// port: PlayerBelt.GetRestraintItem — the first belt item whose held entity is locked Handcuffs.
#[crate::probe::hit]
pub fn get_restraint_item(world: &World, player: Entity) -> Option<Entity> {
    let inv = world.get::<PlayerInventory>(player)?;
    for item in &inv.containers.0[crate::item::moves::BELT].items {
        // TODO(exact): needs Item.GetHeldEntity (the held net id resolved here).
        let Some(e) = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)).copied() else { continue };
        let handcuffs = world
            .get::<super::Networkable>(e)
            .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
            .is_some_and(|p| p.is("Handcuffs"));
        // Handcuffs.Locked: its item IsOn
        if handcuffs && item.flags & IS_ON != 0 {
            return Some(e);
        }
    }
    None
}
