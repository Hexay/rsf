//! `StorageContainer.Save` / `Load` over `item::ItemContainer` (persist/disk.rs does the save
//! inline today).

use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::item::save::{load_container, save_container};
use crate::truth::ItemDefinitions;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, StorageBox};

/// port: StorageContainer.Save — the disk save's `storageBox` (`Err`: the warning for a
/// storage without inventory). TODO(exact): needs BaseEntity.Save first.
#[crate::probe::hit]
pub fn save(inventory: Option<&ItemContainer>, for_disk: bool, msg: &mut ProtoEntity) -> Result<(), &'static str> {
    if !for_disk {
        return Ok(());
    }
    let Some(inv) = inventory else { return Err("Storage container without inventory: ") };
    msg.storage_box = Some(Box::new(StorageBox { contents: Some(Box::new(save_container(inv))) }));
    Ok(())
}

/// port: StorageContainer.Load — the saved contents into the inventory, capacity back to the
/// prefab's `inventorySlots`. TODO(exact): needs BaseEntity.Load first; `canAcceptItem` stays
/// the inventory's own.
#[crate::probe::hit]
pub fn load(inventory: Option<&mut ItemContainer>, msg: &ProtoEntity, defs: &ItemDefinitions, inventory_slots: i32) -> Result<(), &'static str> {
    let Some(sb) = msg.storage_box.as_deref() else { return Ok(()) };
    let Some(inv) = inventory else { return Err("Storage container without inventory: ") };
    if let Some(c) = sb.contents.as_deref() {
        let accept: Accept = inv.accept;
        *inv = load_container(c, defs, accept);
    }
    inv.capacity = inventory_slots;
    Ok(())
}
