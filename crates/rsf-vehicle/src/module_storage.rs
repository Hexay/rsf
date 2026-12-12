//! `VehicleModuleStorage` (storage, fuel-tank and engine modules' child container) and
//! `VehicleModuleEngine`'s health/load refresh. The storage entity is the engine's ([`StorageEnv`]).

use crate::math::V3;
use crate::modular::{ModularEnv, init_storage_events, module_on_health_changed, storage_container};
use crate::module_engine::{EngineModule, EngineParts, refresh_performance_stats};

pub trait StorageEnv: ModularEnv {
    /// The base class's `PostServerLoad()` / `Load(info)`.
    fn base_post_server_load(&mut self, ent: u64);
    fn base_load(&mut self, ent: u64);
    /// `container.inventory` of an `IItemContainerEntity`.
    fn container_inventory(&mut self, container: u64) -> u64;
    /// `IsFullySpawned()`
    fn is_fully_spawned(&mut self, ent: u64) -> bool;
    /// `GetContainer() as EngineStorage`'s parts.
    fn engine_parts(&mut self, module: u64) -> Option<EngineParts>;
}

/// The storage module's prefab fields and state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModuleStorage {
    pub id: u64,
    /// `storageUnitInstance.uid`
    pub storage_unit: u64,
    /// `storage.storageUnitPrefab.resourcePath`, `storage.storageUnitPoint` local pose.
    pub storage_unit_prefab: String,
    pub storage_unit_pos: V3,
    pub storage_unit_rot: [f32; 4],
}

/// port: VehicleModuleStorage.Save(SaveInfo) — `simpleUID.uid`.
pub fn storage_save(s: &ModuleStorage) -> u64 {
    s.storage_unit
}

/// port: VehicleModuleStorage.PostServerLoad()
pub fn storage_post_server_load(env: &mut dyn StorageEnv, s: &ModuleStorage) {
    env.base_post_server_load(s.id);
    if let Some(c) = storage_container(env, s.storage_unit) {
        let inv = env.container_inventory(c);
        init_storage_events(env, s.id, inv);
    }
}

/// port: VehicleModuleStorage.CreateStorageEntity()
pub fn create_storage_entity(env: &mut dyn StorageEnv, s: &mut ModuleStorage) {
    if !env.is_fully_spawned(s.id) || env.entity_ref(s.storage_unit, "BaseEntity").is_some() {
        return;
    }
    let e = env.create_entity(&s.storage_unit_prefab.clone(), s.storage_unit_pos, s.storage_unit_rot);
    s.storage_unit = e.unwrap_or(0);
    // TODO(exact): a null CreateEntity throws at `baseEntity.SetParent` in vanilla.
    let Some(e) = e else {
        return;
    };
    env.set_parent_bone(e, Some(s.id), 0, false, false);
    env.spawn(e);
    // TODO(exact): GetContainer() null here throws in vanilla (`.inventory` of null).
    if let Some(c) = storage_container(env, s.storage_unit) {
        let inv = env.container_inventory(c);
        init_storage_events(env, s.id, inv);
    }
}

/// port: VehicleModuleEngine.OnHealthChanged(Single,Single)
pub fn engine_on_health_changed(env: &mut dyn StorageEnv, m: &mut EngineModule, old: f32, new: f32) {
    module_on_health_changed(env, m.id, old, new);
    let parts = env.engine_parts(m.id);
    refresh_performance_stats(env, m, parts);
}

/// port: VehicleModuleEngine.Load(LoadInfo)
pub fn engine_load(env: &mut dyn StorageEnv, m: &mut EngineModule) {
    env.base_load(m.id);
    let parts = env.engine_parts(m.id);
    refresh_performance_stats(env, m, parts);
}
