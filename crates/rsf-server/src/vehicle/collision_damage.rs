//! Ground vehicles' collision damage: on a live server the amount is `ground_damage`'s, in a replay vanilla's recorded one
//! (clock `car_damage`, tools/tap ClockTap). What a car's hit does from here on is `car_damage`'s.

use bevy_ecs::prelude::*;

use super::car_damage::{accept_propagated_damage, is, module_hurt};
use crate::combat::damage::COLLISION;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Outcome;

/// port: ModularCar.DoCollisionDamage — `damage` as Collision,
/// the vehicle the initiator, no protection.
/// port: GroundVehicle.DoCollisionDamage
#[crate::probe::hit]
pub fn do_collision_damage(world: &mut World, vehicle: Entity, hit: Entity, damage: f32) {
    let id = |e| crate::deployable::ctx::net_id(world, e);
    tracing::debug!("car_damage tt {} ent {} other {} dt {} ({damage})", crate::determinism::start::time(world).to_bits(), id(vehicle), id(hit), damage.to_bits());
    bike_rider_damage(world, vehicle, damage);
    if !is(world, vehicle, "ModularCar") {
        hurt(world, vehicle, hit_info(vehicle, vehicle, COLLISION, damage));
        return;
    }
    if is(world, hit, "BaseVehicleModule") {
        module_hurt(world, hit, &mut hit_info(vehicle, hit, COLLISION, damage));
    } else if hit == vehicle {
        let modules = super::attached_modules::attached(world, vehicle);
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
/// `playerDeathThreshold`; Collision from the bike, no protection. One hurt past `bike.playerdamageragdolltheshold`
/// is thrown off. TODO(exact): with no `GetMountRagdollVelocity`, as a horse's rider.
#[crate::probe::hit]
fn bike_rider_damage(world: &mut World, bike: Entity, damage: f32) {
    use crate::conn::convars;
    if !convars::flag(world, "bike.doplayerdamage", true) {
        return;
    }
    let thrown_past = convars::float(world, "bike.playerdamageragdolltheshold", 10.0);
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
        if amount > thrown_past && world.get_entity(p).is_ok() && !crate::combat::state::is_dead(world, p) {
            super::ragdoll::ragdoll(world, p);
        }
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
