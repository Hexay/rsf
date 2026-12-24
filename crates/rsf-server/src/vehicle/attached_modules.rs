//! `BaseModularVehicle.AttachedModuleEntities`: a car's modules in the order `ModuleEntityAdded`
//! added them (`List.Add`; `ModuleEntityRemoved`'s `Remove` keeps the rest's order). Kept in
//! [`ModularInventory::attached`]; every vanilla loop over the list reads [`attached`].
//!
//! Vanilla's add is `OnChildAdded`'s `Invoke(ModuleEntityAdded, 0)`, so the order is the invokes'
//! run order: a fresh car's sockets in spawn order, a booted save's modules in file order (each
//! record's `Load` → `SetParent` → `AddChild`; one LateUpdate runs the queued adds in order).

use bevy_ecs::prelude::*;

use super::modular_car::ModularInventory;
use crate::entity::Networkable;
use crate::persist::save_list::{SaveList, Slot};

fn is_module(world: &World, e: Entity) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is("BaseVehicleModule"))
}

/// port: BaseModularVehicle.ModuleEntityAdded — its `AttachedModuleEntities.Add` (once per module).
/// TODO(exact): added at the spawn; vanilla's add is the next LateUpdate's 0 s invoke.
#[crate::probe::hit]
pub fn added(world: &mut World, car: Entity, module: Entity) {
    join(world, car, module, super::conditionals::camper::post_conditional_refresh);
}

/// A loaded module's add. A live save's modules were in the running vanilla's `AttachedModuleEntities`,
/// where ModuleEntityAdded returns at once: list and body are rebuilt, but nothing is re-placed (the saved
/// local poses carry the rounding of the car's pose at the real add). A booted save's add runs in full.
/// TODO(exact): a module whose add was still queued when the live save was written.
pub fn loaded(world: &mut World, car: Entity, module: Entity) {
    if live_save(world) {
        join(world, car, module, |_, _| {});
    } else {
        added(world, car, module);
    }
}

/// Whether the save is a running server's (a replay window's), not a booted one.
pub fn live_save(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save)
}

fn join(world: &mut World, car: Entity, module: Entity, post_refresh: fn(&mut World, Entity)) {
    if !is_module(world, module) {
        return;
    }
    let Some(mut inv) = world.get_mut::<ModularInventory>(car) else { return };
    if inv.attached.contains(&module) {
        return;
    }
    inv.attached.push(module);
    // a load's modules were restored parented: their shapes join here if the car's creation didn't see them
    super::car_body_live::attach(world, car, module);
    // ModuleAdded's RefreshConditionals, AddMass, RefreshModulesExcept: each conditional's collider leaving the
    // body is a mass update about the centre of mass of that moment
    super::conditionals::refresh_modules(world, car, |m| m == module);
    post_refresh(world, module);
    super::car_body_live::change_mass(world, car, module, true);
    super::conditionals::refresh_modules(world, car, |m| m != module);
    for m in attached(world, car).into_iter().filter(|&m| m != module) {
        post_refresh(world, m);
    }
}

/// `AttachedModuleEntities`: the added modules still parented to `car`.
pub fn attached(world: &World, car: Entity) -> Vec<Entity> {
    let Some(inv) = world.get::<ModularInventory>(car) else { return Vec::new() };
    inv.attached.iter().copied().filter(|&m| world.get_entity(m).is_ok() && crate::children::parent_of(world, m) == Some(car)).collect()
}

/// `car`'s attached modules as net ids.
pub fn attached_ids(world: &World, car: Entity) -> Vec<u64> {
    attached(world, car).into_iter().filter_map(|m| world.get::<Networkable>(m).map(|n| n.id.0)).collect()
}

/// The list as a vector's `pre` recorded it (net ids); ids that aren't `car`'s modules are dropped.
pub fn set_attached(world: &mut World, car: Entity, ids: &[u64]) {
    let index = &world.resource::<crate::entity::NetIndex>().0;
    let list: Vec<Entity> = ids.iter().filter_map(|&id| index.get(&crate::entity::NetId(id)).copied()).collect();
    let list: Vec<Entity> = list.into_iter().filter(|&m| is_module(world, m) && crate::children::parent_of(world, m) == Some(car)).collect();
    if let Some(mut inv) = world.get_mut::<ModularInventory>(car) {
        inv.attached = list;
    }
}

/// The loaded modules in the order their `ModuleEntityAdded` invokes ran: a booted save's file
/// order (`saveList` = the records' load order). A live save (a replay window, a vector's `pre`)
/// in net id order. TODO(exact): a live save's order is the running vanilla's history (each car's
/// spawn order, or its boot save's file order); botfarm's boot saves and live spawns are both net
/// id order (out/car-rigidbody/savorder.txt: only slot-reused window saves differ).
pub fn load_order(world: &mut World) -> Vec<Entity> {
    if !live_save(world) && let Some(list) = world.get_resource::<SaveList>() {
        return list.iter().filter_map(|s| if let Slot::Live(e) = s { Some(*e) } else { None }).collect();
    }
    let mut es: Vec<(u64, Entity)> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    es.sort_unstable();
    es.into_iter().map(|(_, e)| e).collect()
}
