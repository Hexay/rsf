//! `ModularCar` / `BaseModularVehicle` / `EngineStorage` / module-socket leftovers, vehicle seat
//! and mount-point overrides and `BuoyancyPoint.Start` (`TriggerVehiclePush`: vehicle_push_port).
//! Breadth pass: unwired.

use crate::math::V3;

/// port: ModularCar.GetSteerMaxMult — always 1.
pub fn car_steer_max_mult(_speed: f32) -> f32 {
    1.0
}

/// `ModularCar`'s wheel slots in `GetWheels` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarWheel {
    FrontLeft,
    FrontRight,
    RearLeft,
    RearRight,
}

/// port: ModularCar.GetWheels
pub fn car_wheels() -> [CarWheel; 4] {
    [CarWheel::FrontLeft, CarWheel::FrontRight, CarWheel::RearLeft, CarWheel::RearRight]
}

/// port: ModularCar.set_CarLock — the car's `ModularCarCodeLock` (an id here).
pub fn car_set_car_lock(car_lock: &mut Option<u64>, lock: Option<u64>) {
    *car_lock = lock;
}

/// port: ModularCarCodeLock.get_Code
pub fn code_lock_code(code: &str) -> &str {
    code
}

/// `BaseModularVehicle` auto-properties.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ModularBody {
    pub total_mass: f32,
    pub has_inited: bool,
    /// `centreOfMassTransform.localPosition`
    pub centre_of_mass: V3,
}

impl ModularBody {
    /// port: BaseModularVehicle.get_TotalMass
    pub fn get_total_mass(&self) -> f32 {
        self.total_mass
    }

    /// port: BaseModularVehicle.get_CentreOfMass
    pub fn get_centre_of_mass(&self) -> V3 {
        self.centre_of_mass
    }

    /// port: BaseModularVehicle.set_HasInited
    pub fn set_has_inited(&mut self, v: bool) {
        self.has_inited = v;
    }
}

/// `EngineStorage`'s auto-properties.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EngineStorageStats {
    pub is_usable: bool,
    pub acceleration_boost_percent: f32,
    pub top_speed_boost_percent: f32,
    pub fuel_economy_boost_percent: f32,
}

impl EngineStorageStats {
    /// port: Rust.Modular.EngineStorage.set_isUsable
    pub fn set_is_usable(&mut self, v: bool) {
        self.is_usable = v;
    }

    /// port: Rust.Modular.EngineStorage.set_accelerationBoostPercent
    pub fn set_acceleration_boost_percent(&mut self, v: f32) {
        self.acceleration_boost_percent = v;
    }

    /// port: Rust.Modular.EngineStorage.set_topSpeedBoostPercent
    pub fn set_top_speed_boost_percent(&mut self, v: f32) {
        self.top_speed_boost_percent = v;
    }

    /// port: Rust.Modular.EngineStorage.set_fuelEconomyBoostPercent
    pub fn set_fuel_economy_boost_percent(&mut self, v: f32) {
        self.fuel_economy_boost_percent = v;
    }
}

/// port: Rust.Modular.EngineStorage.GetEngineModule — the parent when it carries a `VehicleModuleEngine`.
pub fn engine_storage_engine_module(parent: Option<u64>, is_engine_module: &mut dyn FnMut(u64) -> bool) -> Option<u64> {
    let p = parent?;
    is_engine_module(p).then_some(p)
}

/// port: Rust.Modular.ModularVehicleSocket.get_WorldPosition — `socketTransform.position`.
pub fn socket_world_position(socket_transform_position: V3) -> V3 {
    socket_transform_position
}

/// port: Rust.Modular.EnableDisableEvent.OnEnable — `enableEvent?.Invoke()`.
pub fn enable_disable_on_enable(enable_event: Option<&mut dyn FnMut()>) {
    if let Some(f) = enable_event {
        f();
    }
}

pub trait ModuleSyncEnv {
    /// `moduleContainer.GetSlot(i)`
    fn module_slot(&mut self, socket: i32) -> Option<u64>;
    fn num_sockets_taken(&mut self, module: u64) -> i32;
    /// `SocketsAreFree(first, count)`
    fn sockets_are_free(&mut self, first: i32, count: i32) -> bool;
    /// `moduleEntity.AssociatedItemInstance`
    fn associated_item(&mut self, module: u64) -> Option<u64>;
    /// `ItemManager.Create(AssociatedItemDef, 1)`, `condition = module.health`,
    /// `module.AssociatedItemInstance = item`.
    fn create_module_item(&mut self, module: u64) -> u64;
    /// `TryAddModuleItem(item, socket)`
    fn try_add_module_item(&mut self, item: u64, socket: i32) -> bool;
    /// `vehicle.SetUpModule(module, item)`
    fn set_up_module(&mut self, module: u64, item: u64);
    /// `item.Remove()`
    fn remove_item(&mut self, item: u64);
    fn log_error(&mut self, _msg: &str) {}
}

