//! `Item.Save` / `ItemContainer.Save` into their protos.

use rsf_proto::generated::global::{ItemContainerId, ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{
    Item as ProtoItem, ItemConditionData, ItemContainer as ProtoContainer, ItemOwnershipAmount,
};

use super::{Item, ItemContainer};

/// port: Item.Save — `ammoCount` is mirrored on the item; what the server does not simulate
/// comes back as it loaded (`Item.unmodelled`).
pub fn save_item(item: &Item) -> ProtoItem {
    let u = item.unmodelled.as_deref().cloned().unwrap_or_default();
    ProtoItem {
        name: u.name,
        streamer_name: u.streamer_name,
        text: u.text,
        removetime: u.removetime,
        icon_image_id: u.icon_image_id,
        attachmentid: u.attachmentid,
        contents: u.contents,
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

/// port: Item.Load (fromDisk) — `None` for an item definition the dump lacks. The saved
/// `ammoCount` stands in for the held gun's magazine until it reports (Item.Save derives it).
pub fn load_item(p: &ProtoItem, defs: &crate::truth::ItemDefinitions) -> Option<Item> {
    let def = defs.get(p.itemid)?;
    let mut item = Item::new(p.uid.0, def, p.amount, p.skinid);
    item.position = p.slot;
    item.flags = p.flags;
    item.held_entity = p.held_entity.0;
    item.ammo_count = p.ammo_count;
    item.cook_time = p.cooktime;
    item.instance_data = p.instance_data.as_deref().map(|d| Box::new(d.clone()));
    if !p.ownership.is_empty() {
        item.ownership = Some(
            p.ownership
                .iter()
                .map(|o| super::Ownership {
                    username: o.username.clone().unwrap_or_default(),
                    reason: o.reason.clone().unwrap_or_default(),
                    amount: o.amount,
                })
                .collect(),
        );
    }
    if let (Some(c), Some(_)) = (p.condition_data.as_deref(), item.condition) {
        item.condition = Some((c.condition, c.max_condition));
    }
    let u = ProtoItem {
        name: p.name.clone(),
        streamer_name: p.streamer_name.clone(),
        text: p.text.clone(),
        removetime: p.removetime,
        icon_image_id: p.icon_image_id,
        attachmentid: p.attachmentid,
        contents: p.contents.clone(),
        ..Default::default()
    };
    item.unmodelled = (u != ProtoItem::default()).then(|| Box::new(u));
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
