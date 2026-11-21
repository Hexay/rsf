//! `PlayerLoot` helpers over `panel::Looting` (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::panel::Looting;

/// port: PlayerLoot.IsLooting() — `containers.Count > 0`.
// TODO(exact): ours keeps the source, not the container list; a source with no containers counts.
#[crate::probe::hit]
pub fn is_looting(world: &World, player: Entity) -> bool {
    world.get::<Looting>(player).is_some_and(|l| l.source.is_some())
}

/// port: PlayerLoot.SendImmediate — cancel the debounced update and send now.
#[crate::probe::hit]
pub fn send_immediate(world: &mut World, player: Entity) {
    if let Some(mut l) = world.get_mut::<Looting>(player)
        && l.send_at.is_some()
    {
        l.send_at = None;
    }
    super::panel::send_update(world, player);
}

/// port: PlayerLoot.FindItem — the first valid item with `uid` in the looted containers.
#[crate::probe::hit]
pub fn find_item(world: &World, player: Entity, uid: u64) -> Option<&crate::item::Item> {
    // TODO(exact): `Check()` first; ours runs it for every looter in `panel::loot_tick`.
    let source = world.get::<Looting>(player)?.source?;
    // TODO(exact): needs ItemContainer.FindItemByUID / Item.IsValid; this searches the source's own container only.
    let inv = world.get::<super::LootInventory>(source)?;
    inv.0.items.iter().find(|i| i.uid == uid)
}
