//! Loot: `LootContainer` inventories (restored from the save or rolled from loot.json), their
//! drops on death (barrels), the loot panel (`panel`), and pickups (`pickup`).

pub mod component_take;
pub mod container_io;
pub mod deposit;
pub mod drone;
pub mod fill;
pub mod hackable;
pub mod nested;
pub mod panel;
pub mod pickup;
mod place;
pub mod refresh;
mod refresh_vector;
pub mod swap;
pub mod unsaved_held;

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
use crate::truth::loot::{LootSpawn, LootTable, LootTables};
use crate::truth::{ItemDefinitions, Prefabs};
pub(crate) use fill::{apply_npc_loot, fill_loot};
pub use place::{move_or_remove, move_to, move_to_gated};
pub(crate) use place::move_to_with;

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
            let rest = rand::with_scope(world, scope, |w| spawn_loot(w, info.id, &mut c));
            drop_overflow(world, e, rest);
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
/// `ApplyLoot` rolls its `LootSpawnSlots` the same way (`npc::corpse`). Returns the scrap that
/// found no room: GenerateScrap drops it at the container ([`drop_overflow`]).
#[crate::probe::hit]
pub(crate) fn spawn_loot(world: &mut World, prefab: u32, c: &mut ItemContainer) -> Option<Item> {
    let t = world.resource::<LootTables>().0.get(&prefab).cloned()?;
    fill_loot(world, &t, c, "LootContainer.PopulateLoot");
    if t.found_condition {
        roll_found_conditions(world, c);
    }
    generate_scrap(world, &t, c)
}

/// port: LootContainer.GenerateScrap — `scrapAmount` into the container; the rest is returned
/// for [`drop_overflow`].
#[crate::probe::hit(vector = refresh_vector::generate_scrap)]
fn generate_scrap(world: &mut World, t: &LootTable, c: &mut ItemContainer) -> Option<Item> {
    if t.scrap_amount <= 0 {
        return None;
    }
    let item = create(world, "scrap", t.scrap_amount)?;
    place::move_or_rest(world, c, item)
}

/// GenerateScrap's `item.Drop(transform.position, GetInheritedDropVelocity())` for `e`'s scrap
/// that did not fit. TODO: the inherited velocity of a moving parent (static containers: zero).
pub(crate) fn drop_overflow(world: &mut World, e: Entity, rest: Option<Item>) {
    let Some(item) = rest else { return };
    let (pos, _) = crate::entity::bounds::world_frame(world, e);
    world_item::drop(world, item, pos.into());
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
            move_or_remove(world, None, c, item);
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

/// port: StorageContainer.GetDropPosition — the prefab's `dropPosition` in
/// world space, and the same vector rotated as the velocity (vanilla reuses `dropPosition`; a
/// static container inherits no velocity).
/// port: StorageContainer.GetDropVelocity
#[crate::probe::hit]
pub fn drop_point(world: &World, e: Entity) -> (rsf_physics::Vec3, rsf_physics::Vec3) {
    let local = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.storage.as_ref().map(|s| s.drop_position))
        .unwrap_or([0.0; 3]);
    let local = rsf_physics::v3(local[0], local[1], local[2]);
    if crate::entity::bounds::parent_entity(world, e).is_some() {
        let (p, q) = crate::entity::bounds::world_frame(world, e);
        let v = crate::math::unity::rotate(q, local);
        return (p + v, v);
    }
    let tf = world.get::<crate::entity::Transform>(e).copied().unwrap_or_default();
    let q = crate::building::geom::euler(tf.rotation.into());
    let v = crate::building::geom::rot(q, local);
    (rsf_physics::Vec3::from(tf.position) + v, v)
}

/// `transform.rotation` (euler) of `e`, in world space.
fn world_euler(world: &World, e: Entity) -> crate::math::Vec3 {
    if crate::entity::bounds::parent_entity(world, e).is_none() {
        return world.get::<crate::entity::Transform>(e).map(|t| t.rotation).unwrap_or_default();
    }
    crate::math::unity::euler_angles(crate::entity::bounds::world_frame(world, e).1).into()
}

/// port: StorageContainer.DoServerDestroy — `Pool.Free(inventory)`: each item still in it
/// removed (`Item.Remove`: its held entity killed).
/// port: ContainerIOEntity.DoServerDestroy — the same free (a liquid slot holds no entity).
#[crate::probe::hit]
pub fn on_destroy(world: &mut World, e: Entity) {
    unsaved_held::kill(world, e);
    let Some(LootInventory(c)) = world.entity_mut(e).take::<LootInventory>() else { return };
    for item in &c.items {
        crate::building::pay::remove_item(world, item);
    }
}

/// port: StorageContainer.OnDied → DropItems (see [`drop_items`]).
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity, _initiator: Option<Entity>) {
    drop_items(world, e);
}

/// port: StorageContainer.DropItems — a `LootContainer` (`ShouldDropItemsIndividually`) or a
/// single item (not `dropFloats`) goes through DropUtil.DropItems (`server.dropitems`,
/// OnContainerDropItems): each item
/// at the drop position (+1 m, ±0.25 m), falling from rest (the throw's draws are not made); else
/// an `item_drop` (`item_drop_buoyant` with `dropFloats`) at `GetDropPosition`.
#[crate::probe::hit]
pub fn drop_items(world: &mut World, e: Entity) {
    let info = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .cloned();
    let storage = info.as_ref().and_then(|p| p.fields.storage.clone());
    let drops = storage.as_ref().is_some_and(|s| s.drops_loot);
    let count = world.get::<LootInventory>(e).map_or(0, |l| l.0.items.len());
    let floats = storage.as_ref().is_some_and(|s| s.drop_floats);
    let single = info.is_some_and(|p| p.is("LootContainer")) || (count <= 1 && !floats);
    // A skipped drop leaves the items for DoServerDestroy (`on_destroy`).
    if drops && single && count > 0 && crate::plugins::combat_hooks::container_drop_items(world, e) {
        return;
    }
    let Some(LootInventory(c)) = world.entity_mut(e).take::<LootInventory>() else {
        return;
    };
    if !drops {
        return;
    }
    if !single {
        use crate::combat::drop_container::{ITEM_DROP_BUOYANT, drop, drop_as};
        let (at, _) = drop_point(world, e);
        let rot = world_euler(world, e);
        if floats {
            drop_as(world, ITEM_DROP_BUOYANT, vec![c], (at.into(), rot), Default::default());
        } else {
            drop(world, c, at.into(), rot);
        }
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
