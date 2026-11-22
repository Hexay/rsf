//! Ground vehicles' collision damage on vanilla's recorded runs (clock `car_damage`, tools/tap
//! ClockTap): the amount is physics (contact impulses, `OnHurtTriggerOccupant`) and pinned; what
//! a hit does from `DoCollisionDamage` on is ported — module propagation and engine-part wear.
//! Not modelled: a dead car's `deathDamageCounter` gib, `DoExplosionForce`, module item condition
//! sync. Vectors: data/vectors/server/hurt (data/scenarios/hurt.txt).

use std::cell::RefCell;

use bevy_ecs::prelude::*;

use crate::combat::damage::{COLLISION, DECAY};
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Outcome;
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
fn children(world: &mut World, e: Entity, t: &str) -> Vec<Entity> {
    let mut v: Vec<(u64, Entity)> = world.query::<(Entity, &Networkable)>().iter(world).map(|(k, n)| (n.id.0, k)).collect();
    v.sort_unstable();
    v.into_iter().map(|(_, k)| k).filter(|&k| crate::children::parent_of(world, k) == Some(e) && is(world, k, t)).collect()
}

/// `BaseVehicleModule.Vehicle` when it is a modular car.
fn car_of(world: &World, module: Entity) -> Option<Entity> {
    crate::children::parent_of(world, module).filter(|&c| is(world, module, "BaseVehicleModule") && is(world, c, "ModularCar"))
}

/// port: ModularCar.DoCollisionDamage — `damage` as Collision,
/// the vehicle the initiator, no protection.
/// port: GroundVehicle.DoCollisionDamage
#[crate::probe::hit]
pub fn do_collision_damage(world: &mut World, vehicle: Entity, hit: Entity, damage: f32) {
    bike_rider_damage(world, vehicle, damage);
    if !is(world, vehicle, "ModularCar") {
        hurt(world, vehicle, hit_info(vehicle, vehicle, COLLISION, damage));
        return;
    }
    if is(world, hit, "BaseVehicleModule") {
        module_hurt(world, hit, &mut hit_info(vehicle, hit, COLLISION, damage));
    } else if hit == vehicle {
        let modules = children(world, vehicle, "BaseVehicleModule");
        if modules.is_empty() {
            hurt(world, vehicle, hit_info(vehicle, vehicle, COLLISION, damage));
            return;
        }
        let amount = damage / modules.len() as f32;
        for m in modules {
            accept_propagated_damage(world, m, amount, COLLISION, Some(vehicle), false);
        }
    }
}

/// port: Bike.DoCollisionDamage's riders (`bike.doplayerdamage`): past `playerDamageThreshold`
/// the driver takes `(damage − threshold) / 2`, passengers half that, 9999 past
/// `playerDeathThreshold`; Collision from the bike, no protection. The ragdoll past
/// `bike.playerdamageragdolltheshold` is not ported.
#[crate::probe::hit]
fn bike_rider_damage(world: &mut World, bike: Entity, damage: f32) {
    let Some((threshold, death)) = super::prefab(world, bike).and_then(|i| i.fields.vehicle.as_ref()?.engine?.bike_player_damage) else {
        return;
    };
    if damage <= threshold {
        return;
    }
    let driver = if damage > death { 9999.0 } else { (damage - threshold) / 2.0 };
    let passenger = if damage > death { 9999.0 } else { driver * 0.5 };
    for seat in super::seats_of(world, bike) {
        let Some(p) = super::mount::mounted_on(world, seat) else { continue };
        let amount = if super::is_driver_seat(world, bike, seat) { driver } else { passenger };
        let mut info = hit_info(bike, p, COLLISION, amount);
        crate::combat::player::hurt(world, p, &mut info);
    }
}

fn hit_info(attacker: Entity, target: Entity, kind: usize, amount: f32) -> HitInfo {
    let mut info = HitInfo::new_damage(Some(attacker), target, kind, amount, rsf_physics::Vec3::ZERO, rsf_physics::Vec3::ZERO);
    info.use_protection = false;
    info
}

/// port: BaseCombatEntity.Hurt(HitInfo) for a vehicle or module; its `Die` as decay's.
#[crate::probe::hit]
fn hurt(world: &mut World, e: Entity, mut info: HitInfo) -> HitInfo {
    if crate::combat::structure::hurt(world, e, &mut info) == Outcome::Died {
        crate::melee::on_died(world, e, &info);
    }
    info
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

/// port: BaseCombatEntity.Hurt(HitInfo) on a module: its `Die` is empty, so it stays alive at 0; the health
/// setter's `BaseVehicleModule.OnHealthChanged` → `ModularCar.ModuleReachedZeroHealth`.
#[crate::probe::hit]
fn module_base_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
    if is_dead(world, module) {
        return;
    }
    if crate::combat::hurt::base_hurt(world, module, info, |w, i| crate::combat::structure::scale_damage(w, module, i))
        && let Some(car) = car_of(world, module).filter(|&c| !is_dead(world, c))
    {
        module_reached_zero_health(world, car);
    }
}

/// port: ModularCar.ModuleReachedZeroHealth — every module at 0: the car dies (`OnDied` with
/// `vehicle.carwrecks` and modules: a network update; its dismounts and lock removal not ported).
#[crate::probe::hit]
fn module_reached_zero_health(world: &mut World, car: Entity) {
    if children(world, car, "BaseVehicleModule").into_iter().all(|m| health(world, m) <= 0.0) && crate::combat::hurt::die(world, car) {
        world.entity_mut(car).insert(crate::entity::NetworkDirty);
    }
}

/// A module's `Hurt(HitInfo)` (virtual).
fn module_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
    if is(world, module, "VehicleModuleEngine") {
        engine_module_hurt(world, module, info);
    } else if is(world, module, "VehicleModuleStorage") {
        storage_module_hurt(world, module, info);
    } else {
        vehicle_module_hurt(world, module, info);
    }
}

/// port: BaseVehicleModule.Hurt — `ModularCar.ModuleHurt` while on a car, then base Hurt.
#[crate::probe::hit]
fn vehicle_module_hurt(world: &mut World, module: Entity, info: &mut HitInfo) {
    if let Some(car) = car_of(world, module) {
        car_module_hurt(world, car, module, info);
    }
    module_base_hurt(world, module, info);
}

/// port: ModularCar.ModuleHurt — a live car spreads non-decay damage (15–40 %) while the hurt
/// module `PropagateDamage`s.
#[crate::probe::hit]
fn car_module_hurt(world: &mut World, car: Entity, hurt_module: Entity, info: &HitInfo) {
    if !is_dead(world, car) && propagates(hurt_module) && info.damage_types.get(DECAY) == 0.0 {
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
    if info.damage_types.majority() != DECAY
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

/// port: BaseVehicleModule.AcceptPropagatedDamage — `Hurt(amount, type, attacker, useProtection)`
/// with `PropagateDamage` off. TODO(exact): `HitInfo.Init` puts the hit at the module and
/// `PointStart` at the attacker (ours: zero); a null attacker stays null (ours: the car).
#[crate::probe::hit]
fn accept_propagated_damage(world: &mut World, module: Entity, amount: f32, r#type: usize, attacker: Option<Entity>, use_protection: bool) {
    let Some(attacker) = attacker.or_else(|| car_of(world, module)) else { return };
    let mut info = hit_info(attacker, module, r#type, amount);
    info.use_protection = use_protection;
    set_propagates(module, false);
    module_hurt(world, module, &mut info);
    set_propagates(module, true);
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
