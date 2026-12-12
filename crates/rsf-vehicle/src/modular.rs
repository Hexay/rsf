//! Modular cars' module side: `BaseModularVehicle`, `BaseVehicleModule`, `ModularVehicleInventory`,
//! `ModularCarCodeLock`, `VehicleModuleStorage` and the conditional/sliding parts. Sockets, items
//! and module entities are the engine's ([`ModularEnv`]).

use crate::Vehicle;
use crate::env::traced;
use crate::flags::{RESERVED2, RESERVED10};
use crate::inventory::{CONTENTS_GENERIC, ContainerSpec, InventoryEnv};

pub trait ModularEnv: InventoryEnv {
    /// `BaseModularVehicle.CouldBeEdited()`
    fn could_be_edited(&mut self, ent: u64) -> bool;
    /// `AttachedModuleEntities`
    fn attached_modules(&mut self, ent: u64) -> Vec<u64>;
    /// A module's `AssociatedItemInstance` uid.
    fn module_item(&mut self, module: u64) -> Option<u64>;
    /// `BaseVehicleModule.Vehicle` when `IsOnAVehicle`.
    fn module_vehicle(&mut self, module: u64) -> Option<u64>;
    /// `FirstSocketIndex`, `GetNumSocketsTaken()`
    fn first_socket_index(&mut self, module: u64) -> i32;
    fn num_sockets_taken(&mut self, module: u64) -> i32;
    /// `BaseModularVehicle.TryGetModuleAt(socket, out module)`
    fn try_get_module_at(&mut self, vehicle: u64, socket: i32) -> Option<u64>;
    /// The base class's `OnHealthChanged(old, new)`.
    fn base_on_health_changed(&mut self, ent: u64, old: f32, new: f32);
    /// `item.condition = value`
    fn set_item_condition(&mut self, item: u64, value: f32);
    /// `BaseModularVehicle.ModuleReachedZeroHealth()`
    fn module_reached_zero_health(&mut self, vehicle: u64);
    /// `BaseVehicleModule.RefreshConditionals(canGib)`
    fn refresh_conditionals(&mut self, module: u64, can_gib: bool);
    /// `ModularCarCodeLock.CheckEnableCentralLocking()`
    fn check_enable_central_locking(&mut self, owner: u64);
    /// `BaseVehicleModule.PropagateDamage = on`
    fn set_propagate_damage(&mut self, module: u64, on: bool);
    /// `gameObject.SetActive(active)`
    fn set_game_object_active(&mut self, object: u64, active: bool);
}

/// port: BaseModularVehicle.get_IsEditableNow()
pub fn is_editable_now(env: &mut dyn ModularEnv, ent: u64, in_editable_location: bool) -> bool {
    in_editable_location && env.could_be_edited(ent)
}

/// port: BaseModularVehicle.GetModuleForItem(Item)
pub fn module_for_item(env: &mut dyn ModularEnv, ent: u64, item: Option<u64>) -> Option<u64> {
    let item = item?;
    env.attached_modules(ent).into_iter().find(|&m| env.module_item(m) == Some(item))
}

/// port: BaseVehicleModule.TryGetAdjacentModuleBehind(BaseVehicleModule&)
pub fn adjacent_module_behind(env: &mut dyn ModularEnv, module: u64) -> Option<u64> {
    rsf_vectors::cover::hit("BaseVehicleModule.TryGetAdjacentModuleBehind");
    let vehicle = env.module_vehicle(module)?;
    let num = env.first_socket_index(module) + env.num_sockets_taken(module) - 1;
    env.try_get_module_at(vehicle, num + 1)
}

/// port: BaseVehicleModule.TryGetAdjacentModuleInFront(BaseVehicleModule&)
pub fn adjacent_module_in_front(env: &mut dyn ModularEnv, module: u64) -> Option<u64> {
    rsf_vectors::cover::hit("BaseVehicleModule.TryGetAdjacentModuleInFront");
    let vehicle = env.module_vehicle(module)?;
    let socket = env.first_socket_index(module) - 1;
    env.try_get_module_at(vehicle, socket)
}

/// port: BaseVehicleModule.AcceptPropagatedDamage(Single,DamageType,BaseEntity,Boolean) — the
/// module's `PropagateDamage` off through the hurt.
pub fn accept_propagated_damage(env: &mut dyn ModularEnv, module: u64, amount: f32, ty: usize, attacker: Option<u64>, use_protection: bool) {
    rsf_vectors::cover::hit("BaseVehicleModule.AcceptPropagatedDamage");
    traced(env, "BaseVehicleModule.AcceptPropagatedDamage", Some(module), &[], |env| {
        env.set_propagate_damage(module, false);
        env.hurt(module, amount, ty, attacker, use_protection);
        env.set_propagate_damage(module, true);
    });
}

/// port: BaseVehicleModule.Save(SaveInfo) — `vehicleModule.socketIndex`.
pub fn module_save(env: &mut dyn ModularEnv, module: u64) -> i32 {
    env.first_socket_index(module)
}

/// port: BaseVehicleModule.OnHealthChanged(Single,Single)
pub fn module_on_health_changed(env: &mut dyn ModularEnv, module: u64, old: f32, new: f32) {
    rsf_vectors::cover::hit("BaseVehicleModule.OnHealthChanged");
    env.base_on_health_changed(module, old, new);
    if let Some(vehicle) = env.module_vehicle(module) {
        if env.is_dead(vehicle) {
            return;
        }
        if let Some(item) = env.module_item(module) {
            let h = env.health(module);
            env.set_item_condition(item, h);
        }
        if new <= 0.0 {
            env.module_reached_zero_health(vehicle);
        }
    }
    env.refresh_conditionals(module, true);
}

