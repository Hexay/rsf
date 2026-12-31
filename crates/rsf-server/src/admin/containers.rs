//! `global.fillcontainer[_radius]` and `global.clearcontainer[_radius]`: the container an admin looks at, or those
//! around; `global.fillinventory`: their own.

use bevy_ecs::prelude::*;

use super::caller;
use crate::conn::admin_entity::to_string;
use crate::console::Arg;
use crate::deployable::ctx::is;
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::{BELT, MAIN, MoveOpts, Moving};
use crate::item::{Item, ItemContainer};
use crate::loot::source;
use crate::truth::ItemDefinitions;

const LOOK_MASK: i32 = 1_084_293_377;
const LOOK_RANGE: f32 = 6.0;
const NO_PLAYER: &str = "Must be called from a player!";
const NOT_A_CONTAINER: &str = "Not looking at a container.";
/// `ItemContainer.ContentsType.Liquid`.
const LIQUID: i32 = 2;
/// `ItemCategory`.
const CATEGORIES: [&str; 18] = [
    "Weapon", "Construction", "Items", "Resources", "Attire", "Tool", "Medical", "Food", "Ammunition", "Traps", "Misc", "All", "Common", "Component",
    "Search", "Favourite", "Electrical", "Fun",
];

/// The category argument: `None` without one. TODO(exact): a comma list, which `Enum.TryParse` combines.
fn category(text: &str) -> Result<Option<&'static str>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    let named = CATEGORIES.iter().find(|c| c.eq_ignore_ascii_case(text.trim()));
    named.map(|c| Some(*c)).ok_or_else(|| format!("'{text}' is not a valid item category!"))
}

fn is_container(world: &World, e: Entity) -> bool {
    ["StorageContainer", "ContainerIOEntity", "IndustrialCrafter"].iter().any(|t| is(world, e, t)) && source::get(world, None, e).is_some()
}

/// The `IItemContainerEntity` along the caller's `HeadRay`.
fn looked_at(world: &World, player: Entity) -> Option<Entity> {
    let (origin, dir) = crate::entity::player_eyes::head_ray(world, player);
    let hit = crate::physics::game_port::trace_realm(world, origin, dir, 0.0, LOOK_RANGE, LOOK_MASK, None)?;
    crate::building::vis::entity_of(world, hit.owner).filter(|&e| is_container(world, e))
}

/// `RunInRadius<BaseCombatEntity>` around the caller, its containers.
fn around(world: &World, player: Entity, radius: i32) -> Vec<Entity> {
    crate::conn::admin_entid::in_radius(world, player, radius as f32, LOOK_MASK).into_iter().filter(|&e| is_container(world, e)).collect() // as-ok: at most 50
}

/// port: ItemContainer.Clear
#[crate::probe::hit]
pub fn clear(world: &mut World, c: &mut ItemContainer) {
    let items = std::mem::take(&mut c.items);
    c.dirty |= !items.is_empty();
    for item in &items {
        crate::building::pay::remove_item(world, item);
    }
}

/// `f` on `e`'s inventory, then what the entity does about a change. TODO(exact): the `onItemAddedRemoved` of the
/// classes `loot::deposit` runs by item (planter fertilizer, workbench upgrades, beehive).
pub fn with_inventory<T>(world: &mut World, e: Entity, f: impl FnOnce(&mut World, &mut ItemContainer) -> T) -> Option<T> {
    let mut c = source::get(world, None, e)?.clone();
    let out = f(world, &mut c);
    source::set(world, None, e, c);
    crate::deployable::on_inventory_dirty(world, e);
    crate::item::removes::do_removes(world);
    Some(out)
}

/// What FillContainerInternal picks from: (item, a full stack).
fn fitting(world: &World, category: Option<&str>) -> Vec<(i32, i32)> {
    let wanted = |d: &&crate::truth::ItemDefinition| !d.hidden && category.is_none_or(|c| d.category == c) && d.item_type != LIQUID;
    world.resource::<ItemDefinitions>().iter().filter(wanted).map(|d| (d.itemid, d.stackable)).collect()
}

/// A full stack of one of `list`, spawned by `player`.
fn random_item(world: &mut World, list: &[(i32, i32)], player: Entity) -> Option<Item> {
    if list.is_empty() {
        return None;
    }
    let i = crate::rand::range_int(world, "Admin.FillContainerInternal", 0, list.len() as i32); // as-ok: an item count
    let (itemid, amount) = *list.get(usize::try_from(i).ok()?)?;
    let mut item = crate::item_create::create(world, itemid, amount)?;
    crate::item_create::virgin_spawn(world, &mut item, false);
    crate::item_create::set_ownership_by(world, &mut item, player, crate::item::OWNERSHIP_SPAWNED);
    Some(item)
}

