//! A train's two ends against other trains and bodies: speed, damage, the effect.
//! TODO(exact): `trainContents`, `otherRigidbodyContents` and `colliderContents` are HashSets (insertion order); ours are in overlap order.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_unity::arr::{arr, vec3};
use rsf_vehicle::complete_train_port::{ApplyCollisionsEnv, BodyHit, CollisionEnd, TriggerBody, TriggerTrain, apply_collisions, handle_rigidbody_collision};
use rsf_vehicle::train_collide::{EndState, StaticCollision, handle_static_collisions};

use super::train_move::Contents;
use super::train_sets::{Set, car, car_mut, prev_track_speed, set_of};
use super::train_tick::{ends, set_mut, velocity};
use crate::entity::bounds::world_frame;
use crate::entity::{NetId, NetIndex};
use crate::math::{mathf, unity as u};

fn forward(world: &World, e: Entity) -> Vec3 {
    u::rotate(world_frame(world, e).1, v3(0.0, 0.0, 1.0))
}

/// `IsCoupledBackwards() ? -transform.forward : transform.forward`
fn train_forward(world: &World, e: Entity) -> Vec3 {
    let f = forward(world, e);
    if car(world, e).is_some_and(|c| c.backwards) { f * -1.0 } else { f }
}

fn end_state(s: &mut Set, front: bool) -> &mut EndState {
    if front { &mut s.front } else { &mut s.rear }
}

fn body_mass(world: &World, e: Entity) -> f32 {
    #[cfg(feature = "physx")]
    if let Some(en) = world.get::<super::Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::ModularCar) {
        return en.0.car.body.physx_mass();
    }
    let body = crate::vehicle::prefab(world, e).and_then(|i| i.components.rigidbodies.iter().find(|b| b.path.is_empty()));
    body.and_then(|b| b.mass).unwrap_or(0.0)
}

/// port: CompleteTrain.ApplyCollisionsToTrackSpeed — `None`: the train is gone.
#[crate::probe::port(ent = None)]
pub(super) fn apply_collisions_to_track_speed(world: &mut World, e: Entity, ends: [(Entity, bool); 2], track_speed: f32, total_mass: f32, delta_time: f32) -> Option<f32> {
    let mut speed = track_speed;
    let now = crate::determinism::start::time(world);
    for at_front in [true, false] {
        let (owner, trigger) = ends[usize::from(!at_front)];
        let set = set_mut(world, e)?;
        let (mut ours, theirs, since) = (end_state(set, at_front).clone(), end_state(set, !at_front).state, now - set.changed_at);
        let track = &car(world, owner)?.track;
        let end = CollisionEnd {
            our_car: owner.to_bits(),
            forward: arr(train_forward(world, owner)),
            at_our_front: at_front,
            at_end_of_line: if at_front { track.front_at_end } else { track.rear_at_end },
            our_total_mass: total_mass,
            other_end_state: theirs,
            time_since_last_change: since,
        };
        let at = world_frame(world, owner);
        let mut env = Hits { world, e, owner, trigger, at };
        speed = apply_collisions(&mut env, speed, end, &mut ours, owner.to_bits(), delta_time);
        *end_state(set_mut(world, e)?, at_front) = ours;
    }
    let held: Vec<u64> = ends.iter().filter_map(|&(c, front)| Some(car(world, c)?.contents[usize::from(!front)].bodies.clone())).flatten().collect();
    let set = set_mut(world, e)?;
    if let Some(i) = set.body_speeds.iter().position(|(b, _)| !held.contains(b)) {
        set.body_speeds.remove(i);
    }
    Some(speed)
}

struct Hits<'w> {
    world: &'w mut World,
    /// A car of the train.
    e: Entity,
    /// `trigger.owner`, whether it is that car's front trigger, and the car's pose (it may die of the hit).
    owner: Entity,
    trigger: bool,
    at: (Vec3, rsf_physics::Quat),
}

impl Hits<'_> {
    fn contents(&self) -> Contents {
        car(self.world, self.owner).map(|c| c.contents[usize::from(!self.trigger)].clone()).unwrap_or_default()
    }
}

fn alive(world: &World, id: u64) -> bool {
    id == 0 || world.resource::<NetIndex>().0.contains_key(&NetId(id))
}

