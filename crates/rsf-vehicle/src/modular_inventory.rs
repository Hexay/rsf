//! `ModularVehicleInventory`'s module item events and socket checks, `BaseModularVehicle`'s
//! save/load. The module entities and items are the engine's ([`ModularItemEnv`]).

use crate::Vehicle;
use crate::env::traced;
use crate::inventory::{CONTENTS_GENERIC, ContainerSpec};
use crate::modular::{ModularInventory, accept_propagated_damage, code_lock_post_server_load, is_editable_now, module_for_item, socket_is_free};
use crate::module_storage::StorageEnv;

pub trait ModularItemEnv: StorageEnv {
    /// `vehicle.TotalSockets`
    fn total_sockets(&mut self, vehicle: u64) -> i32;
    /// `vehicle.CreatePhysicalModuleEntity(item, item's ItemModVehicleModule, socket)`
    fn create_physical_module_entity(&mut self, vehicle: u64, item: u64, socket: i32);
    /// Bind (`true`) / unbind `OnModuleItemChanged` on `item.OnDirty`.
    fn bind_module_item_dirty(&mut self, item: u64, bind: bool);
    /// `module.SetHealth(value)`
    fn set_module_health(&mut self, module: u64, value: f32);
    /// `item.condition`, `item.position`
    fn item_condition(&mut self, item: u64) -> f32;
    fn item_position(&mut self, item: u64) -> i32;
    /// `entity.Kill()` / `Kill(DestroyMode.Gib)`
    fn kill(&mut self, ent: u64);
    fn kill_gib(&mut self, ent: u64);
    /// `BaseModularVehicle.ModuleHurt(module, info)` (the base class's).
    fn base_module_hurt(&mut self, car: u64, module: u64, hit: Hit);
    /// `module.PropagateDamage`
    fn propagate_damage(&mut self, module: u64) -> bool;
    /// `item.info.category == ItemCategory.Component`
    fn item_is_component(&mut self, item: u64) -> bool;
    /// `item.info.GetComponent<ItemModVehicleModule>()?.socketsTaken`
    fn vehicle_module_sockets(&mut self, item: u64) -> Option<i32>;
    /// `Inventory.TryGetFreeSocket(socketsTaken)`
    fn try_get_free_socket(&mut self, vehicle: u64, sockets_taken: i32) -> i32;
    /// `storage.storageUnitPoint.gameObject.activeSelf`
    fn storage_point_active(&mut self, module: u64) -> bool;
}

/// `HitInfo`'s fields the module ports read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit<'a> {
    /// `damageTypes.types`
    pub damage_types: &'a [f32],
    pub initiator: Option<u64>,
    pub use_protection: bool,
    /// `HitPositionWorld`
    pub hit_position: crate::math::V3,
}

/// port: BaseVehicleModule.Hurt(HitInfo) — `vehicle_module_hurt`: the car's virtual `ModuleHurt`
/// (a modular car's is [`car_module_hurt`]), then `base_hurt`.
pub fn module_hurt(env: &mut dyn ModularItemEnv, module: u64, vehicle_module_hurt: impl FnOnce(&mut dyn ModularItemEnv, u64), base_hurt: impl FnOnce(&mut dyn ModularItemEnv)) {
    if !env.is_transfer_protected(module)
        && let Some(car) = env.module_vehicle(module)
    {
        vehicle_module_hurt(env, car);
    }
    base_hurt(env);
}

/// `ModularCar`'s death damage state: `timeSinceDeath`'s origin, `deathDamageCounter`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarDeath {
    pub death_time: f32,
    pub death_damage_counter: f32,
}

/// port: ModularCar.ModuleHurt(BaseVehicleModule,HitInfo) — a dead car gibs past 600 damage taken
/// more than 1 s after death; a live one spreads non-decay damage (15–40 %).
pub fn car_module_hurt(env: &mut dyn ModularItemEnv, car: u64, module: u64, death: &mut CarDeath, hit: Hit) {
    env.base_module_hurt(car, module, hit);
    if env.is_dead(car) {
        if env.time() - death.death_time > 1.0 {
            for &d in hit.damage_types {
                death.death_damage_counter += d;
            }
        }
        if death.death_damage_counter > 600.0 && !env.is_destroyed(car) {
            env.kill_gib(car);
        }
    } else if env.propagate_damage(module) && hit.damage_types.get(crate::entity::damage::DECAY).copied().unwrap_or(0.0) == 0.0 {
        propagate_damage_to_modules(env, car, hit, 0.15, 0.4, Some(module));
    }
}

