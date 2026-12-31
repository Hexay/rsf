//! `CompleteTrain.UpdateTick` over all of a train's cars, run by the first of them that ticks.
//! Under a coaling tower: `train_shunt`. TODO(exact): cinematic driving.

use bevy_ecs::prelude::*;
use rsf_physics::v3;
use rsf_vehicle::Vehicle;
use rsf_vehicle::complete_train::{KINEMATIC_SLEEP_STEPS, TRAINCAR_MAX_SPEED, get_forces};

use super::Engine;
use super::env::WorldEnv;
use super::train_move::{self, Move};
use super::train_sets::{self, Car, Set, car, car_mut, coupled_to};
use super::train_signal::TrackUser;
use crate::base::flags::{self, ON, RESERVED3, RESERVED7};
use crate::entity::bounds::world_frame;
use crate::truth::trains::{CarDef, TrainTracks};

/// port: TrainCar.VehicleFixedUpdate — a wagon's; an engine's comes through its model (`Env::train_tick`).
#[crate::probe::hit]
pub fn wagon_fixed_update(world: &mut World, e: Entity) {
    if let Some(still) = train_move::stationary(world, e)
        && flags::has(world, e, RESERVED7) != still
    {
        flags::set(world, e, RESERVED7, still);
    }
    update_tick(world, e, crate::item_physics::FIXED_DT);
}

pub(super) fn set_mut(world: &mut World, e: Entity) -> Option<&mut Set> {
    let live = &mut world.get_resource_mut::<TrainTracks>()?.into_inner().live;
    live.sets.get_mut(&live.cars.get(&e)?.set)
}

/// port: CompleteTrain.UpdateTick
#[crate::probe::port(ent = None)]
pub fn update_tick(world: &mut World, e: Entity, dt: f32) {
    let Some(set) = set_mut(world, e).filter(|s| !s.ran) else { return };
    set.ran = true;
    let shunting = set.shunt.is_some();
    let cars = set.cars.clone();
    let mut all_asleep = true;
    for &c in &cars {
        let Some(c) = car_mut(world, c) else { continue };
        c.still = c.still.saturating_add(1);
        all_asleep &= c.asleep;
    }
    let ends = ends(world, &cars);
    let engine_on = cars.iter().any(|&c| world.get::<Engine>(c).is_some() && flags::has(world, c, ON));
    let colliding = has_any_collisions(world, &ends);
    if all_asleep && !engine_on && !colliding && !shunting {
        if let Some(s) = set_mut(world, e) {
            s.track_speed = 0.0;
        }
        return;
    }
    let (forces, mass) = params_tick(world, &cars);
    super::train_shunt::end_on_throttle(world, e, &cars);
    movement_tick(world, e, &cars, ends, forces, mass, dt);
    let lined_up = super::train_shunt::check_lined_up_to_unload(world, &cars);
    if let Some(s) = set_mut(world, e) {
        s.lined_up = lined_up;
    }
    let now = crate::determinism::start::time(world);
    for &c in &cars {
        let Some(c) = car_mut(world, c) else { continue };
        c.asleep = c.still >= KINEMATIC_SLEEP_STEPS || (c.asleep && c.still > 0);
    }
    let Some(set) = set_mut(world, e) else { return };
    if set.track_speed.abs() > 0.1 {
        set.last_moving_time = now;
    }
    if !engine_on && !colliding && f64::from(now) > f64::from(set.last_moving_time) + 10.0 {
        set.track_speed = 0.0;
        for c in cars {
            if let Some(c) = car_mut(world, c) {
                c.asleep = true;
            }
        }
    }
}

/// port: CompleteTrain.HasAnyCollisions
#[crate::probe::port(ent = None)]
pub(super) fn has_any_collisions(world: &World, ends: &[(Entity, bool); 2]) -> bool {
    ends.iter().any(|&(c, front)| car(world, c).is_some_and(|c| c.contents[usize::from(!front)].any()))
}

/// `frontCollisionTrigger` and `rearCollisionTrigger`: whose, and whether it is that car's front one.
pub(super) fn ends(world: &World, cars: &[Entity]) -> [(Entity, bool); 2] {
    let (first, last) = (cars[0], cars[cars.len() - 1]);
    if cars.len() == 1 {
        return [(first, true), (first, false)];
    }
    [(first, flags::has(world, first, RESERVED3)), (last, flags::has(world, last, RESERVED3))]
}

/// port: CompleteTrain.ParamsTick — forces by direction; the heaviest car's whole mass, the others' at 0.4.
#[crate::probe::port(ent = None)]
pub(super) fn params_tick(world: &mut World, cars: &[Entity]) -> (f32, f32) {
    let infos: Vec<(f32, bool)> = cars.iter().map(|&c| car(world, c).map_or((0.0, false), |c| (c.mass, c.backwards))).collect();
    let (mut heaviest, mut most) = (0, 0.0);
    for (i, &(m, _)) in infos.iter().enumerate() {
        if m > most {
            (heaviest, most) = (i, m);
        }
    }
    let (mut forces, mut mass) = (0.0f32, 0.0f32);
    for (i, (&c, &(m, backwards))) in cars.iter().zip(&infos).enumerate() {
        let f = car_forces(world, c, m);
        forces += if backwards { -f } else { f };
        mass = if i == heaviest { mass + m } else { (f64::from(mass) + f64::from(m) * f64::from(0.4f32)) as f32 };
    }
    if let Some(s) = set_mut(world, cars[0]) {
        (s.forces, s.mass) = (forces, mass);
    }
    (forces, mass)
}