impl ApplyCollisionsEnv for Hits<'_> {
    fn game_object_alive(&mut self, id: u64) -> bool {
        alive(self.world, id)
    }

    fn has_any_static_contents(&mut self, _: bool) -> bool {
        !self.contents().statics.is_empty()
    }

    fn static_contents(&mut self, _: bool) -> Vec<u64> {
        self.contents().statics
    }

    fn train_contents(&mut self, _: bool) -> Vec<TriggerTrain> {
        let w = &*self.world;
        let trains = self.contents().trains.into_iter().filter(|&t| car(w, t).is_some());
        trains.map(|t| TriggerTrain { id: t.to_bits(), forward: arr(forward(w, t)), prev_track_speed: prev_track_speed(w, t), mass: car(w, t).map_or(0.0, |c| c.mass) }).collect()
    }

    fn other_rigidbody_contents(&mut self, _: bool) -> Vec<TriggerBody> {
        let w = &*self.world;
        let index = &w.resource::<NetIndex>().0;
        let bodies = self.contents().bodies.into_iter().filter_map(|id| Some((id, *index.get(&NetId(id))?)));
        bodies.map(|(id, b)| TriggerBody { id, linear_velocity: arr(crate::vehicle::base_vehicle::local_velocity_server(w, b)), mass: body_mass(w, b) }).collect()
    }

    fn handle_train_collision(&mut self, track_speed: f32, end: CollisionEnd, other: u64, dt: f32, ours: &mut EndState) -> f32 {
        train_collision(self.world, (self.e, self.at.0), track_speed, end, Entity::from_bits(other), dt, ours)
    }

    fn handle_rigidbody_collision(&mut self, track_speed: f32, body: u64, hit: BodyHit) -> f32 {
        let Some(set) = set_mut(self.world, self.e) else { return track_speed };
        let at = set.body_speeds.iter().position(|b| b.0 == body);
        let mut prev = at.map(|i| set.body_speeds[i].1);
        let speed = handle_rigidbody_collision(track_speed, hit, Some(&mut prev));
        match (at, prev) {
            (Some(i), Some(v)) => set.body_speeds[i].1 = v,
            (None, Some(v)) => set.body_speeds.push((body, v)),
            _ => {}
        }
        speed
    }

    fn apply_collision_damage(&mut self, _: u64, force: f32) -> f32 {
        apply_collision_damage(self.world, self.owner, force)
    }

    fn show_collision_fx_at_colliders(&mut self, _: u64, _: bool) {
        // later colliders of the pass fall under `nextCollisionFXTime`; TODO(exact): a static collider's bounds
        let Some(b) = self.contents().first else { return };
        let to = self.at.0;
        let contact = v3(mathf::clamp(to.x, b.min.x, b.max.x), mathf::clamp(to.y, b.min.y, b.max.y), mathf::clamp(to.z, b.min.z, b.max.z));
        try_show_collision_fx(self.world, self.owner, self.at, contact);
    }
}

pub(super) fn hit_fields(world: &World, e: Entity) -> Option<crate::truth::train_hits::CarHit> {
    crate::vehicle::prefab(world, e)?.fields.vehicle.as_ref()?.train_hit.clone()
}

/// port: TrainCar.ApplyCollisionDamage
#[crate::probe::hit]
fn apply_collision_damage(world: &mut World, e: Entity, force_magnitude: f32) -> f32 {
    let Some(f) = hit_fields(world, e) else { return 0.0 };
    let amount = if force_magnitude > f.derail_force { f32::MAX } else { mathf::pow(force_magnitude, 1.3) / f.damage_divide };
    crate::combat::hurt_call::hurt_amount(world, e, amount, crate::combat::damage::COLLISION, Some(e), false);
    amount
}

/// port: BaseVehicle.TryShowCollisionFX(Vector3,GameObjectRef)
#[crate::probe::hit]
fn try_show_collision_fx(world: &mut World, e: Entity, (pos, rot): (Vec3, rsf_physics::Quat), contact: Vec3) {
    let now = crate::determinism::start::time(world);
    let Some(effect) = hit_fields(world, e).map(|f| f.effect) else { return };
    // a car the hit destroyed shows its last effect too
    if let Some(c) = car_mut(world, e) {
        if now < c.next_fx {
            return;
        }
        c.next_fx = now + 0.25;
    }
    crate::combat::effects::run_at(world, &effect, contact + (pos - contact) * 0.25, u::rotate(rot, v3(0.0, 1.0, 0.0)), 0);
}

