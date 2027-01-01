//! The `CompleteTrain` objects of the cars our server moves: who is in which, in what order, at what speed.
//! Couplings themselves are the cars' saved `baseTrain` ids and flags `Reserved2` / `Reserved3`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_vehicle::complete_train::OnTrack;
use rsf_vehicle::train_collide::EndState;

use super::Engine;
use super::train_move::{Contents, ContentsKey};
use crate::base::flags::{self, RESERVED2, RESERVED3};
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex};
use crate::truth::trains::TrainTracks;

/// One `CompleteTrain`.
#[derive(Debug, Clone, Default)]
pub struct Set {
    pub cars: Vec<Entity>,
    /// `PrimaryTrainCar`: the leading car at the last `MovementTick`, which may have left the train since.
    pub primary: Option<Entity>,
    pub track_speed: f32,
    pub prev_track_speed: f32,
    /// `TotalForces` and `TotalMass`, as the last `ParamsTick` left them.
    pub forces: f32,
    pub mass: f32,
    pub last_moving_time: f32,
    /// `timeSinceLastChange`'s origin.
    pub changed_at: f32,
    /// `prevTrackSpeeds` by net id.
    pub body_speeds: Vec<(u64, f32)>,
    /// `ranUpdateTick`
    pub ran: bool,
    pub shunt: Option<super::train_shunt::Shunt>,
    /// `LinedUpToUnload` and `unloaderPos`
    pub lined_up: Option<(usize, rsf_physics::Vec3)>,
    /// `staticCollidingAtFront` / `Rear` with their monitored contents.
    pub front: EndState,
    pub rear: EndState,
}

/// A `TrainCar`'s side of it.
#[derive(Debug, Clone, Default)]
pub struct Car {
    pub set: u64,
    /// `coupledBackwards`
    pub backwards: bool,
    pub mass: f32,
    pub damping: f32,
    pub track: OnTrack,
    /// The body sleeps; update ticks since the last that moved it.
    pub asleep: bool,
    pub still: u8,
    /// What the front and rear `TriggerTrainCollisions` hold since the last physics step.
    pub contents: [Contents; 2],
    /// What `contents` were read under: nothing has moved there since while it stays the same.
    pub seen: [Option<ContentsKey>; 2],
    /// `timeSinceCouplingBlock`'s origin and the next `TrainContentsTick`, front and rear.
    pub blocked_at: [Option<f32>; 2],
    pub next_try: [Option<f32>; 2],
    /// `nextCollisionFXTime`
    pub next_fx: f32,
    /// Its first step on the server is over (`PostServerLoad`'s uncoupling has run).
    pub started: bool,
}

#[derive(Debug, Default)]
pub struct CompleteTrains {
    next: u64,
    pub sets: HashMap<u64, Set>,
    pub cars: HashMap<Entity, Car>,
    /// By barricade: `HittableByTrains.hitTrain` and whether `hitTrainTrigger` is that car's front one.
    pub hit_by: HashMap<Entity, (Entity, bool)>,
    /// `CoalingTower.unloadersInWorld`
    pub towers: Vec<(Entity, super::coaling_tower::Tower)>,
    /// By `PercentFullStorageContainer`: `prevPercentFull`.
    pub percent_full: HashMap<Entity, f32>,
}

/// port: CompleteTrain.TryGetAdjacentTrainCar
#[crate::probe::hit]
pub fn try_get_adjacent_train_car(world: &World, train_car: Entity, next: bool, forward_dir: rsf_physics::Vec3) -> Option<Entity> {
    let cars = &set_of(world, train_car)?.cars;
    let forward = crate::math::unity::rotate(crate::entity::bounds::world_frame(world, train_car).1, rsf_physics::v3(0.0, 0.0, 1.0));
    let forward = if car(world, train_car)?.backwards { forward * -1.0 } else { forward };
    let next = next == (crate::math::unity::dot_v(forward, forward_dir) >= 0.0);
    let i = cars.iter().position(|&c| c == train_car)?;
    cars.get(if next { i + 1 } else { i.checked_sub(1)? }).copied()
}

pub fn car(world: &World, e: Entity) -> Option<&Car> {
    world.get_resource::<TrainTracks>()?.live.cars.get(&e)
}

pub fn car_mut(world: &mut World, e: Entity) -> Option<&mut Car> {
    world.get_resource_mut::<TrainTracks>()?.into_inner().live.cars.get_mut(&e)
}

pub fn set_of(world: &World, e: Entity) -> Option<&Set> {
    let live = &world.get_resource::<TrainTracks>()?.live;
    live.sets.get(&live.cars.get(&e)?.set)
}