/// port: BaseModularVehicle.ModuleCanBeAdded(Item,Int32,String&) — `Err(failureReason)`; a
/// negative socket takes `TryGetFreeSocket`.
pub fn module_can_be_added(env: &mut dyn ModularItemEnv, vehicle: u64, inv: &ModularInventory, module_item: Option<u64>, mut socket_index: i32) -> Result<(), &'static str> {
    let Some(item) = module_item else {
        return Err("Module item is null");
    };
    if !env.item_is_component(item) {
        return Err("Not a component type item");
    }
    let Some(sockets_taken) = env.vehicle_module_sockets(item) else {
        return Err("Not the right item module type");
    };
    if socket_index < 0 {
        socket_index = env.try_get_free_socket(vehicle, sockets_taken);
    }
    if !sockets_are_free(env, vehicle, inv, socket_index, sockets_taken, Some(item)) {
        return Err("One or more desired sockets already in use");
    }
    Ok(())
}

/// port: Rust.Modular.ModularVehicleInventory.CreateModuleInventory(BaseModularVehicle,Boolean)
pub fn create_module_inventory(env: &mut dyn ModularItemEnv, vehicle: u64, give_uid: bool) -> u64 {
    rsf_vectors::cover::hit("Rust.Modular.ModularVehicleInventory.CreateModuleInventory");
    let spec = ContainerSpec {
        entity_owner: vehicle,
        allowed_contents: CONTENTS_GENERIC,
        only_allowed_item: None,
        max_stack_size: 1,
        slots: env.total_sockets(vehicle),
        give_uid,
        on_item_added_removed: Some("ModularVehicleInventory.OnSocketInventoryAddRemove"),
        on_dirty: None,
    };
    let c = env.create_container(&spec);
    env.set_can_accept_item(c, "ModularVehicleInventory.ItemFilter");
    env.set_slot_is_reserved(c, "ModularVehicleInventory.SocketIsUsed");
    c
}

/// port: Rust.Modular.ModularVehicleInventory.ItemFilter(BasePlayer,Item,Int32)
pub fn item_filter(env: &mut dyn ModularItemEnv, vehicle: u64, inv: &ModularInventory, item: Option<u64>, target_slot: i32) -> bool {
    module_can_be_added(env, vehicle, inv, item, target_slot).is_ok()
}

/// port: VehicleModuleStorage.Hurt(HitInfo) — the crude-oil explosion check, then `base_hurt`.
pub fn storage_hurt(env: &mut dyn ModularItemEnv, s: &mut crate::module_storage::ModuleStorage, hit: Hit, creator: Option<u64>, base_hurt: impl FnOnce(&mut dyn ModularItemEnv)) {
    crate::module_storage::try_spawn_explosion(env, s, hit.damage_types, creator);
    base_hurt(env);
}

/// port: Rust.Modular.ModularVehicleInventory.OnSocketInventoryAddRemove(Item,Boolean,BasePlayer)
pub fn on_socket_inventory_add_remove(env: &mut dyn ModularItemEnv, vehicle: u64, item: u64, added: bool) {
    if added {
        let pos = env.item_position(item);
        module_item_added(env, vehicle, item, pos);
    } else {
        module_item_removed(env, vehicle, Some(item));
    }
}

/// port: VehicleModuleStorage.Spawn() — past `base.Spawn`.
pub fn storage_spawn(env: &mut dyn ModularItemEnv, s: &mut crate::module_storage::ModuleStorage) {
    if !env.is_loading_save() && env.storage_point_active(s.id) {
        crate::module_storage::create_storage_entity(env, s);
    }
}

