//! The vector harness's invokers of BaseModularVehicle's calls that take an `Item`.

use bevy_ecs::prelude::{Entity, World};
use serde_json::json;

use super::{edit, set_up_module};
use crate::item::Item;
use crate::probe::V;
use crate::truth::ItemDefinitions;
use crate::vector::{Cx, FromProbe, FromValue, Json, Vector, items, ret_json};

fn entity(world: &mut World, v: &Vector, arg: &str) -> Result<Entity, String> {
    Entity::from_probe(&mut Cx::new(world, v), arg)
}

/// The item the vector's `arg` names, from its recorded node.
fn item(world: &World, v: &Vector, arg: &str) -> Result<Item, String> {
    let uid = v.args.get(arg).and_then(|a| a.get("item")).and_then(Json::as_u64).ok_or_else(|| format!("arg {arg}: no item"))?;
    let of_uid = |n: &&rsf_vectors::format::Node| n.v.get("uid").and_then(Json::as_u64) == Some(uid);
    let n = items::nodes(v, "Item").find(of_uid).ok_or_else(|| format!("arg {arg}: item {uid} not recorded"))?;
    let def = items::info(n).and_then(|i| world.resource::<ItemDefinitions>().get(i)).ok_or("item without its definition")?;
    let float = |k: &str| n.v.get(k).and_then(f32::from_value).ok_or_else(|| format!("Item.{k} not recorded"));
    let mut item = Item::new(uid, def, 1, 0);
    item.position = n.v.get("position").and_then(i32::from_value).ok_or("Item.position not recorded")?;
    item.condition = Some((float("_condition")?, float("_maxCondition")?));
    Ok(item)
}

pub fn set_up(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let module = entity(world, v, "moduleEntity")?;
    let (condition, _) = item(world, v, "moduleItem")?.condition.ok_or("no condition")?;
    set_up_module(world, module, condition);
    Ok(None)
}

pub fn module_for_item(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let (car, item) = (entity(world, v, "this")?, item(world, v, "item")?);
    let module = edit::get_module_for_item(world, car, &item);
    Ok(ret_json(world, Some(module.map_or(V::Null, V::Ent))))
}

pub fn vehicle_item(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let car = entity(world, v, "this")?;
    let uid = v.args.get("itemUID").and_then(Json::as_u64).ok_or("arg itemUID not recorded")?;
    // a Save holds no module items, and the probe doesn't read them
    if !v.pre.nodes.iter().any(|n| n.ty == "ItemContainer") {
        return Err("BaseModularVehicle.Inventory: not recorded".into());
    }
    Ok(Some(json!(edit::get_vehicle_item(world, car, uid).map(|i| i.uid))))
}

pub fn can_move_from(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let (car, item) = (entity(world, v, "this")?, item(world, v, "item")?);
    let answer = edit::can_move_from(world, car, &item);
    Ok(Some(match answer {
        Ok(()) => json!({"allowed": true, "reasonForFailure": null}),
        // TODO(exact): no recorded refusal shows how the tap writes the phrase
        Err(_) => return Err("a refusal's phrase isn't decoded".into()),
    }))
}
