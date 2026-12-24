//! What a vector records of a modular car's two containers and of a player's open panel, neither in a Save
//! (data/vector-probes/server/include.txt), put into the built world.

use bevy_ecs::prelude::{Entity, World};
use rsf_vectors::format::Node;

use super::{ModularInventory, edit};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::container::Accept;
use crate::item::{Item, ItemContainer};
use crate::loot::panel::Looting;
use crate::loot::player_loot::{LootRef, container};
use crate::probe::{V, inventory};
use crate::truth::ItemDefinitions;
use crate::vector::{FromValue, Json, Vector, items, net_entity};
use crate::watch::Field;

const SOURCE: &str = "inventory.loot.entitySource";
const PANEL: &str = "inventory.loot.containers.*.uid";

fn by_uid<'v>(v: &'v Vector, ty: &'v str, uid: u64) -> Result<&'v Node, String> {
    items::nodes(v, ty).find(|n| n.v.get("uid").and_then(Json::as_u64) == Some(uid)).ok_or_else(|| format!("{ty} {uid} not recorded"))
}

/// The module or chassis item `uid`, from its recorded node.
pub fn item(world: &World, v: &Vector, uid: u64) -> Result<Item, String> {
    let n = by_uid(v, "Item", uid)?;
    let def = items::info(n).and_then(|i| world.resource::<ItemDefinitions>().get(i)).ok_or("item without its definition")?;
    let float = |k: &str| n.v.get(k).and_then(f32::from_value).ok_or_else(|| format!("Item.{k} not recorded"));
    let mut item = Item::new(uid, def, 1, 0);
    item.position = n.v.get("position").and_then(i32::from_value).ok_or("Item.position not recorded")?;
    item.condition = Some((float("_condition")?, float("_maxCondition")?));
    Ok(item)
}

fn uids(n: &Node, path: &str) -> Option<Vec<u64>> {
    n.v.get(path)?.as_array()?.iter().map(Json::as_u64).collect()
}

/// The car's container under `Inventory.<name>`, when the vector records it.
fn recorded(world: &World, v: &Vector, car: &Node, name: &str) -> Result<Option<ItemContainer>, String> {
    let path = format!("<Inventory>k__BackingField.{name}");
    let Some(uid) = car.v.get(&format!("{path}.uid")).and_then(Json::as_u64) else { return Ok(None) };
    let Some(held) = uids(car, &format!("{path}.itemList.*.uid")) else { return Ok(None) };
    let capacity = by_uid(v, "ItemContainer", uid)?.v.get("capacity").and_then(i32::from_value).ok_or("ItemContainer.capacity not recorded")?;
    let mut c = ItemContainer::server_initialize(uid, capacity, 0, 0, Accept::Any);
    c.items = held.into_iter().map(|uid| item(world, v, uid)).collect::<Result<_, _>>()?;
    Ok(Some(c))
}

/// The container `uid` as a panel names it.
fn loot_ref(world: &World, v: &Vector, uid: u64) -> Result<LootRef, String> {
    let built = |id| world.resource::<NetIndex>().0.get(&NetId(id)).copied();
    let refs = v.pre.nodes.iter().filter_map(|n| n.id.and_then(built)).flat_map(|e| [LootRef::Inventory(e), LootRef::Modular(e, false), LootRef::Modular(e, true)]);
    refs.into_iter().find(|&r| container(world, r).is_some_and(|c| c.uid == uid)).ok_or_else(|| format!("a panel's container {uid}: not built"))
}

pub fn restore(world: &mut World, v: &Vector) -> Result<(), String> {
    let nodes = || v.pre.nodes.iter().filter_map(|n| Some((n, n.id?)));
    for (n, id) in nodes() {
        let (modules, chassis) = (recorded(world, v, n, "moduleContainer")?, recorded(world, v, n, "chassisContainer")?);
        let Some(car) = world.resource::<NetIndex>().0.get(&NetId(id)).copied().filter(|_| modules.is_some() || chassis.is_some()) else { continue };
        let mut inv = world.get_mut::<ModularInventory>(car).ok_or("a car without its inventory")?;
        modules.into_iter().for_each(|c| inv.modules = c);
        chassis.into_iter().for_each(|c| inv.chassis = c);
    }
    for (n, id) in nodes() {
        let Some(panel) = uids(n, PANEL) else { continue };
        let source = net_entity(world, n.v.get(SOURCE).unwrap_or(&Json::Null))?;
        let containers = panel.into_iter().map(|uid| loot_ref(world, v, uid)).collect::<Result<_, _>>()?;
        if let Some(player) = net_entity(world, &id.into())? {
            world.entity_mut(player).insert(Looting { source, send_at: None, containers });
        }
    }
    Ok(())
}

fn list(c: &ItemContainer) -> V {
    V::Json(c.items.iter().map(|i| i.uid).collect())
}

macro_rules! held {
    ($path:expr, $read:expr) => {
        inventory::submit! { Field { path: $path, read: $read, set: None } }
    };
}

held!("<Inventory>k__BackingField.moduleContainer.uid", |w, e| edit::container(w, e, false).map(|c| V::Id(c.uid)));
held!("<Inventory>k__BackingField.chassisContainer.uid", |w, e| edit::container(w, e, true).map(|c| V::Id(c.uid)));
held!("<Inventory>k__BackingField.moduleContainer.itemList.*.uid", |w, e| edit::container(w, e, false).map(list));
held!("<Inventory>k__BackingField.chassisContainer.itemList.*.uid", |w, e| edit::container(w, e, true).map(list));
held!(SOURCE, |w, e| {
    let source = w.get::<Looting>(e)?.source;
    Some(source.and_then(|s: Entity| w.get::<Networkable>(s)).map_or(V::Null, |n| V::Id(n.id.0)))
});
held!(PANEL, |w, e| Some(V::Json(w.get::<Looting>(e)?.containers.iter().filter_map(|&c| Some(container(w, c)?.uid)).collect())));
