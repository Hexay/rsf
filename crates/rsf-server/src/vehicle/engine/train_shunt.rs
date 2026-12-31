//! `CompleteTrain` under a coaling tower: moved a wagon on by its buttons, and braked over the unloading point.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_unity::mathf;
use rsf_vehicle::complete_train::integrate;

use super::Engine;
use super::coaling_tower::{self, Status};
use super::train_sets::{Set, car, set_of};
use super::train_tick::set_mut;
use crate::base::flags::RESERVED4;
use crate::combat::state::is_dead;
use crate::deployable::ctx;
use crate::entity::Networkable;
use crate::entity::bounds::world_frame;
use crate::math::unity as u;

/// `isShunting` and what goes with it.
#[derive(Debug, Clone, Copy)]
pub struct Shunt {
    pub direction: Vec3,
    pub distance: f32,
    pub target: Entity,
    /// Whose `ShuntEnded` is `shuntEndCallback`.
    pub tower: Entity,
    /// `timeSinceShuntStart`'s origin and `shuntStartPos2D`.
    pub since: f32,
    pub from: Vec3,
}

fn position_2d(world: &World, e: Entity) -> Vec3 {
    let p = world_frame(world, e).0;
    v3(p.x, p.z, 0.0)
}

fn has_throttle_input(world: &World, cars: &[Entity]) -> bool {
    cars.iter().any(|&c| world.get::<Engine>(c).is_some_and(|en| rsf_vehicle::train::has_throttle_input(&en.0)))
}

/// port: CompleteTrain.TryShuntCarTo
#[crate::probe::port(ent = None)]
pub fn try_shunt_car_to(world: &mut World, e: Entity, shunt: Shunt) -> Result<(), Status> {
    let set = set_of(world, e).ok_or(Status::NoTrainCar)?;
    if set.shunt.is_some() {
        return Err(Status::AlreadyShunting);
    }
    if set.track_speed.abs() > 0.1 {
        return Err(Status::TrainIsMoving);
    }
    if has_throttle_input(world, &set.cars) {
        return Err(Status::TrainHasThrottle);
    }
    let since = crate::determinism::start::time(world);
    let from = position_2d(world, shunt.target);
    if let Some(s) = set_mut(world, e) {
        s.shunt = Some(Shunt { since, from, ..shunt });
    }
    Ok(())
}

/// port: CompleteTrain.EndShunting
#[crate::probe::port(ent = None)]
pub fn end_shunting(world: &mut World, e: Entity, status: Status) {
    if let Some(s) = set_mut(world, e).and_then(|s| s.shunt.take()) {
        coaling_tower::shunt_ended(world, s.tower, status);
    }
}

/// `ParamsTick`'s end of a shunt: a driver has opened the throttle.
pub fn end_on_throttle(world: &mut World, e: Entity, cars: &[Entity]) {
    if set_of(world, e).is_some_and(|s| s.shunt.is_some()) && has_throttle_input(world, cars) {
        end_shunting(world, e, Status::TrainHasThrottle);
    }
}

/// `MovementTick`'s new track speed before the collisions: the forces or the shunt, then the damping.
pub fn driven_speed(world: &mut World, e: Entity, forces: f32, mass: f32, damping: f32, dt: f32) -> Option<f32> {
    let Set { track_speed: speed, shunt, cars, lined_up, .. } = set_of(world, e)?.clone();
    let speed = match shunt {
        None => integrate(speed, forces, mass, 0.0, dt),
        Some(s) => shunt_speed(world, e, s, speed, dt),
    };
    let damping = lined_up.map_or(damping, |(i, at)| unloader_damping(world, cars[i], at, speed, damping));
    Some(integrate(speed, 0.0, mass, damping, dt))
}

fn shunt_speed(world: &mut World, e: Entity, s: Shunt, speed: f32, dt: f32) -> f32 {
    // vanilla asks `PrimaryTrainCar`; every car of a train gives the same answer
    let Some(primary) = set_of(world, e).map(|set| set.cars[0]) else { return speed };
    let forward = u::rotate(world_frame(world, primary).1, v3(0.0, 0.0, 1.0));
    let ahead = (u::dot_v(s.direction, forward) >= 0.0) != car(world, primary).is_some_and(|c| c.backwards);
    if world.get::<Networkable>(s.target).is_none() || is_dead(world, s.target) {
        end_shunting(world, e, Status::NoTrainCar);
        return speed;
    }
    let mut top = 4.0;
    let left = s.distance - (s.from - position_2d(world, s.target)).length();
    if left < 2.0 {
        top *= mathf::lerp(0.1, 1.0, mathf::inverse_lerp(0.0, 2.0, left));
    }
    let speed = mathf::move_towards(speed, if ahead { top } else { -top }, dt * 10.0);
    if crate::determinism::start::time(world) - s.since > 20.0 || left <= 0.0 {
        end_shunting(world, e, Status::NoError);
        return 0.0;
    }
    speed
}

fn unloader_damping(world: &World, wagon: Entity, unloader: Vec3, speed: f32, damping: f32) -> f32 {
    let speed = speed.abs();
    if speed <= 1.0 || !ctx::is(world, wagon, super::wagon_loot::CLASS) {
        return damping;
    }
    let mut near = mathf::inverse_lerp(2.0, 0.0, super::coaling_bounds::min_dist_to_unloading_area(world, wagon, unloader));
    if speed < 2.0 {
        near *= speed - 1.0;
    }
    mathf::lerp(damping, 3.5, near)
}

/// port: CompleteTrain.CheckLinedUpToUnload — the car's index and `unloaderPos`.
#[crate::probe::port(ent = None)]
pub fn check_lined_up_to_unload(world: &mut World, cars: &[Entity]) -> Option<(usize, Vec3)> {
    for (i, &c) in cars.iter().enumerate() {
        if let Some((lined_up, at)) = coaling_tower::is_under_an_unloader(world, c) {
            ctx::set(world, c, RESERVED4, lined_up);
            if lined_up {
                return Some((i, at));
            }
        }
    }
    None
}