fn live(world: &mut World) -> &mut CompleteTrains {
    &mut world.resource_mut::<TrainTracks>().into_inner().live
}

/// `ServerInit`'s `UpdateCompleteTrain` of a car that is coupled to nothing yet.
pub fn register(world: &mut World, e: Entity, track: OnTrack) {
    let body = crate::vehicle::prefab(world, e).and_then(|i| i.components.rigidbodies.iter().find(|b| b.path.is_empty()));
    let (mass, damping) = body.map_or((0.0, 0.0), |b| (b.mass.unwrap_or(0.0), b.drag.unwrap_or(0.0)));
    if mass <= 0.0 {
        return;
    }
    live(world).cars.insert(e, Car { mass, damping, track, ..Default::default() });
    make(world, vec![e]);
}

/// port: TrainCar.GetTrackSpeed
#[crate::probe::hit]
pub fn track_speed(world: &World, e: Entity) -> f32 {
    let Some(s) = set_of(world, e) else { return 0.0 };
    if car(world, e).is_some_and(|c| c.backwards) { -s.track_speed } else { s.track_speed }
}

/// `TrainCar.GetPrevTrackSpeed`
pub fn prev_track_speed(world: &World, e: Entity) -> f32 {
    let Some(s) = set_of(world, e) else { return 0.0 };
    if car(world, e).is_some_and(|c| c.backwards) { -s.prev_track_speed } else { s.prev_track_speed }
}

/// `TrainCoupling.CoupledTo`: the other car and whether it holds on by its front.
pub fn coupled_to(world: &World, e: Entity, front: bool) -> Option<(Entity, bool)> {
    let b = world.get::<Restored>(e)?.0.base_train.as_deref()?;
    let (id, to_front) = if front { (b.front_coupling_id.0, b.front_coupling_to_front) } else { (b.rear_coupling_id.0, b.rear_coupling_to_front) };
    let &other = world.resource::<NetIndex>().0.get(&NetId(id)).filter(|_| id != 0)?;
    Some((other, to_front))
}

pub fn coupling_flag(front: bool) -> i32 {
    if front { RESERVED2 } else { RESERVED3 }
}

/// port: TrainCouplingController.GetAll
#[crate::probe::hit]
pub(super) fn get_all(world: &World, owner: Entity) -> Vec<Entity> {
    let mut all = vec![owner];
    for front in [false, true] {
        let mut at = coupled_to(world, owner, front);
        while let Some((e, end)) = at.filter(|&(e, end)| flags::has(world, e, coupling_flag(end)) && !all.contains(&e)) {
            if front { all.push(e) } else { all.insert(0, e) }
            at = coupled_to(world, e, !end);
        }
    }
    all
}

/// port: CompleteTrain.GetIsCoupledBackwards(Int32)
#[crate::probe::port(ent = None)]
pub(super) fn is_coupled_backwards(world: &World, cars: &[Entity], i: usize) -> bool {
    match (cars.len(), i) {
        (1, _) => false,
        (_, 0) => flags::has(world, cars[0], RESERVED2),
        _ => coupled_to(world, cars[i], true).is_none_or(|(e, _)| e != cars[i - 1]),
    }
}

/// `cars` as one `CompleteTrain` with `e`'s state (the vector bench's: `Init` would take the mean speed).
pub(super) fn share(world: &mut World, e: Entity, cars: Vec<Entity>) {
    let Some(set) = set_of(world, e).filter(|s| s.cars != cars).cloned() else { return };
    let live = live(world);
    live.next += 1;
    let id = live.next;
    for c in &cars {
        if let Some(c) = live.cars.get_mut(c) {
            c.set = id;
        }
    }
    live.sets.insert(id, Set { cars, ..set });
    let held: std::collections::HashSet<u64> = live.cars.values().map(|c| c.set).collect();
    live.sets.retain(|id, _| held.contains(id));
    face(world, e);
}

/// `coupledBackwards` of every car of `e`'s train as its couplings are now (the vector bench's).
pub(super) fn face(world: &mut World, e: Entity) {
    let cars = set_of(world, e).map(|s| s.cars.clone()).unwrap_or_default();
    for (i, &c) in cars.iter().enumerate() {
        let back = is_coupled_backwards(world, &cars, i);
        if let Some(c) = car_mut(world, c) {
            c.backwards = back;
        }
    }
}

