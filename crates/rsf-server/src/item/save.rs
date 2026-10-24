//! `Item.Save` / `ItemContainer.Save` into their protos.

use rsf_proto::generated::global::{ItemContainerId, ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{
    Item as ProtoItem, ItemConditionData, ItemContainer as ProtoContainer, ItemOwnershipAmount,
};

use super::{Item, ItemContainer};

/// port: Item.Save — no names or contents; `ammoCount` is mirrored on the item.
pub fn save_item(item: &Item) -> ProtoItem {
    ProtoItem {
        uid: ItemId(item.uid),
        itemid: item.itemid,
        slot: item.position,
        amount: item.amount,
        flags: item.flags,
        held_entity: NetworkableId(item.held_entity),
        condition_data: item.condition.map(|(condition, max_condition)| {
            Box::new(ItemConditionData {
                condition,
                max_condition,
            })
        }),
        skinid: item.skin,
        ownership: item
            .ownership
            .iter()
            .flatten()
            .map(|o| ItemOwnershipAmount {
                reason: Some(o.reason.clone()),
                amount: o.amount,
                username: Some(o.username.clone()),
            })
            .collect(),
        instance_data: item.instance_data.clone(),
        ammo_count: item.ammo_count,
        cooktime: item.cook_time,
        ..Default::default()
    }
}

/// port: Item.Load (fromDisk) — `None` for an item definition the dump lacks.
pub fn load_item(p: &ProtoItem, defs: &crate::truth::ItemDefinitions) -> Option<Item> {
    let def = defs.get(p.itemid)?;
    let mut item = Item::new(p.uid.0, def, p.amount, p.skinid);
    item.position = p.slot;
    item.flags = p.flags;
    item.held_entity = p.held_entity.0;
    item.cook_time = p.cooktime;
    if let Some(d) = p.instance_data.as_deref() {
        item.instance_data = Some(Box::new(d.clone()));
    }
    if let (Some(c), Some(_)) = (p.condition_data.as_deref(), item.condition) {
        item.condition = Some((c.condition, c.max_condition));
    }
    Some(item)
}

/// port: ItemContainer.Save (no belt stripping: `antihack.hotbar_network_mode` is 0)
pub fn save_container(c: &ItemContainer) -> ProtoContainer {
    ProtoContainer {
        uid: ItemContainerId(c.uid),
        slots: c.capacity,
        temperature: c.temperature,
        flags: c.flags,
        allowed_contents: c.allowed_contents,
        max_stack_size: c.max_stack_size,
        volume: c.volume,
        contents: c.items.iter().map(save_item).collect(),
        ..Default::default()
    }
}