/// port: Rust.Modular.ModularVehicleInventory.TrySyncModuleInventory
pub fn try_sync_module_inventory(env: &mut dyn ModuleSyncEnv, module: u64, first_socket_index: i32) -> bool {
    if first_socket_index < 0 {
        env.log_error("ModularVehicleInventory: Invalid socket index for new module entity.");
        return false;
    }
    let slot = env.module_slot(first_socket_index);
    let taken = env.num_sockets_taken(module);
    if !env.sockets_are_free(first_socket_index, taken) && (slot.is_none() || env.associated_item(module) != slot) {
        env.log_error("ModularVehicleInventory: Sockets are not free for new module entity.");
        return false;
    }
    if slot.is_none() {
        let item = env.create_module_item(module);
        let ok = env.try_add_module_item(item, first_socket_index);
        if ok {
            env.set_up_module(module, item);
            return ok;
        }
        env.remove_item(item);
        return ok;
    }
    true
}

/// port: BaseVehicleSeat.ScaleDamageForPlayer — passed to the parent vehicle (`VehicleParent()`).
pub fn seat_scale_damage_for_player(vehicle_parent: Option<u64>, scale_on_vehicle: &mut dyn FnMut(u64)) {
    if let Some(v) = vehicle_parent {
        scale_on_vehicle(v);
    }
}

/// port: BaseVehicleMountPoint.BlocksWaterFor — the parent vehicle's answer; false without one.
pub fn mount_point_blocks_water_for(vehicle_parent: Option<u64>, vehicle_blocks: &mut dyn FnMut(u64) -> bool) -> bool {
    vehicle_parent.is_some_and(vehicle_blocks)
}

/// port: BaseVehicleMountPoint.DirectlyMountable
pub fn mount_point_directly_mountable() -> bool {
    false
}

/// port: BuoyancyPoint.Start — `randomOffset = Random.Range(0, 20)`.
pub fn buoyancy_point_start(random_range: &mut dyn FnMut(f32, f32) -> f32) -> f32 {
    random_range(0.0, 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle_push_port::*;

    #[derive(Default)]
    struct E {
        slot: Option<u64>,
        free: bool,
        added: bool,
        removed: Vec<u64>,
        setup: Vec<(u64, u64)>,
        forces: Vec<(V3, bool)>,
    }

    impl ModuleSyncEnv for E {
        fn module_slot(&mut self, _: i32) -> Option<u64> { self.slot }
        fn num_sockets_taken(&mut self, _: u64) -> i32 { 1 }
        fn sockets_are_free(&mut self, _: i32, _: i32) -> bool { self.free }
        fn associated_item(&mut self, _: u64) -> Option<u64> { Some(7) }
        fn create_module_item(&mut self, _: u64) -> u64 { 8 }
        fn try_add_module_item(&mut self, _: u64, _: i32) -> bool { self.added }
        fn set_up_module(&mut self, m: u64, i: u64) { self.setup.push((m, i)) }
        fn remove_item(&mut self, i: u64) { self.removed.push(i) }
    }

    impl PushEnv for E {
        fn push_contents(&mut self, _: bool) -> Option<Vec<PushContent>> {
            Some(vec![PushContent { body: 1, body_position: [0.5, 0.0, 0.0], entity_position: [0.5, 0.0, 0.0], extents: [0.0; 3], closest_point: [0.5, 0.0, 0.0], world_center_of_mass: [0.5, 0.0, 0.0], mass: 2.0 }])
        }
        fn position(&mut self) -> V3 { [0.0; 3] }
        fn inverse_transform_direction(&mut self, v: V3) -> V3 { v }
        fn transform_direction(&mut self, v: V3) -> V3 { v }
        fn add_force_at_position(&mut self, _: u64, f: V3, _: V3, imp: bool) { self.forces.push((f, imp)) }
    }

    #[test]
    fn module_sync_creates_or_rejects() {
        let mut e = E { free: true, added: true, ..Default::default() };
        assert!(try_sync_module_inventory(&mut e, 3, 0));
        assert_eq!(e.setup, vec![(3, 8)]);
        let mut e = E { free: true, ..Default::default() };
        assert!(!try_sync_module_inventory(&mut e, 3, 0));
        assert_eq!(e.removed, vec![8]);
        let mut e = E { slot: Some(7), ..Default::default() };
        assert!(try_sync_module_inventory(&mut e, 3, 0));
        assert!(!try_sync_module_inventory(&mut e, 3, -1));
    }

    #[test]
    fn push_inside_min_radius_adds_impulse() {
        let mut e = E::default();
        let t = PushTune { allow_parent_rigidbody: false, use_rigidbody_position: true, use_centre_of_mass: false, snap_to_axis: false, axis_to_snap_to: [1.0, 0.0, 0.0], min_radius: 1.0, max_radius: 3.0, max_push_velocity: 5.0 };
        push_fixed_update(&mut e, &t);
        assert_eq!(e.forces, vec![([10.0, 0.0, 0.0], false), ([1.0, 0.0, 0.0], true)]);
    }
}
