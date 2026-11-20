//! `BaseVehicle.CanPushNow` and its overrides, dispatched on the most derived class. Short-circuit
//! order is vanilla's (each predicate is a probed call).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use crate::base::flags::{self, BROKEN, ON, RESERVED6, RESERVED7, RESERVED12, RESERVED16};
use crate::entity::bounds::world_frame;
use crate::entity::player::{Player, life};
use crate::entity::standing::{is_on_ground, is_standing_on_entity, is_swimming, on_ladder};

/// `Vehicle Detailed`.
const DETAILED: i32 = 8192;
/// PlayerBoat's and Tugboat's standing-on mask.
const BOAT_MASK: i32 = 1_218_652_417;

fn mounted(world: &World, p: Entity) -> bool {
    world.get::<super::Mounted>(p).is_some()
}

fn is(world: &World, e: Entity, class: &str) -> bool {
    super::prefab(world, e).is_some_and(|p| p.is(class))
}

fn pos(world: &World, e: Entity) -> PVec3 {
    world_frame(world, e).0
}

/// `BaseVehicle.IsFlipped`.
fn is_flipped(world: &World, e: Entity) -> bool {
    world_frame(world, e).1.rotate(v3(0.0, 1.0, 0.0)).y <= 0.175
}

/// `BaseVehicle.IsStationary`.
fn stationary(world: &World, e: Entity) -> bool {
    flags::has(world, e, RESERVED7)
}

fn water_factor(world: &World, p: Entity) -> f32 {
    crate::metabolism::environment::water_factor(world, p)
}

/// The CanPushNow of `target`'s class.
pub fn can_push_now(world: &mut World, pusher: Entity, target: Entity) -> bool {
    let w = &*world;
    if ["BaseArcadeMachine", "ScrapTransportHelicopter", "CH47Helicopter"].iter().any(|c| is(w, target, c)) {
        false
    } else if is(w, target, "PlayerHelicopter") {
        player_helicopter(w, pusher, target)
    } else if is(w, target, "BaseModularVehicle") {
        modular_vehicle(w, pusher, target)
    } else if is(w, target, "Ballista") {
        siege_weapon(w, pusher, target) && !gun_mounted(world, target)
    } else if is(w, target, "Catapult") {
        catapult(w, pusher, target)
    } else if is(w, target, "SiegeTower") {
        siege_tower(w, pusher, target)
    } else if is(w, target, "BaseSiegeWeapon") {
        siege_weapon(w, pusher, target)
    } else if is(w, target, "GroundVehicle") {
        ground_vehicle(w, pusher, target)
    } else if is(w, target, "BaseSubmarine") {
        submarine(w, pusher, target)
    } else if is(w, target, "Tugboat") {
        tugboat(w, pusher, target)
    } else if is(w, target, "MotorRowboat") {
        motor_rowboat(w, pusher, target)
    } else if is(w, target, "PlayerBoat") {
        player_boat(w, pusher, target)
    } else {
        base(w, target)
    }
}

/// port: BaseVehicle.CanPushNow
#[crate::probe::hit]
fn base(world: &World, target: Entity) -> bool {
    !flags::has(world, target, ON)
}

/// port: PlayerHelicopter.CanPushNow
#[crate::probe::hit]
fn player_helicopter(world: &World, pusher: Entity, target: Entity) -> bool {
    base(world, target) && is_on_ground(world, pusher) && !mounted(world, pusher)
}

/// port: GroundVehicle.CanPushNow
#[crate::probe::hit]
fn ground_vehicle(world: &World, pusher: Entity, target: Entity) -> bool {
    base(world, target)
        && !(mounted(world, pusher) || is_swimming(world, pusher))
        && !is_standing_on_entity(world, pusher, target, DETAILED)
}

/// port: BaseModularVehicle.CanPushNow — TODO `IsEditableNow` (a car
/// lift's `inEditableLocation`): never. Car code locks are not modelled (`keycode`), so
/// `CarLock.HasLockPermission` is the pusher being alive.
/// port: ModularCar.CanPushNow
#[crate::probe::hit]
fn modular_vehicle(world: &World, pusher: Entity, target: Entity) -> bool {
    if !ground_vehicle(world, pusher, target) || flags::has(world, target, RESERVED6) {
        return false;
    }
    if !is(world, target, "ModularCar") {
        return true;
    }
    let alive = world.get::<Player>(pusher).is_some_and(|p| p.lifestate == life::ALIVE);
    !(crate::world::safe_zone_trigger::in_safe_zone(world, pusher) && !alive)
}

/// port: BaseSiegeWeapon.CanPushNow
#[crate::probe::hit]
fn siege_weapon(world: &World, pusher: Entity, target: Entity) -> bool {
    ground_vehicle(world, pusher, target)
        && !flags::has(world, target, RESERVED12)
        && !(mounted(world, pusher) || is_swimming(world, pusher))
        && !is_standing_on_entity(world, pusher, target, DETAILED)
}

