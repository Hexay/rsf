//! `ItemModEntity.OnParentChanged` for items entering, leaving or moving within a player's
//! inventory: a `playerOnlyEntity` item (planners, deployables) has a held entity only while a
//! player holds it — killed when it leaves a container, created again when it lands in one.

use bevy_ecs::prelude::*;

use rsf_physics::Vec3;

use super::held::{attach_to_entity, clear_owner_player, set_owner_player, spawn};
use super::inventory::PlayerInventory;
use super::{NetId, NetIndex, kill};
use crate::item::Item;
use crate::loot::nested;
use crate::truth::items::def_flags;
use crate::truth::{ItemDefinitions, StringPool};

fn player_only(world: &World, itemid: i32) -> bool {
    world
        .resource::<ItemDefinitions>()
        .get(itemid)
        .is_some_and(|d| d.player_only_entity)
}

/// port: ItemModEntity.OnParentChanged with the player as owner — a player-only item without a
/// held entity creates one (`CreateEntity`); then `ParentToPlayer` → SetOwnerPlayer.
#[crate::probe::hit]
pub fn on_given_to_player(world: &mut World, player: Entity, item_uid: u64) {
    let Some((itemid, held)) = item_of(world, player, item_uid).map(|i| (i.itemid, i.held_entity)) else {
        return;
    };
    let mut held = held;
    if player_only(world, itemid) && nested_in_item(world, player, item_uid) {
        left_container(world, player, item_uid);
        held = 0;
    } else if held == 0 && player_only(world, itemid) {
        let Some(prefab) = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.held_entity) else {
            return;
        };
        super::holster::watch_added(world, player);
        held = spawn(world, prefab, item_uid).0;
        set_held_entity(world, player, item_uid, held);
    }
    let onto = parent_item(world, player, item_uid);
    if let Some(gun) = &onto {
        parent_to_parent(world, player, gun, itemid, NetId(held));
    } else if held != 0 {
        set_owner_player(world, NetId(held), player);
    }
    if let Some(item) = item_of(world, player, item_uid).cloned() {
        let onto_entity = onto.as_ref().map_or(Some(player), |i| super::associated::entity_inside(world, item.itemid, i, Some(player)));
        super::associated::update_parent(world, &item, onto_entity);
        match onto {
            Some(gun) => crate::persist::held_saving::set_mod_parent(world, &gun),
            None => crate::persist::held_saving::set_parent(world, &item, Some(player)),
        }
    }
}

/// [`on_given_to_player`] of a whole item out of another container: `RemoveFromContainer`'s OnParentChanged first leaves its
/// associated entity without a parent, and its held entity off the looted player.
pub fn on_taken_to_player(world: &mut World, player: Entity, item_uid: u64) {
    if let Some(item) = item_of(world, player, item_uid).cloned() {
        if on_a_player(world, NetId(item.held_entity)) {
            left_container(world, player, item_uid);
        } else {
            on_left_loot(world, &item);
        }
    }
    on_given_to_player(world, player, item_uid);
}

fn on_a_player(world: &World, held: NetId) -> bool {
    let of = |id: NetId| world.resource::<NetIndex>().0.get(&id).copied();
    let owner = of(held).and_then(|e| world.get::<super::held::Held>(e)?.owner);
    owner.and_then(of).is_some_and(|o| world.get::<super::player::Player>(o).is_some())
}

fn item_of(world: &World, player: Entity, uid: u64) -> Option<&Item> {
    nested::item(&world.get::<PlayerInventory>(player)?.containers, uid)
}

fn set_held_entity(world: &mut World, player: Entity, uid: u64, held: u64) {
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
        && let Some(i) = nested::item_mut(&mut inv.containers, uid)
    {
        i.held_entity = held;
    }
}

/// `Item.GetOwnerPlayer` is null: only the player's own three containers have a `playerOwner`, not a worn backpack's.
fn nested_in_item(world: &World, player: Entity, uid: u64) -> bool {
    let Some(inv) = world.get::<PlayerInventory>(player) else { return false };
    !inv.containers.0.iter().any(|c| c.items.iter().any(|i| i.uid == uid))
}

/// `item.parentItem`, but for a backpack (`ParentToParent` returns false there).
fn parent_item(world: &World, player: Entity, uid: u64) -> Option<Item> {
    let cs = &world.get::<PlayerInventory>(player)?.containers;
    let i = nested::owner(cs, nested::parent(cs, uid)?.uid)?;
    let backpack = world.resource::<ItemDefinitions>().get(i.itemid).is_some_and(|d| d.has_flag(def_flags::BACKPACK));
    (!backpack).then(|| i.clone())
}

/// `StringPool.Get(ItemModEntity.defaultBone)`, 0 for none.
pub fn default_bone(world: &World, itemid: i32) -> u32 {
    let bone = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.default_bone.as_deref());
    bone.map_or(0, |b| world.resource::<StringPool>().get(b))
}

