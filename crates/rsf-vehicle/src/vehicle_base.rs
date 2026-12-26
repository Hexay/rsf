//! `BaseVehicle` / `BaseModularVehicle` / `BaseVehicleModule` bookkeeping (child vehicles, the AI
//! driver, mass and centre of mass, module attach), the helicopter and RHIB light toggles, and
//! `PlayerBoat.IsBuiltOntoAnUnfinishedBoat`.

use crate::Vehicle;
use crate::env::Env;
use crate::math::V3;
use crate::modular::ModularEnv;
use crate::mountable::MountEnv;

const RESERVED5: i32 = 0x800;
const AI_DRIVER_UPDATE: &str = "BaseVehicle.AIDriverUpdateLoop";

pub trait VehicleBaseEnv: MountEnv + crate::entity::BodyEnv {
    /// `BaseEntity.OnChildAdded` / `OnChildRemoved` (the base calls).
    fn base_on_child_changed(&mut self, ent: u64, child: u64, added: bool);
    /// `child is BaseVehicle v && !v.IsVehicleRoot()`
    fn is_child_vehicle(&mut self, child: u64) -> bool;
    /// `rigidBody != null`
    fn has_rigid_body(&mut self, ent: u64) -> bool;
    /// `rigidBody.WakeUp()`
    fn wake_body(&mut self, ent: u64);
    /// `BaseEntity.RealisticMass` (the base getter).
    fn base_realistic_mass(&mut self, ent: u64) -> f32;
    /// `BaseMountable.EnableMountedPlayerSync()`
    fn enable_mounted_player_sync(&mut self, mountable: u64);
    /// `RemoveAIDriver()`
    fn remove_ai_driver(&mut self, ent: u64);
    /// `aiInputProvider.OnAdd(this)`
    fn ai_provider_on_add(&mut self, ent: u64);
    /// `IsInvoking(action)`
    fn is_invoking(&mut self, ent: u64, method: &'static str) -> bool;
    /// `InvokeRandomized(action, delay, repeat, random)`
    fn invoke_randomized_action(&mut self, ent: u64, method: &'static str, delay: f32, repeat: f32, random: f32);
}

/// `BaseVehicle`'s child vehicles and AI driver.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VehicleBase {
    pub child_vehicles: Vec<u64>,
    pub has_ai_input_provider: bool,
    /// `timeSinceLastAIUpdate` as the `Time.time` it was zeroed at.
    pub last_ai_update: f32,
}

/// port: BaseVehicle.DetermineIfStationary()
pub fn determine_if_stationary(env: &mut dyn VehicleBaseEnv, ent: u64) -> bool {
    env.body_is_sleeping(ent) && !env.any_mounted(ent)
}

/// port: BaseVehicle.OnChildAdded(BaseEntity)
pub fn on_child_added(env: &mut dyn VehicleBaseEnv, ent: u64, b: &mut VehicleBase, child: u64) {
    env.base_on_child_changed(ent, child, true);
    if !env.is_dead(ent) && !env.is_destroyed(ent) && env.is_child_vehicle(child) && !b.child_vehicles.contains(&child) {
        b.child_vehicles.push(child);
    }
}

/// port: BaseVehicle.OnChildRemoved(BaseEntity)
pub fn on_child_removed(env: &mut dyn VehicleBaseEnv, ent: u64, b: &mut VehicleBase, child: u64) {
    env.base_on_child_changed(ent, child, false);
    if env.is_child_vehicle(child)
        && let Some(i) = b.child_vehicles.iter().position(|&c| c == child)
    {
        b.child_vehicles.remove(i);
    }
}

/// port: BaseVehicle.OnPhysicsNeighbourChanged()
pub fn on_physics_neighbour_changed(env: &mut dyn VehicleBaseEnv, ent: u64) {
    if env.has_rigid_body(ent) {
        env.wake_body(ent);
    }
}

/// port: BaseVehicle.get_RealisticMass()
pub fn realistic_mass(env: &mut dyn VehicleBaseEnv, ent: u64) -> f32 {
    if env.has_rigid_body(ent) { env.body_mass(ent) } else { env.base_realistic_mass(ent) }
}

/// port: BaseVehicle.EnableMountedSyncForAllSeats()
pub fn enable_mounted_sync_for_all_seats(env: &mut dyn VehicleBaseEnv, ent: u64) {
    for m in env.mount_points(ent).into_iter().filter_map(|p| p.mountable) {
        if !env.is_destroyed(m) {
            env.enable_mounted_player_sync(m);
        }
    }
}

/// port: BaseVehicle.AddAIDriver(IAiInputProvider)
pub fn add_ai_driver(env: &mut dyn VehicleBaseEnv, ent: u64, b: &mut VehicleBase) {
    if b.has_ai_input_provider {
        env.remove_ai_driver(ent);
    }
    b.has_ai_input_provider = true;
    env.ai_provider_on_add(ent);
    b.last_ai_update = env.time();
    if !env.is_invoking(ent, AI_DRIVER_UPDATE) {
        env.invoke_randomized_action(ent, AI_DRIVER_UPDATE, 0.0, 0.0, 0.05);
    }
}

fn toggle_reserved5(env: &mut dyn Env, v: &mut Vehicle) {
    let old = v.flags;
    let (on, off) = if old & RESERVED5 != 0 { (0, RESERVED5) } else { (RESERVED5, 0) };
    env.flags_scope(v, old, on, off);
}

/// port: BaseHelicopter.LightToggle(BasePlayer)
pub fn heli_light_toggle(env: &mut dyn Env, v: &mut Vehicle, player: u64) {
    if env.is_driver(v.id, player) {
        toggle_reserved5(env, v);
    }
}

/// port: GroundVehicle.LightToggle(BasePlayer)
pub fn ground_light_toggle(env: &mut dyn Env, v: &mut Vehicle, player: u64) {
    if env.is_driver(v.id, player) {
        toggle_reserved5(env, v);
    }
}

/// port: RHIB.LightToggle(BasePlayer) — the base chain (`BaseMountable`'s) is empty.
pub fn rhib_light_toggle(env: &mut dyn Env, v: &mut Vehicle, player: u64) {
    if env.driver(v.id) == Some(player) {
        toggle_reserved5(env, v);
    }
}

pub trait ModularBaseEnv: ModularEnv + crate::entity::BodyEnv {
    /// `rigidBody.mass = mass`
    fn set_body_mass(&mut self, ent: u64, mass: f32);
    /// `rigidBody.centerOfMass = com`
    fn set_center_of_mass(&mut self, ent: u64, com: V3);
    /// `BaseVehicleModule.OtherVehicleModulesChanged()` (virtual).
    fn other_vehicle_modules_changed(&mut self, module: u64);
    /// Each `triggerParents[i].associatedMountable = vehicle`.
    fn set_trigger_parents_mountable(&mut self, module: u64, vehicle: u64);
}

/// port: BaseModularVehicle.SetMass(Single)
pub fn set_mass(env: &mut dyn ModularBaseEnv, ent: u64, total_mass: &mut f32, mass: f32) {
    *total_mass = mass;
    env.set_body_mass(ent, *total_mass);
}

/// port: BaseModularVehicle.get_Mass() — server side.
pub fn mass(env: &mut dyn ModularBaseEnv, ent: u64) -> f32 {
    env.body_mass(ent)
}

/// port: BaseModularVehicle.SetCOM(Vector3) — `multiplier` = `GetCOMMultiplier()`.
pub fn set_com(env: &mut dyn ModularBaseEnv, ent: u64, real_local_com: &mut V3, com: V3, multiplier: V3) {
    *real_local_com = com;
    let c = *real_local_com;
    env.set_center_of_mass(ent, [c[0] * multiplier[0], c[1] * multiplier[1], c[2] * multiplier[2]]);
}

/// port: BaseModularVehicle.AddMass(Single,Vector3,Vector3) — server side: the `(mass, com)` its SetMass then SetCOM
/// take, from `TotalMass`, `realLocalCOM` and `local` = `transform.InverseTransformPoint(moduleWorldPos)`. The first
/// mass (TotalMass 0) sets both outright.
pub fn add_mass(total_mass: f32, real_local_com: V3, module_mass: f32, module_com: V3, local: V3) -> (f32, V3) {
    let v = [local[0] + module_com[0], local[1] + module_com[1], local[2] + module_com[2]];
    if total_mass == 0.0 {
        return (module_mass, v);
    }
    let num = total_mass + module_mass;
    let (a, b) = (total_mass / num, module_mass / num);
    let c = real_local_com;
    (num, [c[0] * a + v[0] * b, c[1] * a + v[1] * b, c[2] * a + v[2] * b])
}

/// port: BaseModularVehicle.RemoveMass(Single,Vector3,Vector3) — as `add_mass`.
pub fn remove_mass(total_mass: f32, real_local_com: V3, module_mass: f32, module_com: V3, local: V3) -> (f32, V3) {
    let num = total_mass - module_mass;
    let v = [local[0] + module_com[0], local[1] + module_com[1], local[2] + module_com[2]];
    let (k, d) = (module_mass / total_mass, num / total_mass);
    let c = real_local_com;
    (num, [(c[0] - v[0] * k) / d, (c[1] - v[1] * k) / d, (c[2] - v[2] * k) / d])
}

/// port: BaseModularVehicle.RefreshModulesExcept(BaseVehicleModule)
pub fn refresh_modules_except(env: &mut dyn ModularBaseEnv, ent: u64, ignored: Option<u64>) {
    for m in env.attached_modules(ent) {
        if Some(m) != ignored {
            env.other_vehicle_modules_changed(m);
        }
    }
}

/// `BaseVehicleModule`'s attach state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ModuleAttach {
    pub vehicle: Option<u64>,
    pub first_socket_index: i32,
    /// `TimeSinceAddedToVehicle` as the `Time.time` it was zeroed at.
    pub added_at: f32,
}