/// port: Catapult.CanPushNow
#[crate::probe::hit]
fn catapult(world: &World, pusher: Entity, target: Entity) -> bool {
    siege_weapon(world, pusher, target) && super::catapult::since_last_fire(world, target) > 2.0
}

/// port: Ballista.IsGunMounted — its `BallistaGun` child has a rider.
#[crate::probe::hit]
fn gun_mounted(world: &mut World, target: Entity) -> bool {
    let kids = crate::children::children_of(world, target);
    kids.into_iter().find(|&c| is(world, c, "BallistaGun")).is_some_and(|g| super::mount::mounted_on(world, g).is_some())
}

/// port: SiegeTower.CanPushNow — `Reserved16`, a pusher on a tower child (parent's parent), and
/// more than 2 m off its height.
#[crate::probe::hit]
fn siege_tower(world: &World, pusher: Entity, target: Entity) -> bool {
    if flags::has(world, target, RESERVED16) {
        return false;
    }
    let on_child = crate::parent::of(world, pusher).and_then(|p| crate::children::parent_of(world, p.entity)) == Some(target);
    !on_child && (pos(world, target).y - pos(world, pusher).y).abs() <= 2.0
}

/// port: BaseSubmarine.CanPushNow
#[crate::probe::hit]
fn submarine(world: &World, pusher: Entity, target: Entity) -> bool {
    base(world, target)
        && !(mounted(world, pusher) || is_swimming(world, pusher) || !is_on_ground(world, pusher))
        && !is_standing_on_entity(world, pusher, target, DETAILED)
}

/// `!IsStationary() || (!(WaterFactor() <= 0.6f) && !IsFlipped())`.
fn boat_moving_or_wading(world: &World, pusher: Entity, target: Entity) -> bool {
    !stationary(world, target) || (water_factor(world, pusher) > 0.6 && !is_flipped(world, target))
}

fn standing_on_upright(world: &World, pusher: Entity, target: Entity, mask: i32) -> bool {
    !is_flipped(world, target) && is_standing_on_entity(world, pusher, target, mask)
}

fn health_positive(world: &World, e: Entity) -> bool {
    super::conditionals::health_fraction(world, e) > 0.0
}

/// port: MotorRowboat.CanPushNow (RHIB)
#[crate::probe::hit]
fn motor_rowboat(world: &World, pusher: Entity, target: Entity) -> bool {
    if !base(world, target) || boat_moving_or_wading(world, pusher, target) || standing_on_upright(world, pusher, target, DETAILED) {
        return false;
    }
    if (pos(world, pusher) - pos(world, target)).length() > 5.0 || flags::has(world, target, BROKEN) {
        return false;
    }
    !mounted(world, pusher) && is_on_ground(world, pusher) && health_positive(world, target) && show_push_menu(world, pusher, target)
}

/// port: MotorRowboat.ShowPushMenu
#[crate::probe::hit]
fn show_push_menu(world: &World, player: Entity, target: Entity) -> bool {
    if standing_on_upright(world, player, target, DETAILED) || !stationary(world, target) {
        return false;
    }
    water_factor(world, player) <= 0.6 || is_flipped(world, target)
}

/// port: Tugboat.CanPushNow — TODO `IsBuildingBlockedByVehicle` (vehicle privilege) is never
/// blocked; the hull point's water is `GetWaterSurface` without waves.
#[crate::probe::hit]
fn tugboat(world: &World, pusher: Entity, target: Entity) -> bool {
    if flags::has(world, target, ON) || boat_moving_or_wading(world, pusher, target) || standing_on_upright(world, pusher, target, BOAT_MASK) {
        return false;
    }
    let (p, q) = world_frame(world, target);
    let under = p + q.rotate(v3(0.0, -1.0, 0.0));
    if under.y - crate::events::cargo::water_surface(world, under) > 2.0 || flags::has(world, target, BROKEN) {
        return false;
    }
    !mounted(world, pusher) && is_on_ground(world, pusher) && health_positive(world, target)
}

/// port: PlayerBoat.CanPushNow — TODO `Anchored` and `IsBuildingBlockedByVehicle`: neither is
/// modelled (no server-side player boats), so never.
#[crate::probe::hit]
fn player_boat(world: &World, pusher: Entity, target: Entity) -> bool {
    if flags::has(world, target, ON) || on_ladder(world, pusher) || crate::parent::of(world, pusher).is_some_and(|p| p.entity == target) {
        return false;
    }
    if standing_on_upright(world, pusher, target, BOAT_MASK) || flags::has(world, target, BROKEN) {
        return false;
    }
    !mounted(world, pusher) && health_positive(world, target)
}
