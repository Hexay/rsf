//! Loot: `LootContainer` inventories (restored from the save or rolled from loot.json), their
//! drops on death (barrels), the loot panel (`panel`), and pickups (`pickup`).

pub mod deposit;
pub mod panel;
pub mod pickup;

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

/// `StorageContainer.inventory`.
#[derive(Component, Debug, Clone)]
pub struct LootInventory(pub ItemContainer);

/// port: StorageContainer.ServerInit → CreateInventory + LootContainer.ServerInit — a saved
/// container keeps its contents (`isRestoringFromSave`); a new loot container rolls `SpawnLoot`.
/// `BlockPlayerItemInput` sets `NoItemInput`. Not yet: the refresh timer
/// (`minSecondsBetweenRefresh`), `maxStackSize`, allowed/blocked items.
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
            ItemContainer::server_initialize(uid, s.inventory_slots, flags, 0, Accept::Any)
        }
    };
    if disk.is_none() && loot {
        spawn_loot(world, info.id, &mut c);
    }
    world.entity_mut(e).insert(LootInventory(c));
}

/// port: LootContainer.SpawnLoot → PopulateLoot (FillLoot + GenerateScrap).
fn spawn_loot(world: &mut World, prefab: u32, c: &mut ItemContainer) {
    let Some(t) = world.resource::<LootTables>().0.get(&prefab).cloned() else {
        return;
    };
    if !t.slots.is_empty() {
        for slot in &t.slots {
            for _ in 0..slot.number_to_spawn {
                if rand::range(world, "LootContainer.PopulateLoot", 0.0, 1.0) <= slot.probability {
                    spawn_into(world, &slot.definition, c);
                }
            }
        }
    } else if let Some(d) = &t.definition {
        for _ in 0..t.max_definitions_to_spawn {
            spawn_into(world, d, c);
        }
    }
    if t.scrap_amount > 0
        && let Some(item) = create(world, "scrap", t.scrap_amount)
    {
        move_to(world, c, item);
    }
}

/// port: LootSpawn.SpawnIntoContainer — a weighted sub-category (`1 + extraSpawns` times),
/// else each ranged item in stacks; no era/game-mode filters or blueprints (TODO).
fn spawn_into(world: &mut World, spawn: &LootSpawn, c: &mut ItemContainer) {
    if !spawn.sub.is_empty() {
        let mut total: i32 = spawn.sub.iter().map(|s| s.0).sum();
        let r = rand::range_int(world, SPAWN_INTO, 0, total);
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
            rand::range(world, SPAWN_INTO, ri.amount, ri.max_amount) as i32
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
            move_to(world, c, item);
        }
    }
}

/// `ItemManager.CreateByName`. TODO `OnItemCreated`'s held entity and contents and
/// `OnVirginSpawn` (`item_create`): each takes a net id, shifting every later spawn's.
fn create(world: &mut World, shortname: &str, amount: i32) -> Option<Item> {
    let def = world
        .resource::<ItemDefinitions>()
        .by_name(shortname)?
        .clone();
    let uid = world.resource_mut::<NetIds>().take().0;
    Some(Item::new(uid, &def, amount, 0))
}

/// `Item.MoveToContainer(container)` for a loose item: onto a stack of the same item with room,
/// else the first free slot; dropped (removed) when neither.
pub(crate) fn move_to(world: &World, c: &mut ItemContainer, mut item: Item) {
    let max = c.max_stackable(&item);
    for s in c
        .items
        .iter_mut()
        .filter(|s| s.itemid == item.itemid && s.amount < max)
    {
        let n = (max - s.amount).min(item.amount);
        s.amount += n;
        item.amount -= n;
        if item.amount == 0 {
            c.dirty = true;
            return;
        }
    }
    let defs = world.resource::<ItemDefinitions>();
    if c.can_accept_item(defs, &item, -1) {
        item.position = -1;
        _ = c.insert(item);
    }
}

/// port: StorageContainer.OnDied → DropItems: a `LootContainer` (`ShouldDropItemsIndividually`)
/// or a single item goes through DropUtil.DropItems (`server.dropitems`) — each item at the drop
/// position (+1 m, ±0.25 m), falling from rest (the throw's draws are not made); more items go
/// into an `item_drop` at `GetDropPosition` (`combat::drop_container`).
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
        let local = storage.map_or([0.0; 3], |s| s.drop_position);
        let tf = world.get::<crate::entity::Transform>(e).copied().unwrap_or_default();
        let q = crate::building::geom::euler(tf.rotation.into());
        let at = rsf_physics::Vec3::from(tf.position) + crate::building::geom::rot(q, rsf_physics::v3(local[0], local[1], local[2]));
        crate::combat::drop_container::drop(world, c.items, c.volume, at.into(), tf.rotation);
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
