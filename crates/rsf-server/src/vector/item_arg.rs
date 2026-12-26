//! An `Item` param of the server's own ports, decoded from a vector: `{"item": uid}` or a by-value
//! `this` (`items`). A held item comes whole from its holder's recorded save, contents included; one
//! nothing holds yet (`GiveItem`'s) is a fresh one with its node's recorded fields.

use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Item as ProtoItem, ItemContainer as ProtoContainer};
use rsf_vectors::format::Node;
use serde_json::Value;

use super::items::{self, ITEM};
use super::{Cx, FromProbe, FromValue};
use crate::item::Item;
use crate::item::save::load_item;
use crate::truth::ItemDefinitions;

fn containers(e: &ProtoEntity) -> impl Iterator<Item = &ProtoContainer> {
    let inv = e.base_player.as_deref().and_then(|p| p.inventory.as_deref());
    let worn = inv.into_iter().flat_map(|i| [&i.inv_main, &i.inv_belt, &i.inv_wear]).filter_map(|c| c.as_deref());
    worn.chain(e.storage_box.as_deref().and_then(|s| s.contents.as_deref()))
}

fn find(i: &ProtoItem, uid: u64) -> Option<&ProtoItem> {
    if i.uid.0 == uid {
        return Some(i);
    }
    i.contents.as_deref()?.contents.iter().find_map(|c| find(c, uid))
}

pub(super) fn saved(e: &ProtoEntity, uid: u64) -> Option<&ProtoItem> {
    let world_item = e.world_item.as_deref().and_then(|w| w.item.as_deref());
    world_item.into_iter().chain(containers(e).flat_map(|c| &c.contents)).find_map(|i| find(i, uid))
}

fn recorded<T: FromValue>(n: &Node, key: &str) -> Option<T> {
    n.v.get(key).and_then(T::from_value)
}

fn loose(n: &Node, uid: u64, defs: &ItemDefinitions) -> Result<Item, String> {
    let id = items::info(n).ok_or("Item.info not recorded")?;
    let def = defs.get(id).ok_or_else(|| format!("{ITEM}.info {id}: no such ItemDefinition"))?;
    let mut item = Item::new(uid, def, recorded(n, "amount").unwrap_or(1), recorded(n, "skin").unwrap_or(0));
    item.position = recorded(n, "position").unwrap_or(item.position);
    item.flags = recorded(n, "flags").unwrap_or(item.flags);
    item.cook_time = recorded(n, "cookTimeLeft").unwrap_or(item.cook_time);
    item.fuel = recorded(n, "fuel").unwrap_or(item.fuel);
    if let (Some(_), Some(now), Some(max)) = (item.condition, recorded(n, "_condition"), recorded(n, "_maxCondition")) {
        item.condition = Some((now, max));
    }
    Ok(item)
}

impl FromProbe for Item {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let at = items::index(cx, name, ITEM, "item")?.ok_or_else(|| format!("{name}: null {ITEM}"))?;
        let n = items::nodes(cx.v, ITEM).nth(at).ok_or_else(|| format!("{name}: no {ITEM} node"))?;
        let uid = n.v.get("uid").and_then(Value::as_u64).ok_or("Item.uid not recorded")?;
        let defs = cx.world.resource::<ItemDefinitions>();
        for save in cx.v.pre.nodes.iter().filter_map(|n| n.save.as_deref()) {
            if let Some(i) = saved(&super::scope::decode(save)?, uid) {
                return load_item(i, defs).ok_or_else(|| format!("{name}: {ITEM} {uid} doesn't load"));
            }
        }
        loose(n, uid, defs)
    }
}
