//! `ModularCar`'s save/load and its `ModularCarCodeLock`'s save. Both sides of the car (body and
//! modules) answer through [`CarEnv`].

use crate::entity::set_health;
use crate::ground::GroundEnv;
use crate::modular::{CodeLock, code_lock_load};
use crate::modular_inventory::ModularItemEnv;

pub trait CarEnv: ModularItemEnv + GroundEnv {
    /// `CarLock.HasALock`
    fn has_a_lock(&mut self, car: u64) -> bool;
    /// `baseProtection = immortal ? immortalProtection : mortalProtection`
    fn set_chassis_protection(&mut self, car: u64, immortal: bool);
}

/// port: ModularCar.InitShared() — `base` is BaseModularVehicle's; `CarLock` is created once.
pub fn car_init_shared(car_lock: &mut Option<CodeLock>, base: impl FnOnce()) {
    base();
    car_lock.get_or_insert_with(CodeLock::default);
}

/// port: ModularCar.ModuleEntityAdded(BaseVehicleModule) — `base` is BaseModularVehicle's.
pub fn car_module_entity_added(env: &mut dyn CarEnv, car: u64, module: u64, base: impl FnOnce(&mut dyn CarEnv, u64)) {
    base(env, module);
    refresh_chassis_protection_state(env, car);
}

/// port: ModularCar.RefreshChassisProtectionState()
pub fn refresh_chassis_protection_state(env: &mut dyn CarEnv, car: u64) {
    if !env.attached_modules(car).is_empty() {
        env.set_chassis_protection(car, true);
        let m = env.max_health(car);
        set_health(env, car, m);
    } else {
        env.set_chassis_protection(car, false);
    }
}

/// `ProtoBuf.ModularCar`'s lock fields as `ModularCarCodeLock.Save` fills them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LockSave {
    pub has_lock: bool,
    /// Disk saves only.
    pub lock_code: Option<String>,
    pub whitelist_users: Vec<u64>,
}

/// port: ModularCarCodeLock.Save(SaveInfo)
pub fn code_lock_save(has_a_lock: bool, lock: &CodeLock, for_disk: bool) -> LockSave {
    rsf_vectors::cover::hit("ModularCarCodeLock.Save");
    LockSave { has_lock: has_a_lock, lock_code: for_disk.then(|| lock.code.clone()), whitelist_users: lock.whitelist_players.clone() }
}

/// `info.msg.modularCar` as `ModularCar.Load` reads it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarLoad {
    pub fuel_storage_id: u64,
    pub fuel_fraction: f32,
    pub lock_code: Option<String>,
    pub whitelist_users: Vec<u64>,
}

/// port: ModularCar.Load(LoadInfo) — past `base.Load`; a lock appearing or going refreshes every
/// module's conditionals.
pub fn car_load(env: &mut dyn CarEnv, car: u64, lock: &mut CodeLock, cached_fuel_fraction: &mut f32, msg: Option<&CarLoad>) {
    let Some(m) = msg else {
        return;
    };
    env.set_fuel_instance_id(car, m.fuel_storage_id);
    *cached_fuel_fraction = m.fuel_fraction;
    let had = env.has_a_lock(car);
    code_lock_load(lock, m.lock_code.as_deref(), &m.whitelist_users);
    if env.has_a_lock(car) != had {
        for module in env.attached_modules(car) {
            env.refresh_conditionals(module, true);
        }
    }
}
