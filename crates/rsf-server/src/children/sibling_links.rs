//! What a prefab's nested entities know of each other: wires, a lift's floors, a card table's storages, a slot machine's stake.
//! `children.json` names them by the dump's net ids, so each reference is looked up among the root's own children.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;

use super::templates::{Attach, ChildDef};
use crate::deployable::ctx;
use crate::deployable::elevator::{self, statics};
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetworkDirty, Networkable};

/// Dumped net id → the child it is now.
type Siblings = HashMap<u64, Entity>;

fn dumped(d: &ChildDef) -> Option<u64> {
    d.disk.base_networkable.as_ref().map(|n| n.uid.0).filter(|&u| u != 0)
}

fn id_of(world: &World, all: &Siblings, dumped: NetworkableId) -> Option<NetId> {
    Some(world.get::<Networkable>(*all.get(&dumped.0)?)?.id)
}

/// `made[i]` is `defs[i]`'s entity, where one was spawned.
pub fn link(world: &mut World, root: Entity, defs: &[ChildDef], made: &[Option<Entity>]) {
    let kids: Vec<(&ChildDef, Entity)> = defs.iter().zip(made).filter_map(|(d, m)| Some((d, (*m)?))).collect();
    let all: Siblings = kids.iter().filter_map(|&(d, e)| Some((dumped(d)?, e))).collect();
    for &(d, e) in &kids {
        records(world, &all, d, e);
    }
    // a city's and a caboose's; what a root's own Spawn makes (a cargo ship's speakers) it wires itself
    wires(world, &all, &kids);
    if ctx::is(world, root, "DeepSeaFloatingCity") {
        lifts(world, &all, &kids);
        detach(world, &kids);
    }
}

/// A player storage's `cardTableRef`, a slot machine's `StorageInstance`.
fn records(world: &mut World, all: &Siblings, d: &ChildDef, e: Entity) {
    let table = d.disk.simple_uid.as_ref().filter(|_| ctx::is(world, e, "CardGamePlayerStorage")).and_then(|s| id_of(world, all, s.uid));
    if let (Some(id), Some(mut r)) = (table, world.get_mut::<Restored>(e))
        && let Some(s) = r.0.simple_uid.as_mut()
    {
        s.uid = NetworkableId(id.0);
    }
    if let Some(&storage) = d.disk.slot_machine.as_ref().and_then(|s| all.get(&s.storage_id.0)) {
        crate::deployable::games::slot_machine::set_storage(world, e, storage);
    }
}

/// The prefab's `IOSlot.connectedTo` between nested entities.
/// TODO(exact): vanilla has them before the first Spawn, so its first snapshots already carry those to earlier siblings.
fn wires(world: &mut World, all: &Siblings, kids: &[(&ChildDef, Entity)]) {
    let mut wires = Vec::new();
    for &(d, e) in kids.iter().filter(|(d, _)| d.embedded) {
        let Some(io) = d.disk.io_entity.as_deref() else { continue };
        for (slot, o) in io.outputs.iter().enumerate() {
            if let Some(to) = id_of(world, all, o.connected_id) {
                wires.push((ctx::net_id(world, e), slot, to.0, o.connected_to_slot));
            }
        }
    }
    if !wires.is_empty() {
        crate::io::map_wires::wire_map(world, &wires);
    }
}

/// What ElevatorStatic's Spawn leaves: a shaft's floors, and the lift its Reserved1 made (a template child here).
fn lifts(world: &mut World, all: &Siblings, kids: &[(&ChildDef, Entity)]) {
    for &(d, lift) in kids {
        let Some(&top) = d.disk.elevator_lift.as_ref().and_then(|l| all.get(&l.owner.0)) else { continue };
        let (Some(owner), Some(id)) = (world.get::<Networkable>(top).map(|n| n.id), world.get::<Networkable>(lift).map(|n| n.id)) else { continue };
        statics::update_floor_positions(world, top);
        elevator::update_state(world, top, |s| s.lift = Some(id));
        world.entity_mut(lift).insert((elevator::Lift { owner }, NetworkDirty));
        crate::item_physics::net_position::start_synced(world, lift);
    }
}

/// port: EntityParentSettings.TryDetachChildren — with `TriggerPostMapEntitySpawn`, which the dump shows on the cities
/// (a zipline's arrival point comes from nowhere else).
#[crate::probe::hit]
fn detach(world: &mut World, kids: &[(&ChildDef, Entity)]) {
    for &(_, e) in kids.iter().filter(|(d, _)| d.embedded && matches!(d.attach, Attach::Loose)) {
        world.entity_mut(e).insert(NetworkDirty);
        crate::io::map_wires::post_map_entity_spawn(world, e);
        crate::entity::map_post::elevator_static(world, e);
        crate::vehicle::zipline::post_map_entity_spawn(world, e);
    }
}
