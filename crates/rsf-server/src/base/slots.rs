//! `BaseEntity.entitySlots` (the lock slot) and slot children: a lock is parented to its door,
//! box or cupboard at the slot's anchor bone (`GetSlotAnchorName`), shares its network group,
//! and dies with it.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, EntitySlots, ParentInfo};

use crate::entity::{NetId, NetIndex, NetworkDirty, Networkable};
use crate::truth::Prefabs;

/// `BaseEntity.Slot`.
pub const LOCK: i32 = 0;
pub const FIRE_MOD: i32 = 1;
pub const UPPER_MODIFIER: i32 = 2;
pub const CENTER_DECORATION: i32 = 5;
pub const LOWER_CENTER_DECORATION: i32 = 6;
pub const STORAGE_MONITOR: i32 = 7;
const COUNT: usize = 8;

/// `entitySlots`: the entity in each slot.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Slots(pub [Option<NetId>; COUNT]);

/// A slot child: `parentEntity` and `parentBone` (`StringPool.Get(anchor)`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[component(
    on_insert = crate::children::kids::on_insert::<Child>,
    on_discard = crate::children::kids::on_discard::<Child>,
    on_remove = crate::children::links::on_unlink::<Child>
)]
pub struct Child {
    pub parent: NetId,
    pub bone: u32,
}

/// port: BaseEntity.GetSlotAnchorName — the slot's name, lowercased.
#[crate::probe::hit]
pub fn anchor_name(slot: i32) -> &'static str {
    match slot {
        LOCK => "lock",
        FIRE_MOD => "firemod",
        UPPER_MODIFIER => "uppermodifier",
        3 => "middlemodifier",
        4 => "lowermodifier",
        CENTER_DECORATION => "centerdecoration",
        LOWER_CENTER_DECORATION => "lowercenterdecoration",
        _ => "storagemonitor",
    }
}

/// `BaseEntity.Slot` by its enum name (`Count` is 8).
pub fn by_name(name: &str) -> Option<i32> {
    (0..COUNT as i32).find(|&s| anchor_name(s).eq_ignore_ascii_case(name)).or((name == "Count").then_some(COUNT as i32))
}

/// port: BaseEntity.HasSlot — the overrides of the types base life ports (Door, StorageContainer,
/// BuildingPrivlidge, BaseOven).
#[crate::probe::hit]
pub fn has_slot(world: &World, e: Entity, slot: i32) -> bool {
    let Some(info) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
    else {
        return false;
    };
    let base = &info.fields.base;
    if let Some(d) = &base.door {
        return (slot == LOCK && d.can_take_lock)
            || slot == UPPER_MODIFIER
            || (slot == CENTER_DECORATION && d.can_take_closer)
            || (slot == LOWER_CENTER_DECORATION && d.can_take_knocker);
    }
    if info.is("BuildingPrivlidge") && slot == LOCK {
        return true;
    }
    (slot == LOCK && base.storage_lockable) || (slot == STORAGE_MONITOR && base.storage_monitorable)
}

/// port: BaseEntity.GetSlot
#[crate::probe::hit]
pub fn get_slot(world: &World, e: Entity, slot: i32) -> Option<Entity> {
    let id = world.get::<Slots>(e)?.0.get(slot as usize).copied().flatten()?;
    world.resource::<NetIndex>().0.get(&id).copied()
}

/// port: BaseEntity.GetLock
#[crate::probe::hit]
pub fn get_lock(world: &World, e: Entity) -> Option<Entity> {
    get_slot(world, e, LOCK)
}

/// port: BaseEntity.SetSlot — then `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn set_slot(world: &mut World, e: Entity, slot: i32, child: Option<NetId>) {
    let mut slots = world.get::<Slots>(e).copied().unwrap_or_default();
    slots.0[slot as usize] = child;
    world.entity_mut(e).insert((slots, NetworkDirty));
}

/// The slot children of `parent` in add order (`BaseEntity.children` of slot deployables).
pub fn children_of(world: &mut World, parent: NetId) -> Vec<Entity> {
    let of = |&(_, e): &(NetId, Entity)| world.get::<Child>(e).is_some_and(|c| c.parent == parent);
    let mut v: Vec<_> = crate::children::kids::candidates(world, None, Some(parent)).filter(of).collect();
    if let Some(p) = world.resource::<crate::entity::NetIndex>().0.get(&parent).copied() {
        crate::children::links::sort_in_add_order(world, p, &mut v);
    } else {
        v.sort_by_key(|(id, _)| *id);
    }
    // a restored record under the same parent names the child a second time
    v.dedup();
    v.into_iter().map(|(_, e)| e).collect()
}

/// The parent entity of a slot child.
pub fn parent_of(world: &World, e: Entity) -> Option<Entity> {
    let id = world.get::<Child>(e)?.parent;
    world.resource::<NetIndex>().0.get(&id).copied()
}

/// port: BaseEntity.Save — `parent` of a child; `entitySlots` when any slot is taken
/// (`HasAnySlot`).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(c) = world.get::<Child>(e) {
        msg.parent = Some(Box::new(ParentInfo {
            uid: NetworkableId(c.parent.0),
            bone: c.bone,
        }));
    }
    let Some(s) = world.get::<Slots>(e).filter(|s| s.0.iter().any(Option::is_some)) else {
        return;
    };
    let id = |i: usize| NetworkableId(s.0[i].map_or(0, |n| n.0));
    msg.entity_slots = Some(Box::new(EntitySlots {
        slot_lock: id(0),
        slot_fire_mod: id(1),
        slot_upper_modification: id(2),
        center_decoration: id(5),
        lower_center_decoration: id(6),
        storage_monitor: id(7),
    }));
}