/// port: ConVar.Admin.FillContainerInternal — `None`: no item fits the category, on which vanilla throws after its Clear.
#[crate::probe::hit]
fn fill(world: &mut World, e: Entity, category: Option<&str>, player: Entity) -> Option<bool> {
    let list = fitting(world, category);
    with_inventory(world, e, |world, c| {
        clear(world, c);
        let mut all = true;
        for _ in 0..c.capacity {
            let item = random_item(world, &list, player)?;
            all &= crate::loot::move_or_remove(world, Some(e), c, item);
        }
        Some(all)
    })?
}

/// FillContainerInternal on the player's own container `to`.
fn fill_own(world: &mut World, player: Entity, to: usize, category: Option<&str>) -> Option<()> {
    let list = fitting(world, category);
    let mut c = world.get::<PlayerInventory>(player)?.containers.0[to].clone();
    clear(world, &mut c);
    let capacity = c.capacity;
    world.get_mut::<PlayerInventory>(player)?.containers.0[to] = c;
    for _ in 0..capacity {
        let item = random_item(world, &list, player)?;
        let placed = crate::gather::give::place(world, player, item, |cs, defs, item| {
            cs.move_to_container(defs, Moving::Loose(item), to, -1, MoveOpts::default()).map(drop)
        });
        if let Err(item) = placed {
            crate::building::pay::remove_item(world, &item);
        }
    }
    Some(())
}

/// port: ConVar.Admin.fillInventory
#[crate::probe::hit]
pub fn fill_inventory(world: &mut World, arg: &Arg) -> String {
    let Some(player) = caller(world, arg) else { return NO_PLAYER.into() };
    let category = match category(arg.args.get(0)) {
        Ok(c) => c,
        Err(reply) => return reply,
    };
    // with nothing in the category the first one throws
    let _ = fill_own(world, player, BELT, category).and_then(|()| fill_own(world, player, MAIN, category));
    String::new()
}

/// port: ConVar.Admin.fillContainer
#[crate::probe::hit]
pub fn fill_container(world: &mut World, arg: &Arg) -> String {
    let Some(player) = caller(world, arg) else { return NO_PLAYER.into() };
    let category = match category(arg.args.get(0)) {
        Ok(c) => c,
        Err(reply) => return reply,
    };
    let Some(e) = looked_at(world, player) else { return NOT_A_CONTAINER.into() };
    fill(world, e, category, player).map_or_else(String::new, |all| filled(world, e, all))
}

fn filled(world: &mut World, e: Entity, all: bool) -> String {
    let name = to_string(world, e);
    if all { format!("Filled {name}.") } else { format!("Tried to fill {name}, but it couldn't accept some or all of the items.") }
}

/// port: ConVar.Admin.fillContainer_radius
#[crate::probe::hit]
pub fn fill_container_radius(world: &mut World, arg: &Arg) -> String {
    let Some(player) = caller(world, arg) else { return NO_PLAYER.into() };
    let radius = arg.args.int(0, 0);
    if radius == 0 {
        return "Usage: fillcontainer_radius <radius> <optional: category>".into();
    }
    let category = match category(arg.args.get(1)) {
        Ok(c) => c,
        Err(reply) => return reply,
    };
    let found = around(world, player, radius.min(50));
    if found.is_empty() {
        return "Didn't find any containers in this radius.\n".into();
    }
    let mut reply = String::new();
    for e in found {
        // RunInRadius stops at the callback's exception
        let Some(all) = fill(world, e, category, player) else { break };
        reply.push_str(&filled(world, e, all));
        reply.push('\n');
    }
    reply
}

/// port: ConVar.Admin.clearContainer
#[crate::probe::hit]
pub fn clear_container(world: &mut World, arg: &Arg) -> String {
    let Some(player) = caller(world, arg) else { return NO_PLAYER.into() };
    let Some(e) = looked_at(world, player) else { return NOT_A_CONTAINER.into() };
    with_inventory(world, e, clear);
    format!("Cleared {}.", to_string(world, e))
}

/// port: ConVar.Admin.clearContainer_radius — it counts every combat entity in the radius, containers or not.
#[crate::probe::hit]
pub fn clear_container_radius(world: &mut World, arg: &Arg) -> String {
    let Some(player) = caller(world, arg) else { return NO_PLAYER.into() };
    let radius = arg.args.int(0, 0);
    if radius == 0 {
        return "Usage: clearContainer_radius <radius>".into();
    }
    let near = crate::conn::admin_entid::in_radius(world, player, radius as f32, LOOK_MASK); // as-ok: clamped to 200 there
    if near.is_empty() {
        return "Didn't find any containers in this radius".into();
    }
    let mut reply = String::new();
    for e in near {
        if is_container(world, e) {
            reply.push_str(&format!("Emptied {}.\n", to_string(world, e)));
            with_inventory(world, e, clear);
        }
    }
    reply
}
