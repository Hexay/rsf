//! `ItemManager.Create` with the world: the item's uid, then `OnItemCreated`'s held entity and
//! contents in `itemMods` order; `Item.OnVirginSpawn` for new stock (gives, crafts, loot).

use bevy_ecs::prelude::*;

use crate::entity::{NetIds, held};
use crate::item::Item;
use crate::item::contents::{self, armor_slot_count, created_capacity};
use crate::truth::ItemDefinitions;
use crate::truth::item_container::ContainerKind;

/// `ItemManager.CreateByItemID(itemid, amount)` — a fresh uid, then `OnItemCreated`: the held
/// entity of a holdable item (not a `playerOnlyEntity`) and an `ItemModContainer`'s contents,
/// each taking an id in mod order.
pub fn create(world: &mut World, itemid: i32, amount: i32) -> Option<Item> {
    let def = world.resource::<ItemDefinitions>().get(itemid)?.clone();
    let uid = world.resource_mut::<NetIds>().take().0;
    let mut item = Item::new(uid, &def, amount, 0);
    on_item_created(world, &mut item);
    Some(item)
}

/// `ItemMod.OnItemCreated` of `item`'s mods: its held entity, contents and associated entity.
pub fn on_item_created(world: &mut World, item: &mut Item) {
    let Some(def) = world.resource::<ItemDefinitions>().get(item.itemid).cloned() else { return };
    let capacity = def.container.as_deref().and_then(created_capacity);
    let contents_first = def.container.as_deref().is_some_and(|c| c.before_entity);
    if contents_first {
        add_contents(world, item, capacity);
    }
    create_held(world, item);
    if !contents_first {
        add_contents(world, item, capacity);
    }
    crate::entity::associated::on_item_created(world, item);
}

/// The net ids one `def` takes: its own, its contents', its entities', a `playerOnlyEntity`'s once given to a player.
pub fn given_ids(def: &crate::truth::ItemDefinition) -> u64 {
    let contents = def.container.as_deref().and_then(created_capacity).is_some();
    let associated = def.associated.is_some_and(|a| a.auto_create);
    1 + u64::from(contents) + u64::from(def.held_entity.is_some()) + u64::from(associated)
}

/// `ItemModEntity.OnItemCreated`
fn create_held(world: &mut World, item: &mut Item) {
    let def = world.resource::<ItemDefinitions>().get(item.itemid);
    if let Some(prefab) = def.filter(|d| !d.player_only_entity).and_then(|d| d.held_entity) {
        item.held_entity = held::spawn(world, prefab, item.uid).0;
        item.ammo_count = crate::guns::magazine::item_ammo_count(world, item.held_entity);
    }
}

/// The entities of [`on_item_created`] for a split part that is in its container already; none twice.
pub fn create_missing_entities(world: &mut World, item: &mut Item) {
    if item.held_entity == 0 {
        create_held(world, item);
    }
    crate::entity::associated::on_item_created(world, item);
}

/// `Item.SplitItem` with the new item's [`on_item_created`].
pub fn split(world: &mut World, src: &mut Item, n: i32) -> Option<Item> {
    if n <= 0 || n >= src.amount {
        return None;
    }
    let uid = world.resource_mut::<NetIds>().take().0;
    let mut part = crate::item::give::split_item(world.resource::<ItemDefinitions>(), src, n, uid, None)?;
    on_item_created(world, &mut part);
    Some(part)
}

/// port: ItemModWorkbenchDefensive.ApplyToCraftedItem — `bonus` slots more than the item has, up to `MaxSlots`.
#[crate::probe::hit(vector = crate::deployable::farm::workbench_vector::apply_to_crafted_item)]
pub fn add_armor_slots(world: &mut World, item: &mut Item, bonus: i32) {
    let def = world.resource::<ItemDefinitions>().get(item.itemid);
    let Some(ContainerKind::ArmorSlot { max_slots, .. }) = def.and_then(|d| d.container.as_deref()).map(|c| &c.kind) else { return };
    let had = item.contents.as_ref().map_or(0, |c| c.capacity);
    let slots = (had + bonus).min(*max_slots);
    if slots > had {
        set_slot_amount(world, item, slots);
    }
}

/// port: ItemModContainerArmorSlot.SetSlotAmount
#[crate::probe::hit(vector = crate::deployable::farm::workbench_vector::set_slot_amount)]
pub fn set_slot_amount(world: &mut World, item: &mut Item, amount: i32) {
    match item.contents.as_mut() {
        Some(c) => c.capacity = amount,
        None => add_contents(world, item, Some(amount).filter(|&n| n != 0)),
    }
}

pub(crate) fn add_contents(world: &mut World, item: &mut Item, capacity: Option<i32>) {
    let Some(capacity) = capacity else { return };
    let container = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.container.as_deref());
    if container.is_some_and(|c| c.bait) {
        crate::weapons::fishing::set_allowed_items(world);
    }
    let uid = world.resource_mut::<NetIds>().take().0;
    let defs = world.resource::<ItemDefinitions>();
    let Some(def) = defs.get(item.itemid) else { return };
    item.contents = Some(Box::new(contents::create(def, defs, capacity, uid)));
}

/// port: Item.SetItemOwnership(BasePlayer,Translate.Phrase) — by the player's name; nothing
/// without a player. `phrase` = the phrase's token.
#[crate::probe::hit]
pub fn set_ownership_by(world: &mut World, item: &mut Item, player: Entity, phrase: &str) {
    let Some(name) = world.get::<crate::entity::player::Player>(player).map(|p| p.name.clone()) else {
        return;
    };
    let (uid, itemid) = (item.uid, item.itemid);
    crate::plugins::route::item_ownership(world, uid, itemid, player, phrase, || item.set_ownership(&name, phrase));
}

/// port: Item.OnVirginSpawn(BasePlayer) — `ItemModContainer.OnVirginItem`: each default
/// content created and moved in; an armour-slot item made by a player first rolls its slot count
/// (`Crafting_Quality` modifiers are not modelled: improve chance 0).
#[crate::probe::hit]
pub fn virgin_spawn(world: &mut World, item: &mut Item, crafted: bool) {
    let Some(c) = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.container.clone()) else {
        return;
    };
    if let ContainerKind::ArmorSlot { min_slots, max_slots, crafted_only } = c.kind {
        if !crafted && crafted_only {
            return;
        }
        let cap = if crafted {
            let roll = crate::rand::range(world, "ItemModContainerArmorSlot.GetRandomSlotCount", 0.0, 1.0);
            armor_slot_count(roll, 0.0, min_slots, max_slots)
        } else {
            0
        };
        if cap == 0 {
            return;
        }
        add_contents(world, item, Some(cap));
    }
    for (name, amount) in &c.default_contents {
        let Some(id) = world.resource::<ItemDefinitions>().by_name(name).map(|d| d.itemid) else {
            continue;
        };
        let Some(mut content) = create(world, id, *amount) else { continue };
        let limit = item.contents.as_deref().map_or(0, |c| c.max_stack_size);
        if limit > 0 && limit < content.amount {
            // Gotcha: MoveToContainer moves the part it splits off; the rest stays without a parent
            let Some(part) = split(world, &mut content, limit) else { continue };
            content = part;
        }
        let defs = world.resource::<ItemDefinitions>();
        if let Some(into) = item.contents.as_deref_mut() {
            _ = contents::move_into(into, defs, content);
        }
    }
}
