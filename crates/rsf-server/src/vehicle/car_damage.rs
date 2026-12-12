//! A modular car's module damage: the Hurt chain (propagation, engine-part wear, the wreck's gib).
//! `DoExplosionForce`: `engine::modular_env` (base_module_hurt) over `engine::mount_env`. Not modelled: module item condition sync.
//! Vectors: data/vectors/server/hurt.

use std::cell::RefCell;

use crate::math::cast::MonoClamp;

use bevy_ecs::prelude::*;

use crate::combat::damage::DECAY;
use crate::combat::hit::HitInfo;
use super::attached_modules::attached;
use crate::combat::state::{health, is_dead};
use crate::entity::Networkable;
use crate::loot::LootInventory;

thread_local! {
    /// The modules inside `AcceptPropagatedDamage` (`PropagateDamage` false); vanilla's field is
    /// true at every other time and isn't saved.
    static NOT_PROPAGATING: RefCell<Vec<Entity>> = const { RefCell::new(Vec::new()) };
}

/// `module.PropagateDamage`
pub(super) fn propagates(module: Entity) -> bool {
    NOT_PROPAGATING.with(|s| !s.borrow().contains(&module))
}

/// port: BaseVehicleModule.get_PropagateDamage — the game's read (`propagates` is the vector
/// field's, untagged).
#[crate::probe::hit]
pub(super) fn get_propagate_damage(module: Entity) -> bool {
    propagates(module)
}

/// `module.PropagateDamage = on`
pub(super) fn set_propagates(module: Entity, on: bool) {
    NOT_PROPAGATING.with(|s| {
        let mut s = s.borrow_mut();
        s.retain(|&m| m != module);
        if !on {
            s.push(module);
        }
    });
}

pub(super) fn is(world: &World, e: Entity, t: &str) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is(t))
}

/// `e`'s children of type `t`, in net id order.
pub(super) fn children(world: &mut World, e: Entity, t: &str) -> Vec<Entity> {
    let mut v: Vec<(u64, Entity)> = world.query::<(Entity, &Networkable)>().iter(world).map(|(k, n)| (n.id.0, k)).collect();
    v.sort_unstable();
    v.into_iter().map(|(_, k)| k).filter(|&k| crate::children::parent_of(world, k) == Some(e) && is(world, k, t)).collect()
}

/// `BaseVehicleModule.Vehicle` when it is a modular car.
fn car_of(world: &World, module: Entity) -> Option<Entity> {
    crate::children::parent_of(world, module).filter(|&c| is(world, module, "BaseVehicleModule") && is(world, c, "ModularCar"))
}

/// port: BaseCombatEntity.OnAttacked(HitInfo) on a car's module — `DoHitNotify` while alive, then the
/// module's Hurt (`module_hurt`). False when `module` is not on a car.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, module: Entity, info: &HitInfo) -> bool {
    if car_of(world, module).is_none() {
        return false;
    }
    if !is_dead(world, module) {
        crate::combat::hurt::do_hit_notify(world, module, info);
    }
    module_hurt(world, module, &mut info.clone());
    true
}

/// port: BaseCombatEntity.Hurt(HitInfo) on a module: its `Die` is empty, so it stays alive at 0
/// (the health setter's `BaseVehicleModule.OnHealthChanged` is `conditionals::on_health_changed`).
#[crate::probe::hit]
fn module_base_hurt(world: &mut World, module: Entity, info: &mut HitInfo) -> bool {
    if is_dead(world, module) || crate::entity::flags_port::is_transfer_protected(world, module) {
        return false;
    }
    crate::combat::hurt::base_hurt(world, module, info, |w, i| crate::combat::structure::scale_damage(w, module, i))
}

/// port: BaseVehicle.Hurt — rsf_vehicle `vehicle_hurt` over `engine::mount_env` (`DoExplosionForce` pushes only a
/// modular car's body), then `BaseCombatEntity.Hurt`. Returns `Health() <= 0`; the caller runs `Die` (a module's is
/// empty). Callers: a module's base Hurt, and `combat::structure::hurt` for every other BaseVehicle.
#[crate::probe::hit]
pub fn base_vehicle_hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    let cfg = super::prefab(world, e).and_then(|p| p.fields.vehicle.as_ref().map(|v| v.explosion_force));
    let Some(cfg) = cfg else { unimplemented!("BaseVehicle.Hurt off a BaseVehicle prefab") };
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return false };
    let (types, _, _, pos) = hit_of(world, info);
    let mut base = false;
    rsf_vehicle::mountable::vehicle_hurt(&mut super::engine::env::WorldEnv::new(world, e), id, cfg, &types, pos, |_| base = true);
    base && module_base_hurt(world, e, info)
}

/// port: ModularCar.ModuleReachedZeroHealth — every module at 0: the car dies.
#[crate::probe::hit]
pub(crate) fn module_reached_zero_health(world: &mut World, car: Entity) {
    if attached(world, car).into_iter().all(|m| health(world, m) <= 0.0) && crate::combat::hurt::die(world, car) {
        car_on_died(world, car);
    }
}

