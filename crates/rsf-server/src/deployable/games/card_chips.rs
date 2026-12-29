//! A card table's chips (the scrap in its one-slot storages) and the draws of its deck.

use bevy_ecs::prelude::*;

use crate::entity::NetIds;
use crate::item::Item;
use crate::item::give::split_item;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

const SHUFFLE: &str = "StackOfCards.ShuffleDeck";

pub fn scrap_id(world: &World) -> i32 {
    world.resource::<ItemDefinitions>().by_name("scrap").map_or(0, |d| d.itemid)
}

/// TODO(exact): `onlyUsableAmounts` skips locked items.
pub fn scrap_in(world: &World, storage: Entity) -> Option<i32> {
    let id = scrap_id(world);
    Some(world.get::<LootInventory>(storage)?.0.items.iter().filter(|i| i.itemid == id).map(|i| i.amount).sum())
}

/// `Take(scrap, max)` of a one-slot storage, then `MoveToContainer(ignoreStackLimit)` into the other.
pub fn move_scrap(world: &mut World, from: Entity, to: Entity, max: i32) -> i32 {
    let id = scrap_id(world);
    let Some(held) = world.get::<LootInventory>(from).and_then(|i| i.0.items.iter().find(|i| i.itemid == id)).cloned() else { return 0 };
    if max <= 0 || world.get::<LootInventory>(to).is_none() {
        return 0;
    }
    let item: Option<Item> = if held.amount > max {
        let uid = world.resource_mut::<NetIds>().take().0;
        world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let mut inv = world.get_mut::<LootInventory>(from)?;
            inv.0.dirty = true;
            let i = inv.0.find(held.uid)?;
            split_item(&defs, &mut inv.0.items[i], max, uid, None)
        })
    } else {
        world.get_mut::<LootInventory>(from).and_then(|mut inv| {
            inv.0.dirty = true;
            inv.0.remove(held.uid)
        })
    };
    let Some(item) = item else { return 0 };
    let n = item.amount;
    if let Some(mut inv) = world.get_mut::<LootInventory>(to) {
        inv.0.dirty = true;
        match inv.0.items.iter_mut().find(|i| i.itemid == id) {
            Some(i) => i.amount += n,
            None => inv.0.items.push(Item { position: 0, ..item }),
        }
    }
    n
}

/// `RandomNumberGenerator.GetInt32(n)`: the OS's randomness, as vanilla, so no player can work out the deck; a replay
/// or det run draws from the site's stream to be repeatable. Gotcha: a live server has an empty `Draws` too.
pub fn draw(world: &mut World, n: i32) -> i32 {
    if n <= 1 {
        return 0;
    }
    if crate::populate::pinned::active(world) || crate::determinism::det(world) {
        return crate::rand::range_int(world, SHUFFLE, 0, n);
    }
    os_below(n)
}

/// .NET's rejection: the bits under the range's mask, again until inside it.
fn os_below(n: i32) -> i32 {
    use std::io::Read;
    let max = (n - 1) as u32;
    let mask = u32::MAX >> max.leading_zeros();
    let mut b = [0u8; 4];
    loop {
        #[allow(clippy::panic)] // vanilla throws a CryptographicException; a guessable deck is no fallback
        if let Err(e) = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)) {
            panic!("no OS randomness: {e}");
        }
        let r = u32::from_le_bytes(b) & mask;
        if r <= max {
            return r as i32;
        }
    }
}
