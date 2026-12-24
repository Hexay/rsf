//! The vector harness's invokers of `move_guards`' calls that take an `Item`.

use bevy_ecs::prelude::{Entity, World};
use serde_json::json;

use super::inventory::PlayerInventory;
use super::move_guards;
use super::player_inv_events::CanMoveFromResponse;
use crate::item::Item;
use crate::loot::{LootInventory, nested};
use crate::vector::{Cx, FromProbe, Json, Vector};

/// The item the vector's `item` names, out of the inventory `entity` was built with.
fn item(world: &World, v: &Vector, entity: Entity) -> Result<Item, String> {
    let uid = v.args.get("item").and_then(|a| a.get("item")).and_then(Json::as_u64).ok_or("arg item: no item")?;
    let mut roots = world.get::<PlayerInventory>(entity).map_or_else(Vec::new, |inv| inv.containers.0.to_vec());
    roots.extend(world.get::<LootInventory>(entity).map(|c| c.0.clone()));
    let found = roots.iter_mut().find_map(|c| nested::holder_mut(c, uid).and_then(|h| h.find(uid).map(|i| h.items[i].clone())));
    found.ok_or_else(|| format!("arg item: {uid} is in no built inventory"))
}

fn response(r: CanMoveFromResponse) -> Option<Json> {
    let reason = r.err().map(|(token, english)| json!({"english": english, "token": token}));
    Some(json!({"allowed": r.is_ok(), "reasonForFailure": reason}))
}

pub fn can_move_items_from(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let mut cx = Cx::new(world, v);
    let (player, entity) = (Entity::from_probe(&mut cx, "this")?, Entity::from_probe(&mut cx, "entity")?);
    let item = item(world, v, entity)?;
    Ok(response(move_guards::can_move_items_from(world, player, entity, &item)))
}

pub fn player_can_move_from(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let from = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let item = item(world, v, from)?;
    Ok(response(move_guards::player_can_move_from(world, from, &item)))
}
