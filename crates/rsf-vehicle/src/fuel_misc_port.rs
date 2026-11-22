//! The fuel systems' instance refs (`EntityFuelSystem`, `HumanFuelSystem`) and which fuel system /
//! engine controller a ground vehicle builds. Breadth pass: unwired.

use crate::math::V3;

/// `BaseEntity.Flags.Reserved5`
const RESERVED5: i32 = 0x800;

/// `EntityRef` validity for the fuel systems.
pub trait FuelRefEnv {
    /// `EntityRef.Get(true)` then `IsValid()`: the entity when it resolves and is valid.
    fn resolve_valid(&mut self, uid: u64) -> Option<u64>;
    /// `EntityRef.Get(true)` without a validity check (a destroyed entity still resolves).
    fn resolve(&mut self, uid: u64) -> Option<u64>;
    /// `inventory.GetSlot(0)` of a storage container.
    fn slot0(&mut self, container: u64) -> Option<u64>;
    /// `BaseVehicle.GetDriver()`
    fn driver(&mut self, vehicle: u64) -> Option<u64>;
}

/// port: EntityFuelSystem.GetFuelContainer
pub fn get_fuel_container(env: &mut dyn FuelRefEnv, fuel_storage_uid: u64) -> Option<u64> {
    env.resolve(fuel_storage_uid)
}

/// port: EntityFuelSystem.GetFuelItem
pub fn get_fuel_item(env: &mut dyn FuelRefEnv, fuel_storage_uid: u64) -> Option<u64> {
    let container = get_fuel_container(env, fuel_storage_uid)?;
    env.slot0(container)
}

/// port: EntityFuelSystem.GetInstanceID
pub fn fuel_get_instance_id(fuel_storage_uid: u64) -> u64 {
    fuel_storage_uid
}

/// port: EntityFuelSystem.SetInstanceID
pub fn fuel_set_instance_id(fuel_storage_uid: &mut u64, uid: u64) {
    *fuel_storage_uid = uid;
}

/// port: EntityFuelSystem.HasValidInstance
pub fn fuel_has_valid_instance(env: &mut dyn FuelRefEnv, fuel_storage_uid: u64) -> bool {
    env.resolve_valid(fuel_storage_uid).is_some()
}

/// port: HumanFuelSystem.GetVehilce
pub fn human_get_vehicle(env: &mut dyn FuelRefEnv, vehicle_uid: u64) -> Option<u64> {
    env.resolve_valid(vehicle_uid)
}

/// port: HumanFuelSystem.TryGetHuman
pub fn human_try_get_human(env: &mut dyn FuelRefEnv, vehicle_uid: u64) -> Option<u64> {
    let vehicle = human_get_vehicle(env, vehicle_uid)?;
    env.driver(vehicle)
}

/// port: HumanFuelSystem.GetInstanceID
pub fn human_get_instance_id(vehicle_uid: u64) -> u64 {
    vehicle_uid
}

/// port: HumanFuelSystem.SetInstanceID
pub fn human_set_instance_id(vehicle_uid: &mut u64, uid: u64) {
    *vehicle_uid = uid;
}

/// port: HumanFuelSystem.CheckNewChild — a human never takes a tank child.
pub fn human_check_new_child(_child: u64) -> bool {
    false
}

/// What `CreateFuelSystem` builds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FuelSystemKind {
    /// `new EntityFuelSystem(isServer, fuelStoragePrefab, children)`
    Entity,
    /// `new HumanFuelSystem(isServer, this, percentFood)`
    Human { percent_food: f32 },
}

/// port: GroundVehicle.CreateFuelSystem
pub fn ground_create_fuel_system() -> FuelSystemKind {
    FuelSystemKind::Entity
}

/// port: Bike.CreateFuelSystem
pub fn bike_create_fuel_system(powered_by_fuel: bool, percent_food: f32) -> FuelSystemKind {
    if powered_by_fuel { ground_create_fuel_system() } else { FuelSystemKind::Human { percent_food } }
}

/// `new VehicleEngineController<GroundVehicle>(this, fuel, isServer, engineStartupTime, waterloggedPoint)` inputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineControllerSpec {
    pub fuel: FuelSystemKind,
    pub engine_startup_time: f32,
    pub has_waterlogged_point: bool,
}

/// port: GroundVehicle.CreateEngineController — `fuel` is the override's `CreateFuelSystem()`.
pub fn ground_create_engine_controller(fuel: FuelSystemKind, engine_startup_time: f32, has_waterlogged_point: bool) -> EngineControllerSpec {
    EngineControllerSpec { fuel, engine_startup_time, has_waterlogged_point }
}

/// port: GroundVehicle.get_LightsAreOn
pub fn ground_lights_are_on(flags: i32) -> bool {
    flags & RESERVED5 != 0
}

/// port: GroundVehicle.set_Velocity
pub fn ground_set_velocity(velocity: &mut V3, value: V3) {
    *velocity = value;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuel_kinds_and_lights() {
        assert_eq!(bike_create_fuel_system(false, 0.3), FuelSystemKind::Human { percent_food: 0.3 });
        assert_eq!(bike_create_fuel_system(true, 0.3), FuelSystemKind::Entity);
        assert!(ground_lights_are_on(0x800));
        assert!(!human_check_new_child(3));
    }
}