/// port: BaseVehicleModule.ModuleAdded(BaseModularVehicle,Int32)
pub fn module_added(env: &mut dyn ModularBaseEnv, module: u64, a: &mut ModuleAttach, vehicle: u64, first_socket_index: i32) {
    a.vehicle = Some(vehicle);
    a.first_socket_index = first_socket_index;
    a.added_at = env.time();
    env.set_trigger_parents_mountable(module, vehicle);
    env.send_network_update(module);
    env.refresh_conditionals(module, false);
}

pub trait BoatBuildEnv: MountEnv {
    /// `entity as DecayEntity` that is no `BuildingBlock`: its `buildingID` (`None` otherwise).
    fn decay_building_id(&mut self, ent: u64) -> Option<u32>;
    /// `GetBuilding()`'s `buildingBlocks[0] is BoatBuildingBlock` (`None`: no building or no blocks).
    fn building_first_block_is_boat(&mut self, ent: u64) -> Option<bool>;
    /// `BoatBuildingStation.GetStationOverlappingPosition(pos, isServer, radius) != null`
    fn station_overlapping(&mut self, pos: V3, radius: f32) -> bool;
}

/// port: PlayerBoat.IsBuiltOntoAnUnfinishedBoat(BaseEntity)
pub fn is_built_onto_an_unfinished_boat(env: &mut dyn BoatBuildEnv, ent: u64) -> bool {
    match env.decay_building_id(ent) {
        Some(id) if id != 0 => {}
        _ => return false,
    }
    if env.building_first_block_is_boat(ent) != Some(true) {
        return false;
    }
    let p = env.position(ent);
    env.station_overlapping(p, 1.5)
}