fn car_forces(world: &mut World, c: Entity, mass: f32) -> f32 {
    let mut v = world.get::<Engine>(c).map_or_else(Vehicle::default, |en| en.0.clone());
    v.train.mass = mass;
    v.flags = flags::get(world, c);
    if world.get::<Engine>(c).is_some() {
        super::train::refresh(world, c, &mut v);
        train_sets::mirror(world, c, &mut v);
    } else {
        v.flags = 0;
    }
    get_forces(&mut WorldEnv::new(world, c), &v)
}

/// port: CompleteTrain.MovementTick
#[crate::probe::port(ent = None)]
pub(super) fn movement_tick(world: &mut World, e: Entity, cars: &[Entity], ends: [(Entity, bool); 2], forces: f32, mass: f32, dt: f32) {
    let damping = car(world, cars[0]).map_or(0.0, |c| c.damping);
    let Some(set) = set_mut(world, e) else { return };
    set.prev_track_speed = set.track_speed;
    let Some(driven) = super::train_shunt::driven_speed(world, e, forces, mass, damping, dt) else { return };
    if let Some(set) = set_mut(world, e) {
        set.track_speed = driven;
    }
    let Some(speed) = super::train_hit::apply_collisions_to_track_speed(world, e, ends, driven, mass, dt) else { return };
    if speed != driven {
        super::train_shunt::end_shunting(world, e, super::coaling_tower::Status::GenericError);
    }
    let speed = crate::math::mathf::clamp(speed, 0.0 - (TRAINCAR_MAX_SPEED - 1.0), TRAINCAR_MAX_SPEED - 1.0);
    let Some(set) = set_mut(world, e) else { return };
    set.track_speed = speed;
    let mut order = cars.to_vec();
    if speed < 0.0 || (speed == 0.0 && forces < 0.0) {
        order.reverse();
    }
    set.primary = order.first().copied();
    if speed == 0.0 && forces == 0.0 {
        return;
    }
    let selection = track_selection(world, cars, order[0]);
    front_train_car_tick(world, order[0], selection, dt);
    for w in order.windows(2) {
        move_other_train_car(world, w[1], w[0]);
    }
}

/// port: CompleteTrain.GetTrackSelection — the first engine's choice, mirrored when it faces against the leading car.
#[crate::probe::port(ent = None)]
pub(super) fn track_selection(world: &World, cars: &[Entity], primary: Entity) -> i32 {
    let backwards = |e: Entity| car(world, e).is_some_and(|c| c.backwards);
    for &c in cars {
        let own = world.get::<Engine>(c).map_or(0, |en| en.0.train.track_selection);
        match own {
            0 => {}
            1 | 2 if backwards(c) != backwards(primary) => return 3 - own,
            _ => return own,
        }
    }
    0
}

/// port: TrainCar.FrontTrainCarTick
#[crate::probe::hit]
fn front_train_car_tick(world: &mut World, e: Entity, track_selection: i32, dt: f32) {
    let Some(from) = world.get::<TrackUser>(e).copied() else { return };
    let dist = train_sets::track_speed(world, e) * dt;
    let alt = car(world, e).and_then(|c| c.track.rear_section).filter(|&r| r != from.spline);
    train_move::move_front_wheels(world, e, Move { from, dist, alt, selection: track_selection });
}

/// `DistFrontWheelToFrontCoupling` / `BackCoupling`.
fn coupling_dist(world: &World, e: Entity, front: bool) -> f32 {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return 0.0 };
    let bogie = world.resource::<TrainTracks>().cars.get(&prefab).map_or(0.0, |c: &CarDef| c.front_bogie.z);
    let field = if front { "frontCoupling" } else { "rearCoupling" };
    let z = world.resource::<crate::truth::Prefabs>().field_poses.get(prefab, field).map_or(0.0, |p| p.position.z);
    if front { z - bogie } else { 0.0 - z + bogie }
}

/// port: CompleteTrain.MoveOtherTrainCar
#[crate::probe::port(ent = None)]
pub(super) fn move_other_train_car(world: &mut World, e: Entity, prev: Entity) {
    let front = coupled_to(world, e, true).filter(|c| c.0 == prev);
    let Some((ours, (_, theirs))) = front.map(|c| (true, c)).or_else(|| coupled_to(world, e, false).filter(|c| c.0 == prev).map(|c| (false, c))) else {
        return;
    };
    let dist = coupling_dist(world, e, ours) + coupling_dist(world, prev, theirs);
    let Some(from) = world.get::<TrackUser>(prev).copied() else { return };
    other_train_car_tick(world, e, from, if ours { -dist } else { dist });
}

/// port: TrainCar.OtherTrainCarTick
#[crate::probe::hit]
pub(super) fn other_train_car_tick(world: &mut World, e: Entity, from: TrackUser, distance_offset: f32) {
    let alt = world.get::<TrackUser>(e).map(|t| t.spline);
    train_move::move_front_wheels(world, e, Move { from, dist: distance_offset, alt, selection: 0 });
}

/// `TrainCar.GetLocalVelocityServer`
pub fn velocity(world: &World, e: Entity) -> rsf_physics::Vec3 {
    crate::math::unity::rotate(world_frame(world, e).1, v3(0.0, 0.0, 1.0)) * train_sets::track_speed(world, e)
}

/// The body sleeps.
pub fn asleep(world: &World, e: Entity) -> bool {
    car(world, e).is_some_and(|c: &Car| c.asleep)
}
