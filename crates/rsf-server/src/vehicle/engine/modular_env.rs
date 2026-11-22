//! The server side of `rsf_vehicle`'s `ModularEnv`, `StorageEnv` and `ModularItemEnv`. Only the
//! inventory leaves `modular_load` reaches and `module_vehicle` have a body; the module entities, items, health and
//! storage events are still the server's inline code, so those leaves panic with the vanilla
//! member (see entity_env.rs).

use rsf_vehicle::math::V3;
use rsf_vehicle::modular::ModularEnv;
use rsf_vehicle::modular_inventory::ModularItemEnv;
use rsf_vehicle::module_engine::EngineParts;
use rsf_vehicle::module_storage::StorageEnv;

use super::env::WorldEnv;

impl ModularEnv for WorldEnv<'_> {
    fn could_be_edited(&mut self, _ent: u64) -> bool {
        unimplemented!("BaseModularVehicle.CouldBeEdited")
    }

    fn attached_modules(&mut self, _ent: u64) -> Vec<u64> {
        unimplemented!("BaseModularVehicle.AttachedModuleEntities")
    }

    fn module_item(&mut self, _module: u64) -> Option<u64> {
        unimplemented!("BaseVehicleModule.AssociatedItemInstance")
    }

    fn module_vehicle(&mut self, module: u64) -> Option<u64> {
        let car = crate::vehicle::base_vehicle::module_vehicle(self.world, self.ent(module)?)?;
        crate::farming::net_id(self.world, car)
    }

    fn first_socket_index(&mut self, _module: u64) -> i32 {
        unimplemented!("BaseVehicleModule.FirstSocketIndex")
    }

    fn num_sockets_taken(&mut self, _module: u64) -> i32 {
        unimplemented!("BaseVehicleModule.GetNumSocketsTaken")
    }

    fn try_get_module_at(&mut self, _vehicle: u64, _socket: i32) -> Option<u64> {
        unimplemented!("BaseModularVehicle.TryGetModuleAt")
    }

    fn base_on_health_changed(&mut self, _ent: u64, _old: f32, _new: f32) {
        unimplemented!("BaseCombatEntity.OnHealthChanged")
    }

    fn set_item_condition(&mut self, _item: u64, _value: f32) {
        unimplemented!("Item.condition")
    }

    fn module_reached_zero_health(&mut self, _vehicle: u64) {
        unimplemented!("BaseModularVehicle.ModuleReachedZeroHealth")
    }

    fn refresh_conditionals(&mut self, _module: u64, _can_gib: bool) {
        unimplemented!("BaseVehicleModule.RefreshConditionals")
    }

    fn check_enable_central_locking(&mut self, _owner: u64) {
        unimplemented!("ModularCarCodeLock.CheckEnableCentralLocking")
    }

    fn set_propagate_damage(&mut self, _module: u64, _on: bool) {
        unimplemented!("BaseVehicleModule.PropagateDamage")
    }

    fn set_game_object_active(&mut self, _object: u64, _active: bool) {
        unimplemented!("GameObject.SetActive")
    }
}

impl StorageEnv for WorldEnv<'_> {
    fn base_post_server_load(&mut self, _ent: u64) {
        unimplemented!("BaseVehicleModule.PostServerLoad")
    }

    fn base_load(&mut self, _ent: u64) {
        unimplemented!("BaseVehicleModule.Load")
    }

    fn container_inventory(&mut self, _container: u64) -> u64 {
        unimplemented!("IItemContainerEntity.inventory")
    }

    fn is_fully_spawned(&mut self, _ent: u64) -> bool {
        unimplemented!("BaseEntity.IsFullySpawned")
    }

    fn liquid_item(&mut self, _container: u64) -> Option<(u64, String, i32)> {
        unimplemented!("LiquidContainer.GetLiquidItem")
    }

    fn use_item_amount(&mut self, _item: u64, _amount: i32) {
        unimplemented!("Item.UseItem")
    }

    fn explode_projectile(&mut self, _ent: u64, _creator: Option<u64>) -> bool {
        unimplemented!("TimedExplosive.Explode")
    }

    fn run_effect_at(&mut self, _path: &str, _pos: V3) {
        unimplemented!("Effect.server.Run")
    }

    fn engine_parts(&mut self, _module: u64) -> Option<EngineParts> {
        unimplemented!("VehicleModuleStorage.GetContainer as EngineStorage")
    }
}

impl ModularItemEnv for WorldEnv<'_> {
    fn total_sockets(&mut self, vehicle: u64) -> i32 {
        let e = self.ent(vehicle).unwrap_or(self.e);
        crate::vehicle::prefab(self.world, e).and_then(|i| i.fields.base.modular.as_ref()).map_or(0, |m| m.sockets)
    }

    fn create_physical_module_entity(&mut self, _vehicle: u64, _item: u64, _socket: i32) {
        unimplemented!("BaseModularVehicle.CreatePhysicalModuleEntity")
    }

    fn bind_module_item_dirty(&mut self, _item: u64, _bind: bool) {
        unimplemented!("Item.OnDirty += OnModuleItemChanged")
    }

    fn set_module_health(&mut self, _module: u64, _value: f32) {
        unimplemented!("BaseCombatEntity.SetHealth")
    }

    fn item_condition(&mut self, _item: u64) -> f32 {
        unimplemented!("Item.condition")
    }

    fn item_position(&mut self, _item: u64) -> i32 {
        unimplemented!("Item.position")
    }

    fn kill(&mut self, _ent: u64) {
        unimplemented!("BaseNetworkable.Kill")
    }

    fn kill_gib(&mut self, _ent: u64) {
        unimplemented!("BaseNetworkable.Kill(Gib)")
    }

    fn base_module_hurt(&mut self, _car: u64, _module: u64) {
        unimplemented!("BaseModularVehicle.ModuleHurt")
    }

    fn propagate_damage(&mut self, _module: u64) -> bool {
        unimplemented!("BaseVehicleModule.PropagateDamage")
    }

    fn item_is_component(&mut self, _item: u64) -> bool {
        unimplemented!("ItemDefinition.category")
    }

    fn vehicle_module_sockets(&mut self, _item: u64) -> Option<i32> {
        unimplemented!("ItemModVehicleModule.socketsTaken")
    }

    fn try_get_free_socket(&mut self, _vehicle: u64, _sockets_taken: i32) -> i32 {
        unimplemented!("ModularVehicleInventory.TryGetFreeSocket")
    }

    fn storage_point_active(&mut self, _module: u64) -> bool {
        unimplemented!("VehicleModuleStorage.storageUnitPoint.activeSelf")
    }
}
