//! The server side of `rsf_vehicle::inventory::InventoryEnv` and `horse_parts::HorseEnv`.
//! Containers are made into [`WorldEnv::containers`] (the id is the index) and taken by the
//! caller; their `onItemAddedRemoved`/`onDirty` handlers stay the server's loot code
//! (`horse_inventory::loot`). Towing, modifiers and the horse's own invokes have no server side
//! yet: those leaves panic with the vanilla member (see entity_env.rs).

use rsf_vehicle::Vehicle;
use rsf_vehicle::horse_parts::{HorseEnv, Towable};
use rsf_vehicle::horse_save::Modifier;
use rsf_vehicle::inventory::{ContainerSpec, InventoryEnv};
use rsf_vehicle::math::V3;

use super::env::WorldEnv;
use crate::entity::NetIds;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::persist::load::SavedRecord;

impl InventoryEnv for WorldEnv<'_> {
    fn create_container(&mut self, spec: &ContainerSpec) -> u64 {
        let mut c = ItemContainer::server_initialize(0, spec.slots, 0, 0, Accept::Any);
        c.allowed_contents = spec.allowed_contents;
        c.max_stack_size = spec.max_stack_size;
        c.allowed_items = spec.only_allowed_item.flatten().into_iter().collect();
        self.containers.push(c);
        let id = (self.containers.len() - 1) as u64;
        if spec.give_uid {
            self.give_uid(id);
        }
        id
    }

    fn give_uid(&mut self, container: u64) {
        let uid = self.world.resource_mut::<NetIds>().take().0;
        self.containers[container as usize].uid = uid;
    }

    /// From the entity's save record.
    fn load_container(&mut self, container: u64, which: &'static str) {
        let horse = self.world.get::<SavedRecord>(self.e).and_then(|r| r.0.horse.as_deref());
        let saved = match which {
            "horse.equipmentContainer" => horse.and_then(|h| h.equipment_container.as_deref()),
            "horse.storageContainer" => horse.and_then(|h| h.storage_container.as_deref()),
            _ => unimplemented!("ItemContainer.Load from {which}"),
        };
        if let Some(p) = saved.cloned() {
            let accept = self.containers[container as usize].accept;
            self.containers[container as usize] = crate::persist::rehydrate::container(self.world, &p, accept);
        }
    }

    fn set_capacity(&mut self, container: u64, n: i32) {
        self.containers[container as usize].capacity = n;
    }

    fn slot(&mut self, _container: u64, _i: i32) -> Option<u64> {
        unimplemented!("ItemContainer.GetSlot")
    }

    fn sockets_taken(&mut self, _item: u64) -> i32 {
        unimplemented!("ItemModVehicleModule.socketsTaken")
    }

    fn move_to_container(&mut self, _item: u64, _container: u64, _slot: i32, _allow_stack: bool) -> bool {
        unimplemented!("Item.MoveToContainer")
    }

    fn set_can_accept_item(&mut self, container: u64, filter: &'static str) {
        let accept = match filter {
            "RidableHorse.StorageItemFilter" => Accept::Any,
            // TODO(exact): RidableHorse.EquipmentItemFilter (one item per ItemModAnimalEquipment slot)
            "RidableHorse.EquipmentItemFilter" => Accept::Any,
            // TODO(exact): ModularVehicleInventory.ItemFilter (ModuleCanBeAdded) not enforced
            "ModularVehicleInventory.ItemFilter" => Accept::Any,
            _ => unimplemented!("canAcceptItem = {filter}"),
        };
        self.containers[container as usize].accept = accept;
    }

    fn set_slot_is_reserved(&mut self, _container: u64, check: &'static str) {
        match check {
            // TODO(exact): ModularVehicleInventory.SocketIsUsed; ItemContainer has no slot reservation
            "ModularVehicleInventory.SocketIsUsed" => {}
            _ => unimplemented!("slotIsReserved = {check}"),
        }
    }

    fn add_item_added_removed(&mut self, _container: u64, _owner: u64, method: &'static str) {
        unimplemented!("onItemAddedRemoved += {method}")
    }
}

impl HorseEnv for WorldEnv<'_> {
    fn invoke_repeating(&mut self, _ent: u64, method: &'static str, _delay: f32, _repeat: f32) {
        unimplemented!("InvokeRepeating({method})")
    }

    fn tow_detach(&mut self, _ent: u64) {
        unimplemented!("RidableHorse.TowDetach")
    }

    fn on_ragdoll(&mut self, _ent: u64, _start: bool) {
        unimplemented!("RidableHorse.OnRagdollStartServer/EndServer")
    }

    fn update_mount_flags(&mut self, _v: &mut Vehicle) {
        unimplemented!("RidableHorse.UpdateMountFlags")
    }

    fn close_local_flags_scope(&mut self, _v: &mut Vehicle, _old: i32) {
        unimplemented!("FlagsUpdateScope(Local).Dispose")
    }

    fn towable(&mut self, _ent: u64) -> Option<Towable> {
        unimplemented!("RidableHorse.towableEntity")
    }

    fn find_towable(&mut self, _ent: u64, _id: u64) {
        unimplemented!("RidableHorse.towableEntity")
    }

    fn tow_anchor_forward(&mut self, _ent: u64) -> V3 {
        unimplemented!("RidableHorse.TowAnchor")
    }

    fn show_error_toast(&mut self, _player: u64, phrase: &'static str) {
        unimplemented!("BasePlayer.ShowToast({phrase})")
    }

    fn client_rpc_net_id(&mut self, _ent: u64, name: &'static str, id: u64) {
        super::net::group_rpc(self.world, self.e, name, id.to_le_bytes().to_vec());
    }

    fn towing_attach(&mut self, _ent: u64) {
        unimplemented!("TowingAttachment.AttachTo")
    }

    fn modifiers_remove_all(&mut self, _ent: u64) {
        unimplemented!("BaseModifiers.RemoveAll")
    }

    fn modifiers_add(&mut self, _ent: u64, _m: Modifier) {
        unimplemented!("BaseModifiers.Add")
    }

    fn modifiers_all(&mut self, _ent: u64) -> Vec<Modifier> {
        unimplemented!("BaseModifiers.All")
    }

    fn start_health(&mut self, ent: u64) -> f32 {
        let e = self.ent(ent).unwrap_or(self.e);
        let Some(prefab) = self.world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return 0.0 };
        let info = self.world.resource::<crate::truth::Prefabs>().get(prefab).cloned();
        info.map_or(0.0, |i| crate::combat::hurt::start_health(self.world, prefab, &i))
    }

    fn save_container(&mut self, _ent: u64, _for_disk: bool) {
        unimplemented!("RidableHorse.SaveContainer: rsf-server horse_inventory::save takes the message")
    }
}
