//! `Item.contents`: the container an `ItemModContainer` gives its item (a water jug's water, a
//! gun's attachments), created with the item and filled by `OnVirginItem`.

use super::container::Accept;
use super::{Item, ItemContainer};
use crate::truth::item_container::{ContainerDef, ContainerKind};
use crate::truth::items::contents;
use crate::truth::{ItemDefinition, ItemDefinitions};

/// `ItemModContainerArmorSlot.RollChances`.
const ROLL_CHANCES: [f32; 3] = [0.25, 0.1, 0.05];

/// The `canAcceptItem` whitelist of `def`'s container, as itemids.
pub fn whitelist(def: &ItemDefinition, defs: &ItemDefinitions) -> Vec<i32> {
    def.container
        .iter()
        .flat_map(|c| &c.whitelist)
        .filter_map(|n| defs.by_name(n).map(|d| d.itemid))
        .collect()
}

/// port: ItemModContainer.CreateContents — `uid` is `GiveUID`'s.
#[crate::probe::hit]
pub fn create(def: &ItemDefinition, defs: &ItemDefinitions, capacity: i32, uid: u64) -> ItemContainer {
    let Some(c) = def.container.as_deref() else {
        return ItemContainer::server_initialize(uid, capacity, 0, 0, Accept::Any);
    };
    let mut out = ItemContainer::server_initialize(uid, capacity, c.flags, c.volume, Accept::Any);
    out.allowed_contents = if c.allowed_contents == 0 { contents::GENERIC } else { c.allowed_contents };
    out.allowed_items = allowed_items(c, defs);
    out.available_slots = c.available_slots.clone();
    out.max_stack_size = c.max_stack_size;
    out.whitelist = whitelist(def, defs);
    out
}

/// port: ItemModContainer.SetAllowedItems — `ItemModCassetteContainer`'s override:
/// `SetOnlyAllowedItems(CassetteItems)` (unknown ones dropped, as nulls are);
/// `ItemModBaitContainer`'s: `FishLookup.BaitItems`, in `itemList` order.
#[crate::probe::hit]
fn allowed_items(c: &ContainerDef, defs: &ItemDefinitions) -> Vec<i32> {
    if c.bait {
        return defs.iter().filter(|d| d.bait).map(|d| d.itemid).collect();
    }
    if !c.cassette_items.is_empty() {
        return c.cassette_items.iter().filter_map(|n| defs.by_name(n).map(|d| d.itemid)).collect();
    }
    c.only_allowed_item.as_deref().and_then(|n| defs.by_name(n)).map(|d| vec![d.itemid]).unwrap_or_default()
}

/// The capacity `ItemModContainer.OnItemCreated` creates contents with; `None`: no contents yet
/// (none at all, or an armour slot waiting for `OnVirginItem`).
pub fn created_capacity(c: &ContainerDef) -> Option<i32> {
    match c.kind {
        ContainerKind::Plain => (c.capacity > 0).then_some(c.capacity),
        ContainerKind::ArmorSlot { .. } => None,
    }
}

/// port: ItemModContainerArmorSlot.GetRandomSlotCount — `roll` is `Random.Range(0, 1 −
/// improveChance)`.
#[crate::probe::hit]
pub fn armor_slot_count(roll: f32, improve_chance: f32, min: i32, max: i32) -> i32 {
    if roll > 0.5 && improve_chance <= 0.0 {
        return 0;
    }
    let mut n = min;
    for i in 0..(max - min).max(0) {
        if roll > ROLL_CHANCES[(i as usize).min(ROLL_CHANCES.len() - 1)] {
            break;
        }
        n += 1;
    }
    n
}

/// port: Item.MoveToContainer(contents) for a fresh default-contents item: onto a stack of the
/// same item with room, else the first free slot; `Err` when it fits nowhere (vanilla leaves it
/// unparented).
#[crate::probe::hit]
pub fn move_into(c: &mut ItemContainer, defs: &ItemDefinitions, mut item: Item) -> Result<(), Item> {
    if !c.can_accept_item(defs, &item, -1) {
        return Err(item);
    }
    let max = c.max_stackable(&item);
    if let Some(s) = c.items.iter_mut().find(|s| s.itemid == item.itemid && s.amount < max) {
        let n = (max - s.amount).min(item.amount);
        s.amount += n;
        item.amount -= n;
        c.dirty = true;
        if item.amount == 0 {
            return Ok(());
        }
    }
    item.position = -1;
    c.insert(item)
}

/// Every item under `items`, nested contents included, depth first.
pub fn walk_mut<'a>(items: &'a mut [Item], f: &mut dyn FnMut(&mut Item)) {
    for i in items {
        f(i);
        if let Some(c) = i.contents.as_deref_mut() {
            walk_mut(&mut c.items, f);
        }
    }
}

/// The container holding `uid` among `items`' nested contents (not `items` itself).
pub fn parent_of_mut(items: &mut [Item], uid: u64) -> Option<&mut ItemContainer> {
    for i in items {
        let Some(c) = i.contents.as_deref_mut() else { continue };
        if c.find(uid).is_some() {
            return Some(c);
        }
        if let Some(found) = parent_of_mut(&mut c.items, uid) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armor_slot_rolls_follow_the_chance_table() {
        assert_eq!(armor_slot_count(0.6, 0.0, 0, 3), 0);
        assert_eq!(armor_slot_count(0.4, 0.0, 0, 3), 0);
        assert_eq!(armor_slot_count(0.2, 0.0, 0, 3), 1);
        assert_eq!(armor_slot_count(0.07, 0.0, 0, 3), 2);
        assert_eq!(armor_slot_count(0.01, 0.0, 1, 3), 3);
    }
}
