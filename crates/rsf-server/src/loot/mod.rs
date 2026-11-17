//! Loot: `LootContainer` inventories (restored from the save or rolled from loot.json), their
//! drops on death (barrels), the loot panel (`panel`), and pickups (`pickup`).

pub mod container_io;
pub mod deposit;
pub mod drone;
pub mod fill;
pub mod hackable;
pub mod nested;
pub mod panel;
pub mod pickup;
pub mod refresh;
pub mod swap;

use bevy_ecs::prelude::*;

use crate::entity::bounds::position;
use crate::entity::saved::Disk;
use crate::entity::{NetIds, Networkable, world_item};
use crate::item::container::Accept;
use crate::item::container_flags::NO_ITEM_INPUT;
use crate::item::{Item, ItemContainer};
use crate::rand;

const SPAWN_INTO: &str = "LootSpawn.SpawnIntoContainer";
const DROP_ITEMS: &str = "DropUtil.DropItems";
use crate::truth::loot::{LootSpawn, LootTables};
use crate::truth::{ItemDefinitions, Prefabs};
pub(crate) use fill::{apply_npc_loot, fill_loot};

/// `StorageContainer.inventory`.
#[derive(Component, Debug, Clone)]
pub struct LootInventory(pub ItemContainer);

/// `ShopFront.customerInventory`; the trade RPCs are not ported.
#[derive(Component, Debug, Clone)]
pub struct CustomerInventory(pub ItemContainer);

/// port: StorageContainer.ServerInit → CreateInventory + LootContainer.ServerInit — a saved
/// container keeps its contents (`isRestoringFromSave`); a new loot container rolls `SpawnLoot`.
/// `BlockPlayerItemInput` sets `NoItemInput`; the refresh countdown in `refresh`. Not yet:
/// `maxStackSize`, blocked items.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(info) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .filter(|p| p.is("StorageContainer"))
        .cloned()
    else {
        return;
    };
    let loot = info.is("LootContainer");
    let s = info.fields.storage.clone().unwrap_or_default();
    let flags = if loot && s.block_player_item_input {
        NO_ITEM_INPUT
    } else {
        0
    };
    let disk = world.entity_mut(e).take::<Disk>();
    let saved = disk
        .as_ref()
        .and_then(|d| d.0.storage_box.as_deref())
        .and_then(|b| b.contents.as_deref())
        .cloned();
    // StorageContainer.Load keeps the saved container's uid; ServerInit's CreateInventory(true)
    // takes a fresh one when the save had none.
    // ItemContainer.Load keeps the saved shape too (slots, flags): the dump's `inventorySlots`
    // misses the ovens' and workbenches' own (persist comparison, docs/server/PERSISTENCE.md).
    let mut c = match saved.as_ref().filter(|c| c.uid.0 != 0) {
        Some(p) => crate::persist::rehydrate::container(world, p, Accept::Any),
        None => {
            let uid = world.resource_mut::<NetIds>().take().0;
            let mut c = ItemContainer::server_initialize(uid, s.inventory_slots, flags, 0, Accept::Any);
            let defs = world.resource::<ItemDefinitions>();
            let allowed = info.fields.base.storage_allowed_items.iter();
            c.allowed_items = allowed.filter_map(|n| defs.by_name(n).map(|d| d.itemid)).collect();
            c
        }
    };
    if disk.is_none() && loot {
        if !crate::plugins::player_hooks::loot_spawn_init(world, e, &mut c) {
            let scope = refresh::draw_scope(world, e);
            rand::with_scope(world, scope, |w| spawn_loot(w, info.id, &mut c));
        }
        crate::clocks::refrigerate_food(world, e, &mut c);
    }
    world.entity_mut(e).insert(LootInventory(c));
    // port: ShopFront.ServerInit's `customerInventory` (never saved: a loaded one makes it anew).
    if info.is("ShopFront") {
        let uid = if disk.is_some() { crate::entity::id_pins::take_for_loaded(world) } else { world.resource_mut::<NetIds>().take().0 };
        let c = ItemContainer::server_initialize(uid, s.inventory_slots, 0, 0, Accept::Any);
        world.entity_mut(e).insert(CustomerInventory(c));
    }
    match (&disk, loot) {
        (Some(d), true) => refresh::load(world, e, &d.0),
        (None, true) => refresh::after_spawn_loot(world, e),
        _ => {}
    }
}