/// `ModularVehicleInventory`'s two containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModularInventory {
    pub module_container: u64,
    pub chassis_container: u64,
}

/// port: Rust.Modular.ModularVehicleInventory.GiveUIDs()
pub fn give_uids(env: &mut dyn ModularEnv, inv: &ModularInventory) {
    rsf_vectors::cover::hit("Rust.Modular.ModularVehicleInventory.GiveUIDs");
    env.give_uid(inv.module_container);
    env.give_uid(inv.chassis_container);
}

/// port: Rust.Modular.ModularVehicleInventory.SocketIsFree(Int32,Item) — the nearest item at or
/// before the socket decides: it is `module_item`, or ends before `socket_index`.
pub fn socket_is_free(env: &mut dyn ModularEnv, inv: &ModularInventory, socket_index: i32, module_item: Option<u64>) -> bool {
    let mut num = socket_index;
    while num >= 0 {
        if let Some(item) = env.slot(inv.module_container, num) {
            if Some(item) == module_item {
                return true;
            }
            return num + env.sockets_taken(item) - 1 < socket_index;
        }
        num -= 1;
    }
    true
}

/// port: Rust.Modular.ModularVehicleInventory.TryAddModuleItem(Item,Int32) — the null-item error
/// log is not ported.
pub fn try_add_module_item(env: &mut dyn ModularEnv, inv: &ModularInventory, module_item: Option<u64>, socket_index: i32) -> bool {
    let Some(item) = module_item else {
        return false;
    };
    env.move_to_container(item, inv.module_container, socket_index, false)
}

/// port: Rust.Modular.ModularVehicleInventory.CreateChassisInventory(BaseModularVehicle,Boolean)
pub fn create_chassis_inventory(env: &mut dyn ModularEnv, vehicle: u64, give_uid: bool) -> u64 {
    rsf_vectors::cover::hit("Rust.Modular.ModularVehicleInventory.CreateChassisInventory");
    let spec = ContainerSpec {
        entity_owner: vehicle,
        allowed_contents: CONTENTS_GENERIC,
        only_allowed_item: None,
        max_stack_size: 1,
        slots: 1,
        give_uid,
        on_item_added_removed: None,
        on_dirty: None,
    };
    env.create_container(&spec)
}

/// `ModularCarCodeLock`'s saved state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CodeLock {
    pub code: String,
    pub whitelist_players: Vec<u64>,
}

/// port: ModularCarCodeLock.get_CentralLockingIsOn() — `owner_flags`: `None` without an owner.
pub fn central_locking_is_on(owner_flags: Option<i32>) -> bool {
    rsf_vectors::cover::hit("ModularCarCodeLock.get_CentralLockingIsOn");
    owner_flags.is_some_and(|f| f & RESERVED2 != 0)
}

/// port: ModularCarCodeLock.Load(LoadInfo) — `modularCar.lockCode` (`None`: null),
/// `modularCar.whitelistUsers`.
pub fn code_lock_load(lock: &mut CodeLock, lock_code: Option<&str>, whitelist_users: &[u64]) {
    rsf_vectors::cover::hit("ModularCarCodeLock.Load");
    lock.code = lock_code.unwrap_or("").to_owned();
    lock.whitelist_players.clear();
    lock.whitelist_players.extend_from_slice(whitelist_users);
}

/// port: ModularCarCodeLock.PostServerLoad()
pub fn code_lock_post_server_load(env: &mut dyn ModularEnv, owner: &mut Vehicle) {
    env.set_flags(owner, 0, RESERVED10);
    env.check_enable_central_locking(owner.id);
}

/// port: VehicleModuleStorage.GetContainer() — `storageUnitInstance`'s live `IItemContainerEntity`.
pub fn storage_container(env: &mut dyn ModularEnv, storage_unit_uid: u64) -> Option<u64> {
    env.entity_ref(storage_unit_uid, "IItemContainerEntity")
}

/// port: VehicleModuleStorage.InitStorageEvents(ItemContainer)
pub fn init_storage_events(env: &mut dyn ModularEnv, module: u64, container: u64) {
    env.add_item_added_removed(container, module, "VehicleModuleStorage.OnItemAddedRemoved");
}

/// port: VehicleModuleStorage.Load(LoadInfo) — past `base.Load`: `storageUnitInstance.uid = simpleUID.uid`.
pub fn storage_load(storage_unit_uid: &mut u64, simple_uid: u64) {
    *storage_unit_uid = simple_uid;
}

/// port: Rust.Modular.ConditionalObject.SetActive(Boolean) — `is_active`: `IsActive` (`None` unset).
pub fn conditional_set_active(env: &mut dyn ModularEnv, object: u64, is_active: &mut Option<bool>, active: bool) {
    if *is_active != Some(active) {
        env.set_game_object_active(object, active);
        *is_active = Some(active);
    }
}

/// port: Rust.Modular.VehicleModuleSlidingComponent.WantsOpenPos(BaseEntity)
pub fn wants_open_pos(parent_flags: i32, flag_slider_open: i32) -> bool {
    parent_flags & flag_slider_open == flag_slider_open
}
