//! A BaseVehicle's own `Hurt(HitInfo)` overrides, each ending in `BaseVehicle.Hurt` (`car_damage::base_vehicle_hurt`).
//! Modules take theirs in `car_damage`; AttackHelicopter's threshold toggle and SiegeTower's doors are elsewhere.
//! Each returns whether BaseCombatEntity.Hurt's `Die` ran (health at 0); `OnDied` is the caller's.

use bevy_ecs::prelude::*;

use super::attached_modules::attached;
use super::car_damage::{base_vehicle_hurt, is, propagate_damage_to_modules};
use crate::combat::damage::DECAY;
use crate::combat::hit::HitInfo;
use crate::combat::state::is_dead;

/// The virtual `Hurt(HitInfo)` of a non-module BaseVehicle (`combat::structure::hurt`).
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    if is(world, e, "TrainEngine") {
        train_engine_hurt(world, e, info)
    } else if is(world, e, "TrainCar") {
        train_car_hurt(world, e, info)
    } else if is(world, e, "RidableHorse") {
        ridable_horse_hurt(world, e, info)
    } else if is(world, e, "ModularCar") {
        modular_car_hurt(world, e, info)
    } else {
        vehicle_base(world, e, info)
    }
}

/// `base.Hurt(info)` down to BaseVehicle's, with BaseCombatEntity.Hurt's `Die` at 0 health.
fn vehicle_base(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    base_vehicle_hurt(world, e, info) && crate::combat::hurt::die(world, e)
}

/// port: TrainCar.Hurt — nothing while `RecentlySpawned`.
#[crate::probe::hit]
pub fn train_car_hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    !super::engine::train_car::recently_spawned(world, e) && vehicle_base(world, e, info)
}

/// port: TrainEngine.Hurt — `engineDamage.TakeDamage(total)` for a hit within √2 m of `engineLocalOffset`, then
/// TrainCar's.
#[crate::probe::hit]
pub fn train_engine_hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    // TODO(exact): engineLocalOffset (the engineWorldCol BoxCollider's pose) is in no truth, so no hit is an engine hit
    // and EngineDamageOverTime never sets Reserved10 (engine slowed).
    train_car_hurt(world, e, info)
}

/// port: RidableHorse.Hurt — nothing while `IsForSale` (`Reserved2`).
#[crate::probe::hit]
pub fn ridable_horse_hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    !crate::base::flags::has(world, e, crate::base::flags::RESERVED2) && vehicle_base(world, e, info)
}

/// port: ModularCar.Hurt — alive, not transfer protected and no Decay: `PropagateDamageToModules(info, 0.5 / n,
/// 0.9 / n, null)` over the n attached modules; then BaseVehicle's.
#[crate::probe::hit]
pub fn modular_car_hurt(world: &mut World, car: Entity, info: &mut HitInfo) -> bool {
    if !is_dead(world, car) && !crate::entity::flags_port::is_transfer_protected(world, car) && info.damage_types.0[DECAY] == 0.0 {
        let n = attached(world, car).len() as f32;
        propagate_damage_to_modules(world, car, info, 0.5 / n, 0.9 / n, None);
    }
    vehicle_base(world, car, info)
}
