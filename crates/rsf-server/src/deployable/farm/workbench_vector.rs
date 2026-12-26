//! The workbench upgrades in the vector bench: vanilla passes the `Item`, ours its itemid, slot or
//! definition.

use bevy_ecs::prelude::{Entity, World};
use rsf_vectors::format::Node;
use serde_json::Value;

use super::workbench_bonus as bonus;
use super::workbench_upgrades as upgrades;
use crate::item::Item;
use crate::loot::LootInventory;
use crate::probe::V;
use crate::truth::ItemDefinitions;
use crate::truth::workbench_upgrade::UpgradeDef;
use crate::vector::answers::put_out;
use crate::vector::items::{self, CONTAINER, ITEM};
use crate::vector::{Cx, FromProbe, Json, Vector};

type Ret = Result<Option<Json>, String>;

fn item_node<'v>(cx: &mut Cx<'v>, name: &str) -> Result<&'v Node, String> {
    let i = items::index(cx, name, ITEM, "item")?.ok_or_else(|| format!("arg {name}: null"))?;
    items::nodes(cx.v, ITEM).nth(i).ok_or_else(|| format!("arg {name}: no node"))
}

fn itemid(n: &Node) -> Result<i32, String> {
    items::info(n).ok_or_else(|| "Item.info not recorded".into())
}

fn upgrade(world: &World, itemid: i32) -> Result<UpgradeDef, String> {
    let def = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.workbench_upgrade.as_deref());
    def.cloned().ok_or_else(|| format!("item {itemid}: no workbench upgrade"))
}

pub fn item_filter(world: &mut World, v: &Vector) -> Ret {
    let mut cx = Cx::new(world, v);
    let bench = Entity::from_probe(&mut cx, "this")?;
    let (item, slot) = (Item::from_probe(&mut cx, "item")?, i32::from_probe(&mut cx, "targetSlot")?);
    let c = &world.get::<LootInventory>(bench).ok_or("no inventory")?.0;
    let ok = upgrades::item_filter(c, world.resource::<ItemDefinitions>(), &item, slot);
    Ok(Some((ok && !upgrades::blocked_by_clearance(world, bench, item.itemid)).into()))
}

pub fn can_install(world: &mut World, v: &Vector) -> Ret {
    let mut cx = Cx::new(world, v);
    let bench = Entity::from_probe(&mut cx, "workbench")?;
    let (id, slot) = (itemid(item_node(&mut cx, "item")?)?, i32::from_probe(&mut cx, "targetSlot")?);
    let level = crate::craft::workbench::workbench_level(world, bench).ok_or("no Workbenchlevel")?;
    let c = &world.get::<LootInventory>(bench).ok_or("no inventory")?.0;
    let slots = upgrades::upgrade_slot_count(world, bench);
    Ok(Some(upgrades::can_install(c, &upgrade(world, id)?, id, slot, level, slots).into()))
}

pub fn blocked_by_clearance(world: &mut World, v: &Vector) -> Ret {
    let mut cx = Cx::new(world, v);
    let (bench, id) = (Entity::from_probe(&mut cx, "this")?, items::itemid_arg(&cx, "upgradeDef")?);
    Ok(Some(upgrades::blocked_by_clearance(world, bench, id).into()))
}

pub fn on_item_added_or_removed(world: &mut World, v: &Vector) -> Ret {
    let mut cx = Cx::new(world, v);
    let bench = Entity::from_probe(&mut cx, "this")?;
    let (n, added) = (item_node(&mut cx, "item")?, bool::from_probe(&mut cx, "added")?);
    let slot = n.v.get("position").and_then(Value::as_i64).and_then(|p| i32::try_from(p).ok()).ok_or("Item.position not recorded")?;
    upgrades::on_item_added_or_removed(world, bench, itemid(n)?, slot, added);
    Ok(None)
}

pub fn on_upgrade_added_or_removed(world: &mut World, v: &Vector) -> Ret {
    let mut cx = Cx::new(world, v);
    let bench = Entity::from_probe(&mut cx, "this")?;
    let (n, added) = (item_node(&mut cx, "item")?, bool::from_probe(&mut cx, "added")?);
    let up = upgrade(world, itemid(n)?)?;
    upgrades::on_upgrade_added_or_removed(world, bench, &up, added);
    Ok(None)
}

pub fn try_give_bonus_item(world: &mut World, v: &Vector) -> Ret {
    let mut cx = Cx::new(world, v);
    let bench = Entity::from_probe(&mut cx, "workbench")?;
    let (bin, item) = (u64::from_probe(&mut cx, "upgradeItem")?, Item::from_probe(&mut cx, "bonusItem")?);
    Ok(Some(bonus::into_bin(world, bench, bin, item).is_none().into()))
}

/// The capacities of the item containers a node list holds, `had` ones aside.
fn new_capacities(v: &Vector) -> Vec<i64> {
    let uid = |n: &Node| n.v.get("uid").and_then(Value::as_u64);
    let had: Vec<_> = items::nodes(v, CONTAINER).map(uid).collect();
    let new = v.post.nodes.iter().filter(|n| n.id.is_none() && n.ty == CONTAINER && !had.contains(&uid(n)));
    new.filter_map(|n| n.v.get("capacity").and_then(Value::as_i64)).collect()
}

/// The check compares no by-value arg after a call, so a crafted item whose new slots differ from
/// vanilla's is reported as an `out` value no vector has: the vector fails.
fn compare_slots(v: &Vector, item: &Item) {
    let ours: Vec<i64> = item.contents.iter().map(|c| i64::from(c.capacity)).collect();
    if ours != new_capacities(v) {
        put_out("item.contents.capacity", V::Json(ours.into()));
    }
}

fn on_crafted(world: &mut World, v: &Vector, name: &str, call: impl FnOnce(&mut World, &mut Item)) -> Ret {
    let mut item = Item::from_probe(&mut Cx::new(world, v), name)?;
    if item.contents.is_some() {
        return Err(format!("arg {name}: has contents already, their capacity isn't compared"));
    }
    call(world, &mut item);
    compare_slots(v, &item);
    Ok(None)
}

pub fn apply_upgrades(world: &mut World, v: &Vector) -> Ret {
    let bench = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    on_crafted(world, v, "craftedItem", |w, item| bonus::apply_upgrades(w, bench, item))
}

pub fn apply_to_crafted_item(world: &mut World, v: &Vector) -> Ret {
    let id = itemid(item_node(&mut Cx::new(world, v), "upgradeItem")?)?;
    let slots = upgrade(world, id)?.armor_slots.ok_or("not a defensive upgrade")?;
    on_crafted(world, v, "craftedItem", |w, item| crate::item_create::add_armor_slots(w, item, slots))
}

pub fn set_slot_amount(world: &mut World, v: &Vector) -> Ret {
    let amount = i32::from_probe(&mut Cx::new(world, v), "amount")?;
    on_crafted(world, v, "item", |w, item| crate::item_create::set_slot_amount(w, item, amount))
}
