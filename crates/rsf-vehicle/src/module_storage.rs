//! `VehicleModuleStorage` (storage, fuel-tank and engine modules' child container) and
//! `VehicleModuleEngine`'s health/load refresh. The storage entity is the engine's ([`StorageEnv`]).

use crate::entity::damage;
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
    /// `GetLiquidItem()` of a `LiquidContainer` entity: `(item, shortname, amount)`.
    fn liquid_item(&mut self, container: u64) -> Option<(u64, String, i32)>;
    /// `item.UseItem(amount)`
    fn use_item_amount(&mut self, item: u64, amount: i32);
    /// The explosion entity's `ServerProjectile` → `TimedExplosive`: `creatorEntity = creator`,
    /// `Explode()`; `false`: it has none.
    fn explode_projectile(&mut self, ent: u64, creator: Option<u64>) -> bool;
    /// `Effect.server.Run(path, position)`
    fn run_effect_at(&mut self, path: &str, pos: V3);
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
    pub explosion_threshold: f32,
    pub minimum_time_between_explosions: f32,
    pub oil_to_consume_per_explosion: i32,
    /// `lastExplosionSpawned`'s origin (`TimeSince`).
    pub last_explosion_spawned: f32,
    /// `crudeExplosionEntity` / `crudeExplosionEffect` paths when `isValid`.
    pub crude_explosion_entity: Option<String>,
    pub crude_explosion_effect: Option<String>,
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

/// port: VehicleModuleStorage.TrySpawnExplosion(HitInfo) — `explosion_damage`:
/// `info.damageTypes.Get(Explosion)`, `creator`: the module's `creatorEntity`.
pub fn try_spawn_explosion(env: &mut dyn StorageEnv, s: &mut ModuleStorage, damage_types: &[f32], creator: Option<u64>) {
    let explosion = damage_types.get(damage::EXPLOSION).copied().unwrap_or(0.0);
    if env.time() - s.last_explosion_spawned <= s.minimum_time_between_explosions || explosion <= s.explosion_threshold {
        return;
    }
    let Some(liquid) = env.entity_ref(s.storage_unit, "LiquidContainer") else {
        return;
    };
    let Some((item, shortname, amount)) = env.liquid_item(liquid) else {
        return;
    };
    if shortname != "crude.oil" || amount < s.oil_to_consume_per_explosion {
        return;
    }
    env.use_item_amount(item, s.oil_to_consume_per_explosion);
    s.last_explosion_spawned = env.time();
    let Some(path) = s.crude_explosion_entity.clone() else {
        return;
    };
    let (pos, rot) = (env.position(s.id), env.rotation(s.id));
    let Some(e) = env.create_entity(&path, pos, rot) else {
        return;
    };
    env.spawn(e);
    env.explode_projectile(e, creator);
    if let Some(fx) = s.crude_explosion_effect.clone() {
        let p = env.position(e);
        env.run_effect_at(&fx, p);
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
