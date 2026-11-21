//! Child-entity hooks: the fuel tank's `CheckNewChild` (ground vehicles, DPV), modular mass and
//! centre of mass, `BaseModularVehicle`'s tick and `VehicleModuleSeating`'s attach.

use crate::dpv::set_fuel_update_inventory_callback;
use crate::fuel::FuelSystem;
use crate::inventory::InventoryEnv;
use crate::math::{V3, add, scale};
use crate::modular::is_editable_now;
use crate::vehicle_base::{ModularBaseEnv, ModuleAttach, VehicleBase, VehicleBaseEnv, module_added, on_child_added, set_com, set_mass};

const RESERVED6: i32 = 0x4000;

pub trait ChildEnv: VehicleBaseEnv + InventoryEnv {
    /// `entity.prefabID`
    fn prefab_id(&mut self, ent: u64) -> u32;
    /// `isSpawned`
    fn spawned(&mut self, ent: u64) -> bool;
    /// `(child as StorageContainer).inventory` (`None`: not a storage container).
    fn storage_inventory(&mut self, ent: u64) -> Option<u64>;
    /// `inventory.onItemAddedRemoved = method` (replaces, not combines).
    fn set_item_added_removed(&mut self, container: u64, owner: u64, method: &'static str);
}

/// port: EntityFuelSystem.CheckNewChild(BaseEntity) — `owner` is the vehicle whose callback binds.
pub fn fuel_check_new_child(env: &mut dyn ChildEnv, fs: &mut FuelSystem, fuel_storage_id: u32, owner: u64, child: u64) -> bool {
    if env.prefab_id(child) != fuel_storage_id {
        return false;
    }
    if let Some(inv) = env.storage_inventory(child) {
        fs.tank = Some(child);
        env.set_item_added_removed(inv, owner, "EntityFuelSystem.OnFuelAddedRemoved");
    }
    true
}

/// port: GroundVehicle.OnChildAdded(BaseEntity) — `fs`/`fuel_storage_id`: `GetFuelSystem()` (`None`: none).
pub fn ground_on_child_added(env: &mut dyn ChildEnv, ent: u64, b: &mut VehicleBase, fs: Option<(&mut FuelSystem, u32)>, child: u64) {
    on_child_added(env, ent, b, child);
    if env.spawned(ent)
        && let Some((fs, id)) = fs
    {
        fuel_check_new_child(env, fs, id, ent, child);
    }
}

/// port: DiverPropulsionVehicle.OnChildAdded(BaseEntity)
pub fn dpv_on_child_added(env: &mut dyn ChildEnv, ent: u64, b: &mut VehicleBase, fs: &mut FuelSystem, fuel_storage_id: u32, child: u64) {
    on_child_added(env, ent, b, child);
    if env.spawned(ent) && fuel_check_new_child(env, fs, fuel_storage_id, ent, child) {
        // TODO(exact): vanilla passes `child as StorageContainer` (null throws in SetFuelUpdateInventoryCallback)
        if let Some(inv) = env.storage_inventory(child) {
            set_fuel_update_inventory_callback(env, inv, ent);
        }
    }
}

pub trait ModularMassEnv: ModularBaseEnv {
    /// `transform.InverseTransformPoint(p)`
    fn modular_inverse_transform_point(&mut self, ent: u64, p: V3) -> V3;
    /// `GetCOMMultiplier()` (virtual).
    fn com_multiplier(&mut self, ent: u64) -> V3;
    /// `rigidBody.isKinematic`
    fn modular_body_kinematic(&mut self, ent: u64) -> bool;
    /// Each `mountPoints[i].mountable` of a seating module.
    fn module_seats(&mut self, module: u64) -> Vec<Option<u64>>;
    /// `modularCarSeat.associatedSeatingModule = module`
    fn set_seat_module(&mut self, seat: u64, module: u64);
    /// `moduleAddActions[module] = () => ModuleEntityAdded(module); module.Invoke(action, 0)`
    fn invoke_module_entity_added(&mut self, module: u64);
}

/// `BaseModularVehicle`'s mass state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mass {
    pub total: f32,
    pub real_local_com: V3,
}

/// port: BaseModularVehicle.AddMass(Single,Vector3,Vector3)
pub fn add_mass(env: &mut dyn ModularMassEnv, ent: u64, m: &mut Mass, module_mass: f32, module_com: V3, module_world_pos: V3) {
    let vector = add(env.modular_inverse_transform_point(ent, module_world_pos), module_com);
    let (mass, com) = if m.total == 0.0 {
        (module_mass, vector)
    } else {
        let num = m.total + module_mass;
        (num, add(scale(m.real_local_com, (m.total as f64 / num as f64) as f32), scale(vector, (module_mass as f64 / num as f64) as f32)))
    };
    set_mass(env, ent, &mut m.total, mass);
    let mult = env.com_multiplier(ent);
    set_com(env, ent, &mut m.real_local_com, com, mult);
}

/// port: BaseModularVehicle.InitShared() — past `base.InitShared`; `mass`/`centre_of_mass` are the prefab's.
pub fn modular_init_shared(env: &mut dyn ModularMassEnv, ent: u64, m: &mut Mass, mass: f32, centre_of_mass: V3, has_inited: &mut bool) {
    let p = env.position(ent);
    add_mass(env, ent, m, mass, centre_of_mass, p);
    *has_inited = true;
    for module in env.attached_modules(ent) {
        env.refresh_conditionals(module, false);
    }
}

/// port: BaseModularVehicle.OnChildAdded(BaseEntity) — `base` is GroundVehicle's; a module gets
/// `ModuleEntityAdded(module)` invoked on it at 0 s (kept in `moduleAddActions`).
pub fn modular_on_child_added(env: &mut dyn ModularMassEnv, child: u64, base: impl FnOnce(&mut dyn ModularMassEnv)) {
    base(env);
    if env.is_a(child, "BaseVehicleModule") {
        env.invoke_module_entity_added(child);
    }
}

/// port: BaseModularVehicle.VehicleFixedUpdate() — `base` is `GroundVehicle.VehicleFixedUpdate`.
pub fn modular_fixed_update(env: &mut dyn ModularMassEnv, ent: u64, prev_editable: &mut bool, in_editable_location: bool, base: impl FnOnce(&mut dyn ModularMassEnv)) {
    base(env);
    let editable = is_editable_now(env, ent, in_editable_location);
    if editable != *prev_editable {
        env.send_network_update(ent);
        *prev_editable = is_editable_now(env, ent, in_editable_location);
    }
    let k = env.modular_body_kinematic(ent);
    env.set_flag_scoped(ent, RESERVED6, k);
}

/// port: VehicleModuleSeating.ModuleAdded(BaseModularVehicle,Int32) — `Car` / `VehicleLockUser` are
/// the vehicle itself.
pub fn seating_module_added(env: &mut dyn ModularMassEnv, module: u64, a: &mut ModuleAttach, vehicle: u64, first_socket_index: i32) {
    module_added(env, module, a, vehicle, first_socket_index);
    let seats = env.module_seats(module);
    if seats.is_empty() {
        return;
    }
    for seat in seats.into_iter().flatten() {
        if env.is_a(seat, "ModularCarSeat") {
            env.set_seat_module(seat, module);
        }
    }
}
