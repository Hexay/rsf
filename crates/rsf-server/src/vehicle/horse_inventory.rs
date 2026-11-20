//! A horse's storage and equipment inventories: made (the uids, the save's containers), never
//! opened or equipped — the horse's loot RPCs and `EquipmentUpdate` are not ported.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Horse};

use crate::entity::NetIds;
use crate::entity::save::SaveInfo;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::persist::load::SavedRecord;

/// Storage capacity after ServerInit's `EquipmentUpdate` with no saddlebags (`numStorageSlots`);
/// `CreateInventory`'s 48 never reaches a save.
const STORAGE_SLOTS: i32 = 0;
/// `equipmentSlots` (4 on the one `RidableHorse` prefab).
const EQUIPMENT_SLOTS: i32 = 4;

/// `storageInventory`, `equipmentInventory`.
#[derive(Component, Debug, Clone)]
pub struct HorseInventories(pub ItemContainer, pub ItemContainer);

/// port: RidableHorse.ServerInit's `InitContainers` (before `base.ServerInit`): storage, then
/// equipment, each a fresh uid; a loaded horse's from its record (`PreServerLoad`'s
/// `CreateInventories(giveUID: false)` + `LoadContainer`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::prefab(world, e).is_some_and(|i| i.is("RidableHorse")) || world.get::<HorseInventories>(e).is_some() {
        return;
    }
    let saved = world.get::<SavedRecord>(e).map(|r| r.0.horse.as_deref().cloned().unwrap_or_default());
    let make = |world: &mut World, slots: i32, saved: Option<&rsf_proto::generated::protobuf::ItemContainer>| {
        let mut c = match saved {
            Some(p) => crate::persist::rehydrate::container(world, p, Accept::Any),
            None => ItemContainer::server_initialize(0, slots, 0, 0, Accept::Any),
        };
        c.capacity = slots;
        c
    };
    let (storage, equipment) = match &saved {
        // LoadContainer + EquipmentUpdate: the saddlebags' slots the save holds
        Some(h) => {
            let storage = h.storage_container.as_deref();
            (make(world, storage.map_or(STORAGE_SLOTS, |c| c.slots), storage), make(world, EQUIPMENT_SLOTS, h.equipment_container.as_deref()))
        }
        None => {
            let mut storage = make(world, STORAGE_SLOTS, None);
            storage.uid = world.resource_mut::<NetIds>().take().0;
            let mut equipment = make(world, EQUIPMENT_SLOTS, None);
            equipment.uid = world.resource_mut::<NetIds>().take().0;
            (storage, equipment)
        }
    };
    world.entity_mut(e).insert(HorseInventories(storage, equipment));
}

/// port: RidableHorse.SaveContainer (forDisk).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(HorseInventories(storage, equipment)) = world.get::<HorseInventories>(e).filter(|_| info.for_disk) else {
        return;
    };
    let h = msg.horse.get_or_insert_with(|| Box::new(Horse::default()));
    h.storage_container = Some(Box::new(crate::item::save::save_container(storage)));
    h.equipment_container = Some(Box::new(crate::item::save::save_container(equipment)));
}
