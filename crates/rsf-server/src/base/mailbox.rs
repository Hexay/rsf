//! A mailbox's (drop box's) `InputContainer`: made and saved; its RPCs and the input's move into
//! the storage are not ported.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Mailbox};

use crate::entity::saved::Restored;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::persist::load::SavedRecord;

/// `Mailbox.InputContainer`.
#[derive(Component, Debug, Clone)]
pub struct MailboxInput(pub ItemContainer);

/// port: Mailbox.ServerInit (after `base.ServerInit`): `InputSlotCount` slots (the prefab's
/// network form carries it), a fresh uid; a loaded one's from its record (`Mailbox.Load`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let is_mailbox = world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|i| i.is("Mailbox"));
    if !is_mailbox || world.get::<MailboxInput>(e).is_some() {
        return;
    }
    let of = |m: Option<&Mailbox>| m.and_then(|m| m.inventory.as_deref()).cloned();
    let saved = of(world.get::<SavedRecord>(e).and_then(|r| r.0.mailbox.as_deref()));
    let c = match saved {
        Some(p) => crate::persist::rehydrate::container(world, &p, Accept::Any),
        None => {
            let slots = of(world.get::<Restored>(e).and_then(|r| r.0.mailbox.as_deref())).map_or(1, |p| p.slots);
            let uid = if world.get::<SavedRecord>(e).is_some() {
                crate::entity::id_pins::take_for_loaded(world)
            } else {
                world.resource_mut::<crate::entity::NetIds>().take().0
            };
            ItemContainer::server_initialize(uid, slots, 0, 0, Accept::Any)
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
