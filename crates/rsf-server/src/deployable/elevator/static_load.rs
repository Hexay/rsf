//! ElevatorStatic's Save/Load and PostServerLoad. A disk load rebuilds each shaft a second after
//! load (`Invoke(UpdateFloorPositions, 1f)`); a live snapshot (a replay window: vanilla never
//! loaded it) takes the shaft from the top's saved `floorList`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::Elevator as ProtoElevator;

use super::statics::{StaticFloors, set_shaft};
use crate::base::flags::RESERVED3;
use crate::deployable::ctx;
use crate::entity::{NetId, Networkable};

/// `FloorNumberDisplay` (set per scene instance; a fresh map's is None, 0).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct FloorDisplay(pub i32);

/// A live snapshot's saved `floorList`, resolved in [`post_server_load`].
#[derive(Component, Debug, Clone, Default, PartialEq)]
struct SavedFloors(Vec<NetId>);

pub fn is(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "ElevatorStatic")
}

fn live_save(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save)
}

/// port: ElevatorStatic.Load — from disk Reserved3 (the arrival pulse) clears; `floorDisplay`.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, m: &ProtoElevator) {
    let live = live_save(world);
    if !live {
        crate::base::flags::set_local(world, e, RESERVED3, false);
    }
    let mut ent = world.entity_mut(e);
    ent.insert(FloorDisplay(m.floor_display));
    if live && !m.floor_list.is_empty() {
        ent.insert(SavedFloors(m.floor_list.iter().map(|n| NetId(n.0)).collect()));
    }
}

/// port: ElevatorStatic.Save — the top's `floorList` (valid floors), `floorDisplay`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, m: &mut ProtoElevator) {
    if crate::emit::live::getters::elevator_is_top(world, e)
        && let Some(f) = world.get::<StaticFloors>(e)
    {
        m.floor_list = f.0.iter().filter_map(|&x| world.get::<Networkable>(x)).map(|n| NetworkableId(n.id.0)).collect();
    }
    m.floor_display = world.get::<FloorDisplay>(e).map_or(0, |d| d.0);
}

/// Every ElevatorStatic's [`post_server_load_on`], in net id order.
pub fn post_server_load(world: &mut World) {
    let mut es: Vec<(u64, Entity)> =
        world.query::<(Entity, &Networkable)>().iter(world).filter(|&(e, _)| is(world, e)).map(|(e, n)| (n.id.0, e)).collect();
    es.sort_unstable();
    for (_, e) in es {
        post_server_load_on(world, e);
    }
}

/// port: ElevatorStatic.PostServerLoad — `Invoke(UpdateFloorPositions, 1f)`.
#[crate::probe::hit]
pub fn post_server_load_on(world: &mut World, e: Entity) {
    if !live_save(world) {
        return super::lift::schedule_update_floor_positions(world, e);
    }
    let Some(SavedFloors(ids)) = world.entity_mut(e).take::<SavedFloors>() else { return };
    let index = world.resource::<crate::entity::NetIndex>();
    let floors: Vec<Entity> = ids.iter().filter_map(|id| index.0.get(id).copied()).collect();
    set_shaft(world, e, floors);
}