/// port: ModularCar.OnDied — DismountAllPlayers, the modules' `repair.enabled = false`, the lock removed,
/// `timeSinceDeath = 0`; with `vehicle.carwrecks` (on) a network update, a car without modules gibs.
#[crate::probe::hit]
fn car_on_died(world: &mut World, car: Entity) {
    super::boat_load::dismount_all_players(world, car);
    let modules = attached(world, car);
    for &m in &modules {
        crate::combat::repair_enabled::disable(world, m);
    }
    remove_lock(world, car);
    let now = crate::determinism::start::time(world);
    if let Some(mut en) = world.get_mut::<super::engine::Engine>(car) {
        en.0.car.death.death_time = now;
    }
    if modules.is_empty() {
        crate::entity::kill::kill_mode(world, car, rsf_net::DestroyMode::GIB);
    } else {
        world.entity_mut(car).insert(crate::entity::NetworkDirty);
    }
}

/// port: ModularCarCodeLock.RemoveLock — with a lock (`HasALock`: a code set), the code cleared and the car's network
/// update. The code is the saved `modularCar.lockCode` ours keeps (`DiskOnly`); the networked `hasLock`
/// (`HasALock`) is `Restored`'s.
#[crate::probe::hit]
fn remove_lock(world: &mut World, car: Entity) {
    let Some(mut d) = world.get_mut::<crate::persist::disk::DiskOnly>(car) else { return };
    let Some(m) = d.0.modular_car.as_deref_mut().filter(|m| m.lock_code.as_deref().is_some_and(|c| !c.is_empty())) else { return };
    m.lock_code = Some(String::new());
    if let Some(m) = world.get_mut::<crate::entity::saved::Restored>(car).and_then(|r| r.into_inner().0.modular_car.as_deref_mut()) {
        m.has_lock = false;
    }
    world.entity_mut(car).insert(crate::entity::NetworkDirty);
}

/// A module's `Hurt(HitInfo)` (virtual).
pub(super) fn module_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
    if is(world, module, "VehicleModuleEngine") {
        engine_module_hurt(world, module, info);
    } else if is(world, module, "VehicleModuleStorage") {
        storage_module_hurt(world, module, info);
    } else {
        vehicle_module_hurt(world, module, info);
    }
}

/// port: BaseVehicleModule.Hurt — rsf_vehicle `module_hurt`: `ModularCar.ModuleHurt` while on a
/// car and not transfer protected, then base Hurt. Both need the world, so the port only says
/// which ran; they run after it in its order (nothing follows them in the port).
#[crate::probe::hit]
pub(crate) fn vehicle_module_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
    let id = world.get::<Networkable>(module).map_or(0, |n| n.id.0);
    let (mut car, mut base) = (None, false);
    rsf_vehicle::modular_inventory::module_hurt(&mut super::engine::env::WorldEnv::new(world, module), id, |_, c| car = Some(c), |_| base = true);
    let mark = crate::combat::hurt::combat_fields(world, module).is_some_and(|f| f.mark_attacker_hostile);
    if let Some(car) = car.and_then(|c| crate::farming::entity_of(world, c)) {
        car_module_hurt(world, car, module, info);
    }
    if !base {
        return;
    }
    if world.get_entity(module).is_ok() {
        base_vehicle_hurt(world, module, info);
    } else {
        // a gibbed car took its modules: vanilla's base Hurt goes on on the destroyed one
        let now = crate::determinism::start::time(world);
        crate::combat::hurt::attacker_dealt_damage(world, info.initiator, None, mark, now);
    }
}

/// `info` as rsf_vehicle's `Hit`, entities as net ids.
fn hit_of(world: &World, info: &HitInfo) -> (Vec<f32>, Option<u64>, bool, rsf_vehicle::math::V3) {
    let p = info.hit_position_world;
    (info.damage_types.0.to_vec(), info.initiator.and_then(|a| crate::farming::net_id(world, a)), info.use_protection, [p.x, p.y, p.z])
}

/// port: ModularCar.ModuleHurt — rsf_vehicle `car_module_hurt` over `engine::modular_env`; its
/// death counter is the car's `Engine` one (written back while dead: a live car's propagated
/// kill sets `death_time` itself, `car_on_died`).
#[crate::probe::hit]
pub(crate) fn car_module_hurt(world: &mut World, car: Entity, hurt_module: Entity, info: &HitInfo) {
    let (Some(car_id), Some(module_id)) = (crate::farming::net_id(world, car), crate::farming::net_id(world, hurt_module)) else { return };
    let dead = is_dead(world, car);
    let death = world.get::<super::engine::Engine>(car).map(|en| en.0.car.death);
    let Some(mut death) = death.or((!dead).then(Default::default)) else { return };
    let (types, initiator, use_protection, hit_position) = hit_of(world, info);
    let hit = rsf_vehicle::modular_inventory::Hit { damage_types: &types, initiator, use_protection, hit_position };
    rsf_vehicle::modular_inventory::car_module_hurt(&mut super::engine::env::WorldEnv::new(world, car), car_id, module_id, &mut death, hit);
    if dead && let Some(mut en) = world.get_mut::<super::engine::Engine>(car) {
        en.0.car.death = death;
    }
}

