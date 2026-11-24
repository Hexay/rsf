//! The server side of `rsf_vehicle`'s `ModularEnv`, `StorageEnv` and `ModularItemEnv`. The
//! inventory leaves `modular_load` reaches, `module_vehicle` and `BaseVehicleModule.OnHealthChanged`'s
//! leaves have a body; the rest are still the server's inline code, so those leaves panic with the
//! vanilla member (see entity_env.rs).

use rsf_vehicle::math::V3;
use rsf_vehicle::modular::ModularEnv;
use rsf_vehicle::modular_inventory::{Hit, ModularItemEnv};
use rsf_vehicle::module_engine::EngineParts;
use rsf_vehicle::module_storage::StorageEnv;

use super::env::WorldEnv;

impl ModularEnv for WorldEnv<'_> {
    fn could_be_edited(&mut self, _ent: u64) -> bool {
        unimplemented!("BaseModularVehicle.CouldBeEdited")
    }

    fn attached_modules(&mut self, ent: u64) -> Vec<u64> {
        self.ent(ent).map_or_else(Vec::new, |car| crate::vehicle::attached_modules::attached_ids(self.world, car))
    }

    fn module_item(&mut self, module: u64) -> Option<u64> {
        let m = self.ent(module)?;
        let car = crate::vehicle::base_vehicle::module_vehicle(self.world, m)?;
        let socket = i32::try_from(crate::vehicle::conditionals::socket_of(self.world, car, m)?).ok()?;
        let inv = self.world.get::<crate::vehicle::modular_car::ModularInventory>(car)?;
        inv.modules.items.iter().find(|i| i.position == socket).map(|i| i.uid)
    }

    fn module_vehicle(&mut self, module: u64) -> Option<u64> {
        let car = crate::vehicle::base_vehicle::module_vehicle(self.world, self.ent(module)?)?;
        crate::farming::net_id(self.world, car)
    }

    fn first_socket_index(&mut self, module: u64) -> i32 {
        self.ent(module).map_or(-1, |m| crate::vehicle::conditionals::first_socket_index(self.world, m))
    }

    fn num_sockets_taken(&mut self, module: u64) -> i32 {
        self.ent(module).map_or(1, |m| crate::vehicle::conditionals::num_sockets_taken(self.world, m))
    }

    fn try_get_module_at(&mut self, vehicle: u64, socket: i32) -> Option<u64> {
        let m = crate::vehicle::conditionals::module_at_socket(self.world, self.ent(vehicle)?, socket)?;
        crate::farming::net_id(self.world, m)
    }

    fn base_on_health_changed(&mut self, ent: u64, old: f32, new: f32) {
        let e = self.ent(ent).unwrap_or(self.e);
        crate::combat::health_port::on_health_changed(self.world, e, old, new);
    }

    /// `Item.condition = value` on a module item (`module_item`: the car's module container): clamped,
    /// dirty when the ceiling moves. Its `OnDirty` (`OnModuleItemChanged`) sets the module's health
    /// to that condition, which it already is.
    fn set_item_condition(&mut self, item: u64, value: f32) {
        let Some(car) = crate::vehicle::base_vehicle::module_vehicle(self.world, self.e) else { return };
        let Some(mut inv) = self.world.get_mut::<crate::vehicle::modular_car::ModularInventory>(car) else { return };
        let c = &mut inv.modules;
        let Some(j) = c.find(item) else { return };
        let Some((cond, max)) = c.items[j].condition.as_mut() else { return };
        let f = *cond;
        *cond = crate::item::graph::mathf_clamp(value, 0.0, *max);
        if value.ceil() != f.ceil() {
            c.dirty = true;
        }
    }

    fn module_reached_zero_health(&mut self, vehicle: u64) {
        if let Some(car) = self.ent(vehicle) {
            crate::vehicle::car_damage::module_reached_zero_health(self.world, car);
        }
    }

    fn refresh_conditionals(&mut self, module: u64, _can_gib: bool) {
        let e = self.ent(module).unwrap_or(self.e);
        crate::vehicle::conditionals::refresh_conditionals(self.world, e);
    }

    fn check_enable_central_locking(&mut self, _owner: u64) {
        unimplemented!("ModularCarCodeLock.CheckEnableCentralLocking")
    }

    fn set_propagate_damage(&mut self, module: u64, on: bool) {
        if let Some(m) = self.ent(module) {
            crate::vehicle::car_damage::set_propagates(m, on);
        }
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

    fn kill_gib(&mut self, ent: u64) {
        if let Some(e) = self.ent(ent) {
            crate::entity::kill::kill_mode(self.world, e, rsf_net::DestroyMode::GIB);
        }
    }

    /// `DoExplosionForce(info)` on the car (`mount_env`'s rigid-body leaves).
    fn base_module_hurt(&mut self, car: u64, _module: u64, hit: Hit) {
        let Some(cfg) = self.ent(car).and_then(|e| crate::vehicle::prefab(self.world, e)?.fields.vehicle.as_ref().map(|v| v.explosion_force)) else { return };
        rsf_vehicle::mountable::do_explosion_force(self, car, cfg, hit.damage_types, hit.hit_position);
    }

    fn propagate_damage(&mut self, module: u64) -> bool {
        self.ent(module).is_some_and(crate::vehicle::car_damage::get_propagate_damage)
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