/// port: LootContainer.SpawnLoot → PopulateLoot (FillLoot + GenerateScrap). An NPC's
/// `ApplyLoot` rolls its `LootSpawnSlots` the same way (`npc::corpse`).
#[crate::probe::hit]
pub(crate) fn spawn_loot(world: &mut World, prefab: u32, c: &mut ItemContainer) {
    let Some(t) = world.resource::<LootTables>().0.get(&prefab).cloned() else {
        return;
    };
    fill_loot(world, &t, c, "LootContainer.PopulateLoot");
    if t.found_condition {
        roll_found_conditions(world, c);
    }
    if t.scrap_amount > 0
        && let Some(item) = create(world, "scrap", t.scrap_amount)
    {
        move_or_remove(world, c, item);
    }
}

/// PopulateLoot's ROADSIDE / TOWN part: each item with a condition (`itemList` order) at a
/// `foundCondition` fraction of its max.
fn roll_found_conditions(world: &mut World, c: &mut ItemContainer) {
    for item in &mut c.items {
        let Some((_, max)) = item.condition else { continue };
        let Some((lo, hi)) = world.resource::<ItemDefinitions>().get(item.itemid).map(|d| d.found_condition) else { continue };
        let f = rand::range(world, "LootContainer.PopulateLoot", lo, hi);
        item.condition = Some((f * max, max));
    }
}

/// port: LootSpawn.SpawnIntoContainer — a weighted sub-category (`1 + extraSpawns` times),
/// else each ranged item in stacks (the tree comes era-filtered: `truth::loot`); no game-mode
/// weights or blueprints (TODO).
#[crate::probe::hit]
pub(super) fn spawn_into(world: &mut World, spawn: &LootSpawn, c: &mut ItemContainer) {
    if !spawn.sub.is_empty() {
        let mut total: i32 = spawn.sub.iter().map(|s| s.0).sum();
        let r = rand::range_int_as(world, SPAWN_INTO, "LootSpawn.SubCategoryIntoContainer", 0, total);
        for (weight, extra, cat) in &spawn.sub {
            total -= weight;
            if r >= total {
                for _ in 0..1 + extra {
                    spawn_into(world, cat, c);
                }
                return;
            }
        }
        return;
    }
    for ri in &spawn.items {
        let mut n = if ri.max_amount > ri.amount {
            rand::range_as(world, SPAWN_INTO, "ItemAmountRanged.GetAmount", ri.amount, ri.max_amount) as i32
        } else {
            ri.amount as i32
        };
        let Some(stack) = world
            .resource::<ItemDefinitions>()
            .by_name(&ri.item)
            .map(|d| d.stackable)
        else {
            continue;
        };
        let stack = if c.max_stack_size > 0 {
            stack.min(c.max_stack_size)
        } else {
            stack
        };
        let mut tries = 0;
        while n > 0 && tries < 20 {
            tries += 1;
            let Some(item) = create(world, &ri.item, n.min(stack).max(1)) else {
                break;
            };
            n -= item.amount;
            move_or_remove(world, c, item);
        }
    }
}

/// `ItemManager.CreateByName` (`OnItemCreated`: held entity, contents) then `OnVirginSpawn`.
fn create(world: &mut World, shortname: &str, amount: i32) -> Option<Item> {
    let itemid = world.resource::<ItemDefinitions>().by_name(shortname)?.itemid;
    let mut item = crate::item_create::create(world, itemid, amount)?;
    crate::item_create::virgin_spawn(world, &mut item, false);
    Some(item)
}

/// `Item.MoveToContainer(container)` for a loose item: onto the highest-slot stack of the same
/// item with room (again for the rest, as vanilla recurses; ownership migrates), else the first
/// free slot; the rest comes back when neither. `move_to_with`: for a container borrowed from
/// the world.
pub(crate) fn move_to(world: &World, c: &mut ItemContainer, item: Item) -> Option<Item> {
    move_to_with(world.resource::<ItemDefinitions>(), c, item)
}
pub(crate) fn move_to_with(defs: &ItemDefinitions, c: &mut ItemContainer, item: Item) -> Option<Item> {
    match place(defs, c, item) {
        Placed::Inserted | Placed::Stacked(_) => None,
        Placed::Rest(rest) => Some(rest),
    }
}

