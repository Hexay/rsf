//! `IIndustrialStorage` of the industrial nodes: the container entity behind a crafter or a
//! storage adaptor and its input/output slot ranges. Ovens behind an adaptor are not ported
//! (their cooking state is `base::oven`'s): no container.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use crate::deployable::ctx;
use crate::loot::LootInventory;

/// One storage: its node's entity and the entity holding the `ItemContainer`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Storage {
    pub node: Entity,
    pub net_id: u64,
    pub container: Option<Entity>,
    kind: StorageKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum StorageKind {
    Crafter,
    /// An adaptor on a plain container, a locker (local x), or a drop box.
    Adaptor { locker_x: Option<f32>, drop_box: bool },
    /// `Hopper.Container`: its parent StorageContainer's inventory, every slot both ways.
    Hopper,
}

/// The storage behind industrial node `id`.
pub fn of(world: &World, id: u64) -> Option<Storage> {
    let s = world.get_resource::<super::super::IoState>()?;
    let node = *s.ents.get(&id)?;
    let kind = match s.io.nodes.get(&id)?.kind {
        Kind::Crafter => StorageKind::Crafter,
        Kind::StorageAdaptor { .. } => {
            let p = world.get::<crate::weapons::world_object::Parented>(node);
            let locker_x = p.filter(|p| ctx::is(world, p.parent, "Locker")).map(|p| p.local_pos.x);
            let drop_box = p.is_some_and(|p| ctx::is(world, p.parent, "DropBox"));
            StorageKind::Adaptor { locker_x, drop_box }
        }
        Kind::Hopper => StorageKind::Hopper,
        _ => return None,
    };
    let container = match kind {
        StorageKind::Crafter => Some(node),
        StorageKind::Adaptor { .. } | StorageKind::Hopper => super::adaptor::parent(world, node).filter(|&p| !ctx::is(world, p, "BaseOven")),
    };
    let container = container.filter(|&c| world.get::<LootInventory>(c).is_some());
    Some(Storage { node, net_id: id, container, kind })
}

/// The container's capacity, 0 without one.
fn capacity(world: &World, s: &Storage) -> i32 {
    s.container.and_then(|c| world.get::<LootInventory>(c)).map_or(0, |c| c.0.capacity)
}

/// port: Locker.GetIndustrialSlotRange
#[crate::probe::hit]
fn locker_range(x: f32) -> (i32, i32) {
    if x < -0.3 {
        (28, 41)
    } else if x > 0.3 {
        (0, 13)
    } else {
        (14, 27)
    }
}

/// port: IndustrialStorageAdaptor.InputSlotRange
/// port: IndustrialCrafter.InputSlotRange
/// port: Hopper.InputSlotRange
#[crate::probe::hit]
pub fn input_slot_range(world: &World, s: &Storage, slot: i32) -> (i32, i32) {
    match s.kind {
        StorageKind::Crafter if slot == 3 => (0, 3),
        StorageKind::Crafter => (4, 8),
        StorageKind::Adaptor { locker_x: Some(x), .. } => locker_range(x),
        StorageKind::Adaptor { .. } | StorageKind::Hopper => whole(world, s),
    }
}

/// port: IndustrialStorageAdaptor.OutputSlotRange
/// port: IndustrialCrafter.OutputSlotRange
/// port: Hopper.OutputSlotRange
#[crate::probe::hit]
pub fn output_slot_range(world: &World, s: &Storage, slot: i32) -> (i32, i32) {
    match s.kind {
        StorageKind::Crafter if slot == 1 => (0, 3),
        StorageKind::Crafter => (9, 12),
        StorageKind::Adaptor { drop_box: true, .. } => whole(world, s),
        StorageKind::Adaptor { locker_x: Some(x), .. } => locker_range(x),
        StorageKind::Adaptor { .. } | StorageKind::Hopper => whole(world, s),
    }
}

fn whole(world: &World, s: &Storage) -> (i32, i32) {
    if s.container.is_some() { (0, capacity(world, s) - 1) } else { (0, 0) }
}
