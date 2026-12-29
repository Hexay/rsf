//! The guns on a recorded WeaponRack: the capture's walk doesn't enter a rack's items, so their held entities are no
//! nodes. The rack's own save has what they are: the item names the held entity and saves its magazine as
//! `contents + 1` (`Item.Save`), the rack's slot has the magazine's size and ammo.

use bevy_ecs::prelude::World;
use rsf_proto::generated::global::{ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{BaseNetworkable, BaseProjectile, Entity as ProtoEntity, HeldEntity, Magazine};

use crate::truth::ItemDefinitions;

/// Appends a record for each racked gun `records` lacks. Like `Vector::around`'s entities it is built, never compared.
pub fn add_guns(world: &World, records: &mut Vec<ProtoEntity>) {
    let uid = |r: &ProtoEntity| r.base_networkable.as_deref().map(|b| b.uid.0);
    let mut guns: Vec<ProtoEntity> = records.iter().flat_map(|r| guns_of(world, r)).collect();
    guns.retain(|g| !records.iter().any(|r| uid(r) == uid(g)));
    records.append(&mut guns);
}

fn guns_of(world: &World, rack: &ProtoEntity) -> Vec<ProtoEntity> {
    let (Some(slots), Some(items)) = (rack.weapon_rack.as_deref(), rack.storage_box.as_deref().and_then(|s| s.contents.as_deref())) else {
        return Vec::new();
    };
    let defs = world.resource::<ItemDefinitions>();
    let gun = |i: &rsf_proto::generated::protobuf::Item| {
        let slot = slots.items.iter().find(|s| s.inventory_slot == i.slot && s.ammo_max > 0)?;
        let prefab_id = defs.get(i.itemid)?.held_entity?;
        let magazine = Magazine { capacity: slot.ammo_max, contents: i.ammo_count.checked_sub(1).filter(|n| *n >= 0)?, ammo_type: slot.ammo_id, ..Default::default() };
        (i.held_entity.0 != 0).then(|| ProtoEntity {
            base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(i.held_entity.0), prefab_id, ..Default::default() })),
            held_entity: Some(Box::new(HeldEntity { item_uid: ItemId(i.uid.0), ..Default::default() })),
            base_projectile: Some(Box::new(BaseProjectile { primary_magazine: Some(Box::new(magazine)), ..Default::default() })),
            ..Default::default()
        })
    };
    items.contents.iter().filter_map(gun).collect()
}
