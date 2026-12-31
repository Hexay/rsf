//! `HittableByTrains`: a barricade a slow train leans on until it breaks and a fast one runs through.
//! TODO(exact): `vehicle.cinematictrains`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::train_move::end_boxes;
use super::train_sets::{car, set_of, track_speed};
use super::train_tick::set_mut;
use crate::base::flags::{self, ON};
use crate::combat::damage::COLLISION;
use crate::combat::hurt_call::hurt_amount;
use crate::combat::state::is_dead;
use crate::entity::bounds::world_frame;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep as timer;
use crate::math::{mathf, unity as u};
use crate::truth::train_hits::Hittable;
use crate::truth::trains::TrainTracks;

pub const DESTROY_THIS_BARRIER: &str = "HittableByTrains.DestroyThisBarrier";
pub const PUSH_FORCE_TICK: &str = "HittableByTrains.PushForceTick";
const REPEAT: f32 = 0.25;
const RANDOM: f32 = 0.025;

pub fn fields(world: &World, e: Entity) -> Option<Hittable> {
    let prefab = world.get::<crate::entity::Networkable>(e)?.prefab_id;
    world.get_resource::<TrainTracks>()?.hittable.get(&prefab).cloned()
}

/// `hitTrain` and whether `hitTrainTrigger` is its front one.
fn hit_train(world: &mut World) -> &mut std::collections::HashMap<Entity, (Entity, bool)> {
    &mut world.resource_mut::<TrainTracks>().into_inner().live.hit_by
}

/// port: HittableByTrains.CustomCollision — false: the train stops at it.
#[crate::probe::hit(vector = super::train_invoke::custom_collision)]
pub fn custom_collision(world: &mut World, e: Entity, train: Entity, front: bool) -> bool {
    let Some(f) = fields(world, e) else { return false };
    let speed = track_speed(world, train).abs();
    hit_train(world).insert(e, (train, front));
    if speed < f.min_vel_to_destroy {
        timer::invoke_randomized(world, e, Invoke::PushForceTick, 0.0, REPEAT, RANDOM);
        return false;
    }
    timer::invoke(world, e, Invoke::DestroyThisBarrier, 0.0);
    true
}

/// port: HittableByTrains.DestroyThisBarrier
#[crate::probe::hit]
pub fn destroy_this_barrier(world: &mut World, e: Entity) {
    if world.get_entity(e).is_err() || is_dead(world, e) {
        return;
    }
    let train = hit_train(world).remove(&e).map(|h| h.0).filter(|&t| car(world, t).is_some());
    if let (Some(t), Some(f)) = (train, fields(world, e)) {
        reduce_speed_by(world, t, f.vel_reduction);
        let amount = track_speed(world, t).abs() * f.damage_per_mps;
        hurt_amount(world, t, amount, COLLISION, Some(e), false);
    }
    crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
}

/// port: CompleteTrain.ReduceSpeedBy
#[crate::probe::port(ent = None)]
pub(super) fn reduce_speed_by(world: &mut World, train: Entity, vel_change: f32) {
    let Some(s) = set_mut(world, train) else { return };
    s.prev_track_speed = s.track_speed;
    if s.track_speed > 0.0 {
        s.track_speed = (s.track_speed - vel_change).max(0.0);
    } else if s.track_speed < 0.0 {
        s.track_speed = (s.track_speed + vel_change).min(0.0);
    }
}

/// port: HittableByTrains.PushForceTick
#[crate::probe::hit]
pub fn push_force_tick(world: &mut World, e: Entity) {
    let hit = hit_train(world).get(&e).copied().filter(|&(t, _)| car(world, t).is_some() && !is_dead(world, t) && flags::has(world, t, ON));
    let (Some((train, front)), Some(f), false) = (hit, fields(world, e), is_dead(world, e)) else { return stop(world, e) };
    if !touches(world, e, train, front) {
        return stop(world, e);
    }
    let forces = set_of(world, train).map_or(0.0, |s| s.forces);
    let push = (if front { forces } else { -forces }).max(0.0);
    hurt_amount(world, e, push * f.barricade_multiplier, crate::combat::damage::GENERIC, Some(train), true);
    if world.get_entity(e).is_err() || is_dead(world, e) {
        // port: CompleteTrain.FreeStaticCollision
        if let Some(s) = set_mut(world, train) {
            (s.front.state, s.rear.state) = Default::default();
        }
    }
    if world.get_entity(e).is_ok() {
        timer::rearm_randomized(world, e, Invoke::PushForceTick, REPEAT, (PUSH_FORCE_TICK, RANDOM));
    }
}

fn stop(world: &mut World, e: Entity) {
    hit_train(world).remove(&e);
    timer::cancel(world, e, Invoke::PushForceTick);
}

fn clamp3(p: Vec3, min: Vec3, max: Vec3) -> Vec3 {
    v3(mathf::clamp(p.x, min.x, max.x), mathf::clamp(p.y, min.y, max.y), mathf::clamp(p.z, min.z, max.z))
}

/// The train's end is still at it. The first test holds the trigger's world bounds against the entity's *local* ones, as vanilla's.
fn touches(world: &World, e: Entity, train: Entity, front: bool) -> bool {
    let bounds = |x: Entity| crate::vehicle::prefab(world, x).and_then(|i| i.bounds);
    let (Some(ours), Some(theirs)) = (bounds(e), bounds(train)) else { return false };
    let (min, max) = (ours.center - ours.extents, ours.center + ours.extents);
    let near = |c: f32, r: f32, lo: f32, hi: f32| c - r <= hi && c + r >= lo;
    let hit = end_boxes(world, train, front).any(|b| {
        let axis = |a: Vec3| u::rotate(b.rotation, a);
        let (x, y, z) = (axis(v3(b.half.x, 0.0, 0.0)), axis(v3(0.0, b.half.y, 0.0)), axis(v3(0.0, 0.0, b.half.z)));
        near(b.center.x, x.x.abs() + y.x.abs() + z.x.abs(), min.x, max.x)
            && near(b.center.y, x.y.abs() + y.y.abs() + z.y.abs(), min.y, max.y)
            && near(b.center.z, x.z.abs() + y.z.abs() + z.z.abs(), min.z, max.z)
    });
    if hit {
        return true;
    }
    let (pos, rot) = world_frame(world, train);
    let half = v3(0.0, 0.0, theirs.extents.z);
    let end = pos + u::rotate(rot, if front { theirs.center + half } else { theirs.center - half });
    let at = world_frame(world, e).0;
    u::sqr_magnitude(at + clamp3(end - at, min, max) - end) < 2.0
}
