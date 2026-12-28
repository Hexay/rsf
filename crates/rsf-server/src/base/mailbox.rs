//! A mailbox's (drop box's) `InputContainer`: made and saved. `RPC_Submit` and the rest:
//! `deployable::mailbox`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Mailbox};

use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::persist::load::SavedRecord;

/// `Mailbox.InputContainer`.
#[derive(Component, Debug, Clone)]
pub struct MailboxInput(pub ItemContainer);

/// port: Mailbox.ServerInit (after `base.ServerInit`): `InputSlotCount` slots, a fresh uid; a
/// loaded one's from its record (`Mailbox.Load`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(info) = crate::deployable::ctx::prefab(world, e) else { return };
    let Some(slot_count) = info.fields.base.mailbox.as_ref().map(|m| m.input_slot_count) else { return };
    let limits = info.fields.storage.as_ref().map(|s| (s.contents_type(), s.max_stack_size));
    let only = info.fields.base.storage_allowed_item[0].as_deref();
    let only = only.and_then(|n| world.resource::<crate::truth::ItemDefinitions>().by_name(n)).map(|d| d.itemid);
    if world.get::<MailboxInput>(e).is_some() {
        return;
    }
    let of = |m: Option<&Mailbox>| m.and_then(|m| m.inventory.as_deref()).cloned();
    let saved = of(world.get::<SavedRecord>(e).and_then(|r| r.0.mailbox.as_deref()));
    let c = match saved {
        Some(p) => crate::persist::rehydrate::container(world, &p, Accept::Any),
        None => {
            let uid = if world.get::<SavedRecord>(e).is_some() {
                crate::entity::id_pins::take_for_loaded(world)
            } else {
                world.resource_mut::<crate::entity::NetIds>().take().0
            };
            let mut c = ItemContainer::server_initialize(uid, slot_count, 0, 0, Accept::Any);
            c.allowed_items = only.into_iter().collect();
            if let Some((contents, max_stack)) = limits {
                (c.allowed_contents, c.max_stack_size) = (contents, max_stack);
            }
            c
        }
    };
    world.entity_mut(e).insert(MailboxInput(c));
}

/// port: Mailbox.Save — `mailbox.inventory` (network and disk).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(MailboxInput(c)) = world.get::<MailboxInput>(e) else { return };
    let m = msg.mailbox.get_or_insert_with(|| Box::new(Mailbox::default()));
    m.inventory = Some(Box::new(crate::item::save::save_container(c)));
}
