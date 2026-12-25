//! `note.*`: the text a player writes on an item.

use bevy_ecs::prelude::*;

use crate::entity::inventory::PlayerInventory;
use crate::loot::nested;

const MAX_LENGTH: usize = 1024;

/// port: note.update — any item of the player's own, whatever it is.
#[crate::probe::hit]
pub fn update(world: &mut World, player: Entity, args: &str) {
    let args = crate::console_args::Args::parse(args);
    let uid = args.uint64(0, 0);
    let text = String::from_utf16_lossy(&args.get(1).encode_utf16().take(MAX_LENGTH).collect::<Vec<_>>());
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return };
    let Some(holder) = inv.containers.0.iter_mut().find_map(|c| nested::holder_mut(c, uid)) else { return };
    let Some(i) = holder.find(uid) else { return };
    holder.items[i].unmodelled.get_or_insert_default().text = Some(text);
    holder.dirty = true;
}