/// port: CompleteTrain.HandleTrainCollision — `e` a car of ours, `at` our end car's position.
#[crate::probe::port(ent = None)]
pub(super) fn train_collision(world: &World, (e, at): (Entity, Vec3), mut speed: f32, end: CollisionEnd, theirs: Entity, dt: f32, ours: &mut EndState) -> f32 {
    let (front, fwd) = (end.at_our_front, vec3(end.forward));
    let push = if front { fwd } else { fwd * -1.0 };
    let angle = u::angle_v(push, forward(world, theirs));
    let dot = u::dot_v(push, u::normalized_v(world_frame(world, theirs).0 - at));
    if (angle > 40.0 && angle < 140.0) || dot.abs() < 0.95 {
        return if front { -0.5 } else { 0.5 };
    }
    let our_mass = set_of(world, e).map_or(0.0, |s| s.mass);
    let own = Own { e, state: ours.state };
    let pushed = total_pushing_mass(world, own, e, push, fwd, &mut Vec::new());
    speed = if pushed < 0.0 {
        handle_static_collisions(&mut |o| alive(world, o), true, front, speed, ours, None)
    } else {
        let hit = BodyHit { at_our_front: front, forward: end.forward, our_total_mass: our_mass, velocity: arr(velocity(world, theirs)), mass: pushed, dt };
        handle_rigidbody_collision(speed, hit, None)
    };
    let (mut force, next_speed) = total_pushing_forces(world, e, push, fwd, &mut Vec::new());
    if !front {
        force *= -1.0;
    }
    if if front { force <= 0.0 } else { force >= 0.0 } {
        let (max, min) = ((speed + 2.0).max(next_speed + 2.0), (speed - 2.0).min(next_speed - 2.0));
        speed = (f64::from(speed) + f64::from(force) / f64::from(our_mass) * f64::from(dt)) as f32;
        speed = mathf::clamp(speed, min, max);
    }
    speed
}

/// The colliding end's `StaticCollisionState` as `ApplyCollisions` has it by now (`ref`).
#[derive(Clone, Copy)]
pub(super) struct Own {
    pub e: Entity,
    pub state: StaticCollision,
}

/// The cars at the end of `e`'s train that faces `push`: `None` for a train already asked.
fn pushed_end(world: &World, e: Entity, push: Vec3, fwd: Vec3, prev: &mut Vec<u64>) -> Option<(bool, Contents)> {
    let id = car(world, e)?.set;
    if prev.contains(&id) {
        return None;
    }
    prev.push(id);
    let front = u::dot_v(fwd, push) >= 0.0;
    let (c, trigger) = ends(world, &set_of(world, e)?.cars)[usize::from(!front)];
    let mut held = car(world, c)?.contents[usize::from(!trigger)].clone();
    held.trains.retain(|&t| car(world, t).is_some_and(|c| c.set != id));
    Some((front, held))
}

/// port: CompleteTrain.GetTotalPushingMass
#[crate::probe::port(ent = None)]
pub(super) fn total_pushing_mass(world: &World, own: Own, e: Entity, push_direction: Vec3, our_forward: Vec3, prev: &mut Vec<u64>) -> f32 {
    let first = prev.is_empty();
    let (Some((front, held)), Some(set)) = (pushed_end(world, e, push_direction, our_forward, prev), set_of(world, e)) else { return 0.0 };
    let mut mass = if first { 0.0 } else { set.mass };
    let state = if e == own.e { own.state } else if front { set.front.state } else { set.rear.state };
    if state != StaticCollision::Free {
        return -1.0;
    }
    for t in held.trains {
        let m = total_pushing_mass(world, own, t, push_direction, train_forward(world, t), prev);
        if m < 0.0 {
            return -1.0;
        }
        mass += m;
    }
    let index = &world.resource::<NetIndex>().0;
    held.bodies.iter().filter_map(|b| index.get(&NetId(*b))).fold(mass, |m, &b| m + body_mass(world, b))
}

/// port: CompleteTrain.GetTotalPushingForces — the force and `nextTrainTrackSpeed`.
#[crate::probe::port(ent = None)]
pub(super) fn total_pushing_forces(world: &World, e: Entity, push_direction: Vec3, our_forward: Vec3, prev: &mut Vec<u64>) -> (f32, f32) {
    let first = prev.is_empty();
    let (Some((front, held)), Some(set)) = (pushed_end(world, e, push_direction, our_forward, prev), set_of(world, e)) else { return (0.0, 0.0) };
    let mut force = if first { 0.0 } else { set.forces };
    if !front {
        force *= -1.0;
    }
    let mut next = 0.0;
    for t in held.trains {
        force += total_pushing_forces(world, t, push_direction, train_forward(world, t), prev).0;
        if next == 0.0 {
            next = set_of(world, t).map_or(0.0, |s| s.track_speed);
        }
    }
    (force, next)
}
