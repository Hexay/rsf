//! A modular car's module damage: the Hurt chain (propagation, engine-part wear, the wreck's gib).
//! Not modelled: `DoExplosionForce`, module item condition sync. Vectors: data/vectors/server/hurt.

use std::cell::RefCell;

use bevy_ecs::prelude::*;

use crate::combat::damage::DECAY;
use crate::combat::hit::HitInfo;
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
fn get_propagate_damage(module: Entity) -> bool {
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
fn module_base_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
    if is_dead(world, module) || crate::entity::flags_port::is_transfer_protected(world, module) {
        return;
    }
    crate::combat::hurt::base_hurt(world, module, info, |w, i| crate::combat::structure::scale_damage(w, module, i));
}

/// port: ModularCar.ModuleReachedZeroHealth — every module at 0: the car dies.
#[crate::probe::hit]
pub(crate) fn module_reached_zero_health(world: &mut World, car: Entity) {
    if children(world, car, "BaseVehicleModule").into_iter().all(|m| health(world, m) <= 0.0) && crate::combat::hurt::die(world, car) {
        car_on_died(world, car);
    }
}

/// port: ModularCar.OnDied — the modules' `repair.enabled = false`, `timeSinceDeath = 0`; with
/// `vehicle.carwrecks` (on) a network update, a car without modules gibs.
/// TODO(exact): DismountAllPlayers, CarLock.RemoveLock.
#[crate::probe::hit]
fn car_on_died(world: &mut World, car: Entity) {
    let modules = children(world, car, "BaseVehicleModule");
    for &m in &modules {
        crate::combat::repair_enabled::disable(world, m);
    }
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
fn vehicle_module_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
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
        module_base_hurt(world, module, info);
    } else {
        // a gibbed car took its modules: vanilla's base Hurt goes on on the destroyed one
        let now = world.resource::<crate::sim::SimTime>().seconds();
        crate::combat::hurt::attacker_dealt_damage(world, info.initiator, None, mark, now);
    }
}

/// port: ModularCar.ModuleHurt — a dead car gibs past 600 damage taken more than 1 s after its
/// death; a live one spreads non-decay damage (15–40 %) while the hurt module `PropagateDamage`s.
/// `base.ModuleHurt`'s `DoExplosionForce` is the pinned body's (TODO(exact): no rigidbody).
/// Mirrors rsf_vehicle `car_module_hurt`, which the bench can't trace (see research/vehicles-handover.md).
#[crate::probe::hit]
fn car_module_hurt(world: &mut World, car: Entity, hurt_module: Entity, info: &HitInfo) {
    if is_dead(world, car) {
        let now = crate::determinism::start::time(world);
        let Some(mut death) = world.get::<super::engine::Engine>(car).map(|en| en.0.car.death) else { return };
        if now - death.death_time > 1.0 {
            for &t in &info.damage_types.0 {
                death.death_damage_counter += t;
            }
            if let Some(mut en) = world.get_mut::<super::engine::Engine>(car) {
                en.0.car.death = death;
            }
        }
        if death.death_damage_counter > 600.0 && !crate::entity::networkable_port::is_destroyed(world, car) {
            crate::entity::kill::kill_mode(world, car, rsf_net::DestroyMode::GIB);
        }
    } else if get_propagate_damage(hurt_module) && info.damage_types.get(DECAY) == 0.0 {
        propagate_damage_to_modules(world, car, info, 0.15, 0.4, hurt_module);
    }
}

/// port: VehicleModuleStorage.Hurt — TODO(exact): `TrySpawnExplosion` (a crude-oil storage
/// unit's explosion) is not ported; then BaseVehicleModule's.
#[crate::probe::hit]
fn storage_module_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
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

/// port: ModularCar.PropagateDamageToModules(HitInfo,float,float,BaseVehicleModule) — each other live
/// module takes one `Range` share of every damage type, as `AcceptPropagatedDamage`.
#[crate::probe::hit]
fn propagate_damage_to_modules(world: &mut World, car: Entity, info: &HitInfo, min_propagation_percent: f32, max_propagation_percent: f32, ignore_module: Entity) {
    for m in children(world, car, "BaseVehicleModule") {
        if m == ignore_module || health(world, m) <= 0.0 {
            continue;
        }
        if is_dead(world, car) {
            break;
        }
        let share = crate::rand::range(world, "ModularCar.PropagateDamageToModules", min_propagation_percent, max_propagation_percent);
        for (t, &d) in info.damage_types.0.iter().enumerate() {
            if d > 0.0 {
                accept_propagated_damage(world, m, d * share, t, info.initiator, info.use_protection);
            }
            if is_dead(world, car) {
                break;
            }
        }
    }
    // The recorded call spans the nested OnModuleDamaged draws: ours stops short of its end.
    crate::rand::end_call(world, "ModularCar.PropagateDamageToModules");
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
        *cond = next.clamp(0.0, *max);
    }
    world.entity_mut(storage).insert(LootInventory(c));
    super::engine::storage::refresh_loadout_data(world, storage);
}