/// Where `move_to` put an item: a fully stacked item is spent (vanilla `Remove`s it).
enum Placed {
    Inserted,
    Stacked(Item),
    Rest(Item),
}

fn place(defs: &ItemDefinitions, c: &mut ItemContainer, mut item: Item) -> Placed {
    let max = c.max_stackable(&item);
    while let Some(s) = c
        .items
        .iter_mut()
        .filter(|s| s.amount < max && s.can_stack(defs, max, &item))
        .max_by_key(|s| s.position)
    {
        let n = (max - s.amount).min(item.amount);
        s.amount += n;
        item.amount -= n;
        item.migrate_ownership(s, n);
        c.dirty = true;
        if item.amount == 0 {
            return Placed::Stacked(item);
        }
    }
    if !c.can_accept_item(defs, &item, -1) {
        return Placed::Rest(item);
    }
    item.position = -1;
    c.insert(item).map_or_else(Placed::Rest, |_| Placed::Inserted)
}

/// `MoveToContainer` or else `Item.Remove` (its held entity killed); a fully stacked item is
/// removed too. `false`: `MoveToContainer` failed.
pub(crate) fn move_or_remove(world: &mut World, c: &mut ItemContainer, item: Item) -> bool {
    let (gone, moved) = match place(world.resource::<ItemDefinitions>(), c, item) {
        Placed::Inserted => return true,
        Placed::Stacked(gone) => (gone, true),
        Placed::Rest(gone) => (gone, false),
    };
    crate::building::pay::remove_item(world, &gone);
    moved
}

/// port: StorageContainer.GetDropPosition / GetDropVelocity — the prefab's `dropPosition` in
/// world space, and the same vector rotated as the velocity (vanilla reuses `dropPosition`; a
/// static container inherits no velocity).
#[crate::probe::hit]
pub fn drop_point(world: &World, e: Entity) -> (rsf_physics::Vec3, rsf_physics::Vec3) {
    let local = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.storage.as_ref().map(|s| s.drop_position))
        .unwrap_or([0.0; 3]);
    let tf = world.get::<crate::entity::Transform>(e).copied().unwrap_or_default();
    let q = crate::building::geom::euler(tf.rotation.into());
    let v = crate::building::geom::rot(q, rsf_physics::v3(local[0], local[1], local[2]));
    (rsf_physics::Vec3::from(tf.position) + v, v)
}

/// port: StorageContainer.DoServerDestroy — `Pool.Free(inventory)`: each item still in it
/// removed (`Item.Remove`: its held entity killed).
#[crate::probe::hit]
pub fn on_destroy(world: &mut World, e: Entity) {
    let Some(LootInventory(c)) = world.entity_mut(e).take::<LootInventory>() else { return };
    for item in &c.items {
        crate::building::pay::remove_item(world, item);
    }
}

/// port: StorageContainer.OnDied → DropItems: a `LootContainer` (`ShouldDropItemsIndividually`)
/// or a single item goes through DropUtil.DropItems (`server.dropitems`) — each item at the drop
/// position (+1 m, ±0.25 m), falling from rest (the throw's draws are not made); more items go
/// into an `item_drop` at `GetDropPosition` (`combat::drop_container`).
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity, _initiator: Option<Entity>) {
    let info = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .cloned();
    let storage = info.as_ref().and_then(|p| p.fields.storage.clone());
    let drops = storage.as_ref().is_some_and(|s| s.drops_loot);
    let Some(LootInventory(c)) = world.entity_mut(e).take::<LootInventory>() else {
        return;
    };
    if !drops {
        return;
    }
    let individually = info.is_some_and(|p| p.is("LootContainer"));
    if !individually && c.items.len() > 1 {
        let (at, _) = drop_point(world, e);
        let rot = world.get::<crate::entity::Transform>(e).map(|t| t.rotation).unwrap_or_default();
        crate::combat::drop_container::drop(world, c, at.into(), rot);
        return;
    }
    let at = position(world, e).unwrap_or_default();
    for item in c.items {
        let _ = rand::range_int(world, DROP_ITEMS, 0, 2);
        let dx = rand::range(world, DROP_ITEMS, -0.25, 0.25);
        let dz = rand::range(world, DROP_ITEMS, -0.25, 0.25);
        let p = at + rsf_physics::v3(dx, 1.0, dz);
        world_item::drop(world, item, p.into());
    }
}