/// port: ItemModEntity.ParentToParent of `item` inside `onto` (a gun in a box), networked; not
/// inside a backpack.
#[crate::probe::hit]
pub fn parent_to_item(world: &mut World, onto: &Item, item: &Item) {
    if world.resource::<ItemDefinitions>().get(onto.itemid).is_some_and(|d| d.has_flag(def_flags::BACKPACK)) {
        return;
    }
    let of = |id: u64| world.resource::<NetIndex>().0.get(&NetId(id)).copied();
    if let (Some(e), Some(parent)) = (of(item.held_entity), of(onto.held_entity)) {
        let bone = default_bone(world, item.itemid);
        attach_to_entity(world, e, parent, bone);
    }
}

/// [`parent_to_item`] on a player, then
/// `ItemModSound.OnParentChanged` (the attach sound of a mod put on a weapon).
/// TODO(exact): a parent item without a held entity leaves the mod's in Limbo.
fn parent_to_parent(world: &mut World, player: Entity, onto: &Item, itemid: i32, held: NetId) {
    let of = |id: NetId| world.resource::<NetIndex>().0.get(&id).copied();
    if let (Some(e), Some(parent)) = (of(held), of(NetId(onto.held_entity))) {
        let bone = default_bone(world, itemid);
        attach_to_entity(world, e, parent, bone);
    }
    let defs = world.resource::<ItemDefinitions>();
    let on_weapon = defs.get(onto.itemid).is_some_and(|d| d.category == "Weapon");
    if let Some(path) = defs.get(itemid).filter(|_| on_weapon).and_then(|d| d.attach_effect.clone())
        && !super::hierarchy_port::is_npc(world, player)
    {
        crate::combat::effects::run_on(world, &path, player, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
}

/// port: Item.SplitItem's new item into the player's inventory — `ItemManager.Create`
/// (OnItemCreated: a held entity unless `playerOnlyEntity`, a tape's entity), then
/// `MoveToContainer` (OnParentChanged, which creates a player-only one).
/// TODO(exact): a part that merged into a stack is not created and removed.
#[crate::probe::hit]
pub fn on_split_to_player(world: &mut World, player: Entity, item_uid: u64) {
    if let Some(mut part) = item_of(world, player, item_uid).cloned() {
        crate::item_create::create_missing_entities(world, &mut part);
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
            && let Some(i) = nested::item_mut(&mut inv.containers, item_uid)
        {
            *i = part;
        }
    }
    on_given_to_player(world, player, item_uid);
}

/// port: ItemModEntity.OnParentChanged without an owner (`RemoveFromContainer`) — a
/// player-only item's held entity is killed, any other is unparented (ClearOwnerPlayer); then
/// the associated entity's `UpdateParent` (later in `itemMods`).
#[crate::probe::hit]
pub fn on_left_player(world: &mut World, item: &mut Item) {
    release_held(world, item);
    super::associated::update_parent(world, item, None);
}

/// `on_left_player`'s ItemModEntity half.
pub fn release_held(world: &mut World, item: &mut Item) {
    let id = NetId(item.held_entity);
    if id.0 != 0 && player_only(world, item.itemid) {
        if let Some(&e) = world.resource::<NetIndex>().0.get(&id) {
            kill::kill(world, e);
        }
        item.held_entity = 0;
    } else if id.0 != 0 {
        clear_owner_player(world, id);
    }
}

/// port: Item.MoveToContainer from the player into a loot container — `on_left_player`, then
/// `SetParent(container)`'s OnParentChanged: the associated entity follows the item to the
/// container's `entityOwner` (`box`; `None` for a container nested in an item).
#[crate::probe::hit]
pub fn on_entered_loot(world: &mut World, item: &mut Item, owner: Option<Entity>) {
    on_left_player(world, item);
    on_put_in_loot(world, item, owner);
}

/// `on_entered_loot`'s second half, for an item already off the player.
pub fn on_put_in_loot(world: &mut World, item: &Item, owner: Option<Entity>) {
    if owner.is_some() {
        super::associated::update_parent(world, item, owner);
    }
    crate::persist::held_saving::set_parent(world, item, owner);
}

/// port: Item.RemoveFromContainer out of a loot container — OnParentChanged without an owner: the
/// associated entity is unparented. Its held entity already is, limited and disabled.
#[crate::probe::hit]
pub fn on_left_loot(world: &mut World, item: &Item) {
    super::associated::update_parent(world, item, None);
}

/// port: Item.MoveToContainer across the player's containers — `RemoveFromContainer` then
/// `SetParent(newcontainer)`: OnParentChanged without, then with the owner.
#[crate::probe::hit]
pub fn moved_within_player(world: &mut World, player: Entity, item_uid: u64) {
    left_container(world, player, item_uid);
    on_given_to_player(world, player, item_uid);
}

/// `Item.MoveToContainer`'s swap: the moved item (`items`' last) leaves first, then the
/// displaced one; that one lands first.
pub fn swapped_within_player(world: &mut World, player: Entity, items: &[u64]) {
    items.iter().rev().for_each(|&i| left_container(world, player, i));
    items.iter().for_each(|&i| on_given_to_player(world, player, i));
}

fn left_container(world: &mut World, player: Entity, item_uid: u64) {
    let Some(mut item) = item_of(world, player, item_uid).cloned() else {
        return;
    };
    on_left_player(world, &mut item);
    set_held_entity(world, player, item_uid, item.held_entity);
}