/// port: VehicleModuleStorage.Hurt — `TrySpawnExplosion`, then BaseVehicleModule's.
#[crate::probe::hit]
pub(crate) fn storage_module_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
    super::crude_explosion::try_spawn_explosion(world, module, info);
    vehicle_module_hurt(world, module, info);
}

/// port: VehicleModuleEngine.Hurt — VehicleModuleStorage's, then `EngineStorage.OnModuleDamaged`
/// with the scaled total (a dead module's too: only base Hurt checks `IsDead`).
#[crate::probe::hit]
fn engine_module_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
    storage_module_hurt(world, module, info);
    let total = info.damage_types.total();
    if !crate::entity::flags_port::is_transfer_protected(world, module)
        && info.damage_types.majority() != DECAY
        && total > 0.0
        && let Some(storage) = children(world, module, "EngineStorage").first().copied()
    {
        on_module_damaged(world, storage, total);
    }
}

/// port: ModularCar.PropagateDamageToModules(HitInfo,float,float,BaseVehicleModule) — rsf_vehicle's
/// over `engine::modular_env`; `car_module_hurt` reaches it there, `ModularCar.Hurt` here.
#[crate::probe::hit]
pub(super) fn propagate_damage_to_modules(world: &mut World, car: Entity, info: &HitInfo, min_propagation_percent: f32, max_propagation_percent: f32, ignore_module: Option<Entity>) {
    let Some(car_id) = crate::farming::net_id(world, car) else { return };
    let ignore = ignore_module.and_then(|m| crate::farming::net_id(world, m));
    let (types, initiator, use_protection, hit_position) = hit_of(world, info);
    let hit = rsf_vehicle::modular_inventory::Hit { damage_types: &types, initiator, use_protection, hit_position };
    let mut env = super::engine::env::WorldEnv::new(world, car);
    rsf_vehicle::modular_inventory::propagate_damage_to_modules(&mut env, car_id, hit, min_propagation_percent, max_propagation_percent, ignore);
}

/// port: BaseVehicleModule.AcceptPropagatedDamage — rsf_vehicle's body over `engine::modular_env`
/// (`set_propagate_damage`, and `hurt`: `combat::hurt_call::hurt_amount`).
#[crate::probe::hit]
pub(super) fn accept_propagated_damage(world: &mut World, module: Entity, amount: f32, r#type: usize, attacker: Option<Entity>, use_protection: bool) {
    let Some(id) = crate::farming::net_id(world, module) else { return };
    let attacker = attacker.and_then(|a| crate::farming::net_id(world, a));
    let mut env = super::engine::env::WorldEnv::new(world, module);
    rsf_vehicle::modular::accept_propagated_damage(&mut env, id, amount, r#type, attacker, use_protection);
}

/// `Hurt(HitInfo)` on a vehicle module, on a car or not (`hurt_call::hurt_info`'s); false for
/// anything else.
pub(crate) fn hurt_module(world: &mut World, module: Entity, info: &mut HitInfo) -> bool {
    if !is(world, module, "BaseVehicleModule") {
        return false;
    }
    module_hurt(world, module, info);
    true
}

/// port: EngineStorage.OnModuleDamaged — `damage × internalDamageMultiplier` split over the
/// slots by one `Random.value` each (empty slots draw too).
#[crate::probe::hit]
fn on_module_damaged(world: &mut World, storage: Entity, damage_taken: f32) {
    let mult = super::prefab(world, storage).and_then(|i| i.fields.base.modular.as_ref()).map_or(0.5, |m| m.internal_damage);
    let Some(mut c) = world.get::<LootInventory>(storage).map(|l| l.0.clone()) else { return };
    let damage = damage_taken * mult;
    let weights: Vec<f32> = (0..c.capacity).map(|_| crate::rand::value(world, "EngineStorage.OnModuleDamaged")).collect();
    let sum = weights.iter().fold(0.0f32, |a, &w| a + w);
    let per = damage / sum;
    for item in &mut c.items {
        let (Some(&w), Some((cond, max))) = (usize::try_from(item.position).ok().and_then(|j| weights.get(j)), item.condition.as_mut()) else {
            continue;
        };
        // Gotcha: Mono evaluates `condition -= w * per` in double, rounding once.
        let next = (f64::from(*cond) - f64::from(w) * f64::from(per)) as f32;
        if next.ceil() != cond.ceil() {
            c.dirty = true;
        }
        *cond = next.mono_clamp(0.0, *max);
    }
    world.entity_mut(storage).insert(LootInventory(c));
    super::engine::storage::refresh_loadout_data(world, storage);
}