/// port: TrainCar.UpdateCompleteTrain
#[crate::probe::hit]
pub fn update_complete_train(world: &mut World, e: Entity) {
    let all: Vec<_> = get_all(world, e).into_iter().filter(|&c| car(world, c).is_some()).collect();
    if !all.is_empty() {
        make(world, all);
    }
}

/// port: CompleteTrain.Init — the mean of the cars' speeds, each by its direction in the new train.
#[crate::probe::port(ent = None)]
fn make(world: &mut World, cars: Vec<Entity>) {
    let now = crate::determinism::start::time(world);
    let saved: Vec<f32> = cars.iter().map(|&c| track_speed(world, c)).collect();
    let backwards: Vec<bool> = (0..cars.len()).map(|i| is_coupled_backwards(world, &cars, i)).collect();
    let mut sum = 0.0f32;
    for (i, &c) in cars.iter().enumerate() {
        remove_from_complete_train(world, c);
        sum = if backwards[i] { sum - saved[i] } else { sum + saved[i] };
    }
    let speed = sum / cars.len() as f32;
    let live = live(world);
    live.next += 1;
    let id = live.next;
    for (i, c) in cars.iter().enumerate() {
        if let Some(c) = live.cars.get_mut(c) {
            c.set = id;
            c.backwards = backwards[i];
        }
    }
    let primary = cars.first().copied();
    live.sets.insert(id, Set { cars: cars.clone(), primary, track_speed: speed, prev_track_speed: speed, last_moving_time: now, changed_at: now, ..Default::default() });
    super::train_tick::params_tick(world, &cars);
}

/// port: TrainCar.RemoveFromCompleteTrain
/// port: CompleteTrain.RemoveTrainCar — the rest runs on, its speed turned round when its first car now faces the other way.
#[crate::probe::hit]
fn remove_from_complete_train(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    let live = live(world);
    let Some(id) = live.cars.get(&e).map(|c| c.set) else { return };
    let Some(set) = live.sets.get_mut(&id) else { return };
    let Some(i) = set.cars.iter().position(|&c| c == e) else { return };
    if set.cars.len() == 1 {
        live.sets.remove(&id);
        return;
    }
    // `coupledBackwards` of a car stays as it was when it joined
    let back = |c: Entity| live.cars.get(&c).is_some_and(|c| c.backwards);
    let was = back(set.cars[usize::from(i == 0)]);
    set.cars.remove(i);
    set.changed_at = now;
    if back(set.cars[0]) != was {
        set.track_speed *= -1.0;
    }
}

/// `TrainCar.DoServerDestroy`: uncoupled at both ends, out of its train.
pub fn on_destroy(world: &mut World, e: Entity) {
    if car(world, e).is_none() {
        return;
    }
    super::train_couple::uncouple(world, e, true);
    super::train_couple::uncouple(world, e, false);
    remove_from_complete_train(world, e);
    let live = live(world);
    live.cars.remove(&e);
    // it leaves every trigger as it dies
    for c in live.cars.values_mut() {
        c.contents.iter_mut().for_each(|c| c.trains.retain(|&t| t != e));
    }
}

/// What an engine's own model reads of its train.
pub fn mirror(world: &World, e: Entity, v: &mut rsf_vehicle::Vehicle) {
    let (Some(set), Some(c)) = (set_of(world, e), car(world, e)) else { return };
    let sign = if c.backwards { -1.0 } else { 1.0 };
    v.train.ct.track_speed = sign * set.track_speed;
    v.train.ct.prev_track_speed = sign * set.prev_track_speed;
    v.train.ct.last_moving_time = set.last_moving_time;
    v.train.ct.asleep = c.asleep;
    v.train.ct.num_cars = i32::try_from(set.cars.len()).unwrap_or(1);
}

/// [`mirror`] for every engine of `e`'s train.
pub fn mirror_all(world: &mut World, e: Entity) {
    let cars = set_of(world, e).map(|s| s.cars.clone()).unwrap_or_default();
    for c in cars {
        let Some(mut v) = world.get::<Engine>(c).map(|en| en.0.clone()) else { continue };
        mirror(world, c, &mut v);
        if let Some(mut en) = world.get_mut::<Engine>(c) {
            en.0.train.ct = v.train.ct;
        }
    }
}

/// port: CompleteTrain.ResetUpdateTick — `PostVehicleFixedUpdate` of all cars, after every car's `VehicleFixedUpdate`.
#[crate::probe::hit]
pub fn reset_update_ticks(world: &mut World) {
    let Some(tracks) = world.get_resource_mut::<TrainTracks>() else { return };
    for s in tracks.into_inner().live.sets.values_mut() {
        s.ran = false;
    }
}
