//! `Item.Save` / `ItemContainer.Save` into their protos, and their loads.

use rsf_proto::generated::global::{ItemContainerId, ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{
    Item as ProtoItem, ItemConditionData, ItemContainer as ProtoContainer, ItemOwnershipAmount,
};

use super::container::Accept;
use super::{Item, ItemContainer};
use crate::truth::ItemDefinitions;
use crate::truth::items::contents;

/// port: Item.Save(bool,bool) — `bIncludeContainer` true.
#[crate::probe::hit]
pub fn save_item(item: &Item) -> ProtoItem {
    save_item_with(item, true)
}

impl Item {
    /// `Item.attachment`: a charm's Steam definition id, 0 without one.
    pub fn attachment(&self) -> u64 {
        self.unmodelled.as_deref().map_or(0, |u| u.attachmentid)
    }

    pub fn set_attachment(&mut self, id: u64) {
        let mut u = self.unmodelled.take().unwrap_or_default();
        u.attachmentid = id;
        self.unmodelled = (*u != ProtoItem::default()).then_some(u);
    }
}

/// port: Item.Save(bool,bool) — `bIncludeContainer`;`ammoCount` is mirrored on the item; what the server does
/// not simulate comes back as it loaded (`Item.unmodelled`).
#[crate::probe::hit]
pub fn save_item_with(item: &Item, include_contents: bool) -> ProtoItem {
    let u = item.unmodelled.as_deref().cloned().unwrap_or_default();
    ProtoItem {
        name: u.name,
        streamer_name: u.streamer_name,
        text: u.text,
        removetime: u.removetime,
        icon_image_id: u.icon_image_id,
        attachmentid: u.attachmentid,
        contents: item
            .contents
            .as_deref()
            .filter(|_| include_contents)
            .map(|c| Box::new(save_container_with(c, true))),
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
                reason: o.reason.clone(),
                amount: o.amount,
                username: o.username.clone(),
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
#[crate::probe::hit]
pub fn load_item(p: &ProtoItem, defs: &ItemDefinitions) -> Option<Item> {
    let def = defs.get(p.itemid)?;
    let mut item = Item::new(p.uid.0, def, p.amount, p.skinid);
    item.position = p.slot;
    item.flags = p.flags;
    item.held_entity = p.held_entity.0;
    item.ammo_count = p.ammo_count;
    item.cook_time = p.cooktime;
    // Without saved data `new`'s stays: vanilla's Load ends in OnItemCreated.
    if let Some(d) = p.instance_data.as_deref() {
        item.instance_data = Some(Box::new(d.clone()));
    }
    if !p.ownership.is_empty() {
        item.ownership = Some(
            p.ownership
                .iter()
                .map(|o| super::Ownership {
                    username: o.username.clone(),
                    reason: o.reason.clone(),
                    amount: o.amount,
                })
                .collect(),
        );
    }
    if let (Some(c), Some(_)) = (p.condition_data.as_deref(), item.condition) {
        item.condition = Some((c.condition, c.max_condition));
    }
    // ItemModContainer.CreateContents on a loaded container: only the whitelist callback.
    item.contents = p.contents.as_deref().map(|c| {
        let mut loaded = load_container(c, defs, Accept::Any);
        loaded.whitelist = super::contents::whitelist(def, defs);
        Box::new(loaded)
    });
    let u = ProtoItem {
        name: p.name.clone(),
        streamer_name: p.streamer_name.clone(),
        text: p.text.clone(),
        removetime: p.removetime,
        icon_image_id: p.icon_image_id,
        attachmentid: p.attachmentid,
        ..Default::default()
    };
    item.unmodelled = (u != ProtoItem::default()).then(|| Box::new(u));
    Some(item)
}

/// port: ItemContainer.Save(bool,bool) — `bIncludeContainer` true.
#[crate::probe::hit]
pub fn save_container(c: &ItemContainer) -> ProtoContainer {
    save_container_with(c, true)
}

/// port: ItemContainer.Save(bool,bool) — `bIncludeContainer` (no belt stripping: `antihack.hotbar_network_mode`
/// is 0) — items without their own contents when `include_contents` is off.
#[crate::probe::hit]
pub fn save_container_with(c: &ItemContainer, include_contents: bool) -> ProtoContainer {
    ProtoContainer {
        uid: ItemContainerId(c.uid),
        slots: c.capacity,
        temperature: c.temperature,
        flags: c.flags,
        allowed_contents: c.allowed_contents,
        allowed_items: c.allowed_items.clone(),
        max_stack_size: c.max_stack_size,
        allow_items_to_increase_to_max_stack_size: c.allow_items_to_increase_to_max_stack_size,
        volume: c.volume,
        available_slots: c.available_slots.clone(),
        contents: c.items.iter().filter(|i| i.is_valid()).map(|i| save_item_with(i, include_contents)).collect(),
    }
}

/// port: ItemContainer.Load — a zero `allowedContents` reads as Generic; unknown items dropped.
#[crate::probe::hit]
pub fn load_container(p: &ProtoContainer, defs: &ItemDefinitions, accept: Accept) -> ItemContainer {
    let mut c = ItemContainer::server_initialize(p.uid.0, p.slots, p.flags, p.volume, accept);
    c.temperature = p.temperature;
    c.allowed_contents = if p.allowed_contents == 0 { contents::GENERIC } else { p.allowed_contents };
    c.allowed_items = p.allowed_items.clone();
    c.max_stack_size = p.max_stack_size;
    c.allow_items_to_increase_to_max_stack_size = p.allow_items_to_increase_to_max_stack_size;
    c.available_slots = p.available_slots.clone();
    c.items = p.contents.iter().filter_map(|i| load_item(i, defs)).collect();
    c
}
