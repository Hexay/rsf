//! A horse's storage and equipment inventories: made (the uids, the save's containers) and sized
//! by `EquipmentUpdate`, never opened or equipped — the horse's loot RPCs are not ported.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Horse};

use crate::base::flags;
use crate::entity::NetIds;
use crate::entity::save::SaveInfo;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::persist::load::SavedRecord;
use crate::truth::ItemDefinitions;

/// Storage capacity after ServerInit's `EquipmentUpdate` with no saddlebags (`numStorageSlots`);
/// `CreateInventory`'s 48 never reaches a save.
const STORAGE_SLOTS: i32 = 0;
/// `equipmentSlots` (4 on the one `RidableHorse` prefab).
const EQUIPMENT_SLOTS: i32 = 4;
const SITE: &str = "RidableHorse.EquipmentUpdate";

/// `storageInventory`, `equipmentInventory`.
#[derive(Component, Debug, Clone)]
pub struct HorseInventories(pub ItemContainer, pub ItemContainer);

/// port: RidableHorse.ServerInit's `InitContainers` (before `base.ServerInit`): storage, then
/// equipment, each a fresh uid; a loaded horse's from its record (`PreServerLoad`'s
/// `CreateInventories(giveUID: false)` + `LoadContainer`: storage capacity = the unloaded
/// `numStorageSlots`, 0). Then ServerInit's closing `EquipmentUpdate`.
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
        Some(h) => (make(world, 0, h.storage_container.as_deref()), make(world, EQUIPMENT_SLOTS, h.equipment_container.as_deref())),
        None => {
            let mut storage = make(world, STORAGE_SLOTS, None);
            storage.uid = world.resource_mut::<NetIds>().take().0;
            let mut equipment = make(world, EQUIPMENT_SLOTS, None);
            equipment.uid = world.resource_mut::<NetIds>().take().0;
            (storage, equipment)
        }
    };
    world.entity_mut(e).insert(HorseInventories(storage, equipment));
    equipment_update(world, e);
}

/// port: RidableHorse.EquipmentUpdate — clears `Reserved4/8/6/Unused23`, sets each equipped
/// item's `WearableFlag` (`Reserved4` for `hideHair`); storage capacity = the items'
/// `additionalInventorySlots`, items past it dropped. Protections and speed mod not modelled;
/// its `SendNetworkUpdate` is a no-op for the one caller, ServerInit (not spawned yet).
#[crate::probe::hit]
pub fn equipment_update(world: &mut World, e: Entity) {
    let Some(HorseInventories(_, equipment)) = world.get::<HorseInventories>(e) else { return };
    let defs = world.resource::<ItemDefinitions>();
    let gear: Vec<_> = (0..equipment.capacity)
        .filter_map(|i| equipment.items.iter().find(|it| it.position == i))
        .filter_map(|it| defs.get(it.itemid)?.animal_equipment)
        .collect();
    for f in [flags::RESERVED4, flags::RESERVED8, flags::RESERVED6, flags::UNUSED23] {
        flags::set_local(world, e, f, false);
    }
    let mut slots = 0;
    for g in &gear {
        flags::set_local(world, e, g.wearable_flag, true);
        if g.hide_hair {
            flags::set_local(world, e, flags::RESERVED4, true);
        }
        slots += g.additional_inventory_slots;
    }
    let Some(mut inv) = world.get_mut::<HorseInventories>(e) else { return };
    let capacity = inv.0.capacity;
    let mut dropped = Vec::new();
    for j in slots..capacity {
        if let Some(uid) = inv.0.items.iter().find(|it| it.position == j).map(|it| it.uid) {
            dropped.extend(inv.0.remove(uid));
        }
    }
    inv.0.capacity = slots;
    if !dropped.is_empty() {
        let (pos, _) = crate::entity::bounds::world_frame(world, e);
        for item in dropped {
            let [x, y, z] = crate::rand::inside_unit_sphere(world, SITE);
            let at = rsf_physics::v3(pos.x + x * 0.25, pos.y + 1.0 + y * 0.25, pos.z + z * 0.25);
            crate::entity::world_item::drop(world, item, at.into());
        }
    }
}

/// port: RidableHorse.SaveContainer (forDisk); `numStorageSlots` (= storage capacity).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(HorseInventories(storage, equipment)) = world.get::<HorseInventories>(e).filter(|_| info.for_disk) else {
        return;
    };
    let h = msg.horse.get_or_insert_with(|| Box::new(Horse::default()));
    h.storage_container = Some(Box::new(crate::item::save::save_container(storage)));
    h.equipment_container = Some(Box::new(crate::item::save::save_container(equipment)));
    h.num_storage_slots = storage.capacity;
}
