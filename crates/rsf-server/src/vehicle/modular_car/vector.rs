//! The vector harness's invokers of BaseModularVehicle's calls that take an `Item`.

use bevy_ecs::prelude::{Entity, World};
use serde_json::json;

use super::{edit, set_up_module};
use crate::item::Item;
use crate::probe::V;
use crate::vector::{Cx, FromProbe, FromValue, Json, Vector, ret_json};

fn entity(world: &mut World, v: &Vector, arg: &str) -> Result<Entity, String> {
    Entity::from_probe(&mut Cx::new(world, v), arg)
}

/// The item the vector's `arg` names, from its recorded node.
pub(crate) fn item(world: &World, v: &Vector, arg: &str) -> Result<Item, String> {
    let uid = v.args.get(arg).and_then(|a| a.get("item")).and_then(Json::as_u64).ok_or_else(|| format!("arg {arg}: no item"))?;
    super::vector_items::item(world, v, uid)
}

fn socket(v: &Vector) -> Result<i32, String> {
    v.args.get("socketIndex").and_then(i32::from_value).ok_or_else(|| "arg socketIndex not recorded".into())
}

pub fn module_can_be_added(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let car = entity(world, v, "this")?;
    let item = match v.args.get("moduleItem") {
        // ours takes an item: no caller of it has none
        Some(Json::Null) => return Err("a call without an item".into()),
        _ => item(world, v, "moduleItem")?,
    };
    Ok(Some(json!(edit::module_can_be_added(world, car, &item, socket(v)?).is_some())))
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
    // a Save holds no module items (`vector_items` rebuilds them)
    if !v.pre.nodes.iter().any(|n| n.ty == "ItemContainer") {
        return Err("BaseModularVehicle.Inventory: not recorded".into());
    }
    Ok(Some(json!(edit::get_vehicle_item(world, car, uid).map(|i| i.uid))))
}

pub fn can_move_from(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let (car, item) = (entity(world, v, "this")?, item(world, v, "item")?);
    let answer = edit::can_move_from(world, car, &item);
    // vanilla's answer carries the module's reason even when it allows the move
    let reason = match answer {
        Err(reason) => Some(reason),
        Ok(()) => edit::get_module_for_item(world, car, &item).and_then(|m| edit::cannot_be_moved_now_reason(world, m)),
    };
    let reason = reason.map(|(token, english)| json!({"english": english, "token": token}));
    Ok(Some(json!({"allowed": answer.is_ok(), "reasonForFailure": reason})))
}
