//! A loaded modular vehicle's inventory, as `SaveRestore.Load` rebuilds it (the containers are
//! never saved): `PreServerLoad`'s chassis item, `PostServerLoad`'s `GiveUIDs`, and the module
//! items each module's `ModuleEntityAdded` invoke creates.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::modular_car::ModularInventory;
use crate::entity::Networkable;
use crate::item::Item;
use crate::truth::{ItemDefinitions, Prefabs};

/// Each loaded car's chassis item uid, by the car's net id.
#[derive(Resource, Debug, Default)]
pub struct LoadedChassis(HashMap<u64, u64>);

impl LoadedChassis {
    /// port: BaseModularVehicle.PreServerLoad — `new ModularVehicleInventory(giveUID: false)`'s
    /// chassis item, `ItemManager.Create` taking `id` (vanilla's lastUID + 1 mid-registration).
    /// Not registered: `id` ≤ the map entities' base, below every later take, and a window's
    /// live save must not mark ids vanilla gave out at its own boot.
    #[crate::probe::hit]
    pub fn take(&mut self, car: u64, id: u64) {
        crate::determinism::spawnlog::took(id, std::panic::Location::caller());
        self.0.insert(car, id);
    }
}

/// `BaseModularVehicle.AssociatedItemInstance`: a loaded car's chassis item, in no container
/// (`isLoadingSave` skips its move into the chassis container).
#[derive(Component, Debug, Clone)]
pub struct AssociatedItem(pub Item);

fn sockets(world: &World, e: Entity) -> Option<i32> {
    super::prefab(world, e).and_then(|i| i.fields.base.modular.as_ref()).map(|m| m.sockets).filter(|&s| s > 0)
}

/// port: BaseModularVehicle.PostServerLoad — `Inventory.GiveUIDs` on the inventory `PreServerLoad`
/// made (`new ModularVehicleInventory(giveUID: false)`'s two containers), with its chassis item.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, car: Entity) {
    let Some(n) = sockets(world, car) else { return };
    if world.get::<ModularInventory>(car).is_some() {
        return;
    }
    let id = world.get::<Networkable>(car).map(|n| n.id.0);
    let mut env = super::engine::env::WorldEnv::new(world, car);
    let owner = id.unwrap_or(0);
    let inv = rsf_vehicle::modular::ModularInventory {
        module_container: rsf_vehicle::modular_inventory::create_module_inventory(&mut env, owner, false),
        chassis_container: rsf_vehicle::modular::create_chassis_inventory(&mut env, owner, false),
    };
    rsf_vehicle::modular::give_uids(&mut env, &inv);
    let modules = env.containers[inv.module_container as usize].clone();
    let mut chassis = env.containers[inv.chassis_container as usize].clone();
    let item_uid = id.and_then(|id| world.get_resource::<LoadedChassis>()?.0.get(&id).copied());
    let def = world.resource::<ItemDefinitions>().iter().find(|d| d.chassis_sockets == Some(n));
    chassis.allowed_items = def.iter().map(|d| d.itemid).collect();
    let item = def.zip(item_uid).map(|(d, uid)| Item::new(uid, d, 1, 0));
    let mut ent = world.entity_mut(car);
    ent.insert(ModularInventory { modules, chassis, attached: Vec::new() });
    if let Some(item) = item {
        ent.insert(AssociatedItem(item));
    }
}

/// port: BaseModularVehicle.ModuleEntityAdded for a loaded module: `AttachedModuleEntities.Add`,
/// then → ModularVehicleInventory.TrySyncModuleInventory (its socket slot empty): the module item
/// created, condition = the module's health, into the module container. Slot: the first free
/// one, not `TryDeduceSocketIndex`'s socket nearest the module.
#[crate::probe::hit]
pub fn module_added(world: &mut World, car: Entity, module: Entity) {
    let Some(prefab) = world.get::<Networkable>(module).map(|n| n.prefab_id) else { return };
    if world.get::<ModularInventory>(car).is_none() || !world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is("BaseVehicleModule")) {
        return;
    }
    super::attached_modules::loaded(world, car, module);
    let def = world.resource::<ItemDefinitions>().iter().find(|d| d.vehicle_module == Some(prefab)).map(|d| d.itemid);
    let Some(mut item) = def.and_then(|d| crate::item_create::create(world, d, 1)) else { return };
    let health = crate::combat::state::health(world, module);
    if let Some((c, _)) = item.condition.as_mut() {
        *c = health;
    }
    if let Some(mut inv) = world.get_mut::<ModularInventory>(car) {
        let _ = inv.modules.insert(item);
    }
}

/// Every loaded module whose parent is a modular car, in the order `OnChildAdded` queued their
/// `ModuleEntityAdded` invokes (`attached_modules::load_order`).
pub fn modules_added(world: &mut World) {
    for module in super::attached_modules::load_order(world) {
        if world.get::<crate::persist::disk::DiskOnly>(module).is_none() {
            continue;
        }
        if let Some(car) = super::parent_of(world, module).filter(|&c| world.get::<ModularInventory>(c).is_some()) {
            module_added(world, car, module);
        }
    }
}