/// port: Rust.Modular.ModularVehicleInventory.SocketsAreFree(Int32,Int32,Item)
pub fn sockets_are_free(env: &mut dyn ModularItemEnv, vehicle: u64, inv: &ModularInventory, first_index: i32, sockets_taken: i32, module_item: Option<u64>) -> bool {
    if first_index < 0 || first_index + sockets_taken > env.total_sockets(vehicle) {
        return false;
    }
    (first_index..first_index + sockets_taken).all(|i| socket_is_free(env, inv, i, module_item))
}

/// port: Rust.Modular.ModularVehicleInventory.ModuleItemAdded(Item,Int32)
pub fn module_item_added(env: &mut dyn ModularItemEnv, vehicle: u64, item: u64, socket_index: i32) {
    if !env.is_loading_save() && module_for_item(env, vehicle, Some(item)).is_none() {
        env.create_physical_module_entity(vehicle, item, socket_index);
    }
    env.bind_module_item_dirty(item, true);
}

/// port: Rust.Modular.ModularVehicleInventory.ModuleItemRemoved(Item) — the error/debug logs are not
/// ported.
pub fn module_item_removed(env: &mut dyn ModularItemEnv, vehicle: u64, item: Option<u64>) {
    let Some(item) = item else {
        return;
    };
    env.bind_module_item_dirty(item, false);
    if let Some(m) = module_for_item(env, vehicle, Some(item)) {
        env.kill(m);
    }
}

/// port: Rust.Modular.ModularVehicleInventory.OnModuleItemChanged(Item)
pub fn on_module_item_changed(env: &mut dyn ModularItemEnv, vehicle: u64, item: u64) {
    let Some(m) = module_for_item(env, vehicle, Some(item)) else {
        return;
    };
    let c = env.item_condition(item);
    env.set_module_health(m, c);
    let pos = env.item_position(item);
    if env.first_socket_index(m) != pos {
        module_item_removed(env, vehicle, Some(item));
        module_item_added(env, vehicle, item, pos);
    }
}

/// port: BaseModularVehicle.Save(SaveInfo) — `modularVehicle.editable`.
pub fn modular_vehicle_save(env: &mut dyn ModularItemEnv, vehicle: u64, in_editable_location: bool) -> bool {
    is_editable_now(env, vehicle, in_editable_location)
}

/// port: BaseModularVehicle.Load(LoadInfo) — only `base.Load` (it reads `modularVehicle` and drops it).
pub fn modular_vehicle_load(env: &mut dyn ModularItemEnv, vehicle: u64) {
    env.base_load(vehicle);
}

/// port: ModularCar.PostServerLoad() — `CarLock.PostServerLoad`, then a dead car is killed.
pub fn car_post_server_load(env: &mut dyn ModularItemEnv, v: &mut Vehicle) {
    env.base_post_server_load(v.id);
    code_lock_post_server_load(env, v);
    if env.is_dead(v.id) {
        env.kill(v.id);
    }
}

/// port: ModularCar.PropagateDamageToModules(HitInfo,Single,Single,BaseVehicleModule) —
/// one `Random.Range` per module reached.
pub fn propagate_damage_to_modules(env: &mut dyn ModularItemEnv, car: u64, hit: Hit, min_pct: f32, max_pct: f32, ignore: Option<u64>) {
    const SITE: &str = "ModularCar.PropagateDamageToModules";
    rsf_vectors::cover::hit(SITE);
    let Hit { damage_types, initiator, use_protection, .. } = hit;
    traced(env, SITE, Some(car), &[], |env| {
        for m in env.attached_modules(car) {
            if Some(m) == ignore || env.health(m) <= 0.0 {
                continue;
            }
            if env.is_dead(car) {
                break;
            }
            let num = env.random_range_at(SITE, min_pct, max_pct);
            for (i, &d) in damage_types.iter().enumerate() {
                if d > 0.0 {
                    accept_propagated_damage(env, m, (d as f64 * num as f64) as f32, i, initiator, use_protection);
                }
                if env.is_dead(car) {
                    break;
                }
            }
        }
        // the recorded call spans the nested OnModuleDamaged draws, which ours stops short of
        env.random_end_call(SITE);
    });
}
