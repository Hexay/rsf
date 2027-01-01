//! A horse's storage and equipment inventories: made (the uids, the save's containers) and sized
//! by `EquipmentUpdate`; looted through [`loot`].

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Horse};

use rsf_vehicle::horse_parts::{self, InventoryDef};
use rsf_vehicle::inventory::CONTENTS_GENERIC;

use crate::base::flags;
use crate::entity::save::SaveInfo;
use crate::item::ItemContainer;
use crate::persist::load::SavedRecord;
use crate::truth::ItemDefinitions;

#[path = "horse_loot.rs"]
pub mod loot;
#[path = "horse_vector.rs"]
mod vector;

/// The one `RidableHorse` prefab's inventory fields (`equipmentSlots` 4, the rest the class
/// defaults; `numStorageSlots` is 0 until `EquipmentUpdate`).
const INVENTORY: InventoryDef = InventoryDef { allowed_contents: CONTENTS_GENERIC, only_allowed_item: None, max_stack_size: 0, equipment_slots: 4, num_storage_slots: 0 };
const SITE: &str = "RidableHorse.EquipmentUpdate";

/// `storageInventory`, `equipmentInventory`.
#[derive(Component, Debug, Clone)]
pub struct HorseInventories(pub ItemContainer, pub ItemContainer);

/// port: RidableHorse.ServerInit's `InitContainers` (before `base.ServerInit`); a loaded horse's
/// first from its record (`PreServerLoad` + `LoadContainer`). Then ServerInit's closing
/// `EquipmentUpdate`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::prefab(world, e).is_some_and(|i| i.is("RidableHorse")) || world.get::<HorseInventories>(e).is_some() {
        return;
    }
    let id = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
    let saved = world.get::<SavedRecord>(e).map(|r| r.0.horse.as_deref().map(|h| (h.equipment_container.is_some(), h.storage_container.is_some())));
    let mut env = super::engine::env::WorldEnv::new(world, e);
    let (mut storage, mut equipment) = (None, None);
    if let Some(saved) = saved {
        let (s, q) = horse_parts::pre_server_load(&mut env, id, &INVENTORY);
        horse_parts::load_container(&mut env, &INVENTORY, Some(q), Some(s), true, saved);
        (storage, equipment) = (Some(s), Some(q));
    }
    horse_parts::init_containers(&mut env, id, &INVENTORY, &mut storage, &mut equipment);
    let (Some(s), Some(q)) = (storage, equipment) else { return };
    let inventories = HorseInventories(env.containers[s as usize].clone(), env.containers[q as usize].clone());
    world.entity_mut(e).insert(inventories);
    equipment_update(world, e);
}

/// The equipped items' `ItemModAnimalEquipment`, by slot.
pub fn gear(world: &World, e: Entity) -> Vec<crate::truth::horse::AnimalEquipment> {
    let Some(HorseInventories(_, equipment)) = world.get::<HorseInventories>(e) else { return Vec::new() };
    let defs = world.resource::<ItemDefinitions>();
    (0..equipment.capacity)
        .filter_map(|i| equipment.items.iter().find(|it| it.position == i))
        .filter_map(|it| defs.get(it.itemid)?.animal_equipment.clone())
        .collect()
}

/// `equipmentSpeedMod` as EquipmentUpdate leaves it.
pub fn equipment_speed_mod(world: &World, e: Entity) -> f32 {
    gear(world, e).iter().fold(0.0, |sum, g| sum + g.speed_modifier)
}

/// port: RidableHorse.EquipmentUpdate — clears `Reserved4/8/6/Unused23`, sets each equipped
/// item's `WearableFlag` (`Reserved4` for `hideHair`); storage capacity = the items'
/// `additionalInventorySlots`, items past it dropped. The protections are `gear_protection`'s, read per hit;
/// its `SendNetworkUpdate` is the caller's (a no-op in ServerInit, before spawn).
#[crate::probe::hit]
pub fn equipment_update(world: &mut World, e: Entity) {
    if world.get::<HorseInventories>(e).is_none() {
        return;
    }
    let gear = gear(world, e);
    let speed = equipment_speed_mod(world, e);
    if let Some(mut v) = world.get_mut::<super::engine::Engine>(e) {
        v.0.horse.equipment_speed_mod = speed;
    }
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

/// port: RidableHorse.SaveContainer (forDisk) — and of `Save`: `numStorageSlots` (= storage capacity),
/// the model's stamina, breed, gait and `equipmentSpeedMod`, the leader's id, the towed entity's. TODO(exact): a horse
/// without a model (a replay's) keeps its record's.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(HorseInventories(storage, equipment)) = world.get::<HorseInventories>(e) else { return };
    let model = world.get::<super::engine::Engine>(e).map(|v| &v.0.horse);
    if model.is_none() && !info.for_disk {
        return;
    }
    let h = msg.horse.get_or_insert_with(|| Box::new(Horse::default()));
    h.num_storage_slots = storage.capacity;
    if info.for_disk {
        h.storage_container = Some(Box::new(crate::item::save::save_container(storage)));
        h.equipment_container = Some(Box::new(crate::item::save::save_container(equipment)));
    }
    if let Some(m) = model {
        (h.stamina, h.max_stamina, h.breed_index) = (m.stamina, m.max_stamina, m.breed);
        if !info.for_disk {
            h.gait = i32::from(m.gait);
            h.equipment_speed_mod = m.equipment_speed_mod;
            h.player_leading_id = NetworkableId(world.get::<super::Vehicle>(e).map_or(0, |v| v.lead.id));
        }
        #[cfg(feature = "physx")]
        if let Some(v) = world.get::<super::Vehicle>(e).filter(|_| crate::item_physics::physx::tow_joints::holds(world, e)) {
            h.tow_entity_id = NetworkableId(v.tow.id);
        }
        h.modifiers = Some(Box::new(super::horse_meal::save(world, e, info.for_disk)));
    }
}
