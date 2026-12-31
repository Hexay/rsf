//! `CompleteTrain` leftovers: totals, unloader line-up and `ApplyCollisions` (split from
//! train_port for size); the unloader line-up is unwired. Float expressions evaluate in double and round
//! at the store (Mono).

use rsf_unity::arr::{dot, magnitude, scale, sub};
use rsf_unity::mathf::clamp;

use crate::complete_train::CompleteTrain;
use crate::math::V3;
use crate::train_collide::{EndState, StaticCollision, handle_static_collisions};
use crate::train_port::RESERVED4;

impl CompleteTrain {
    /// port: CompleteTrain.get_TotalForces
    pub fn get_total_forces(&self) -> f32 {
        self.total_forces
    }

    /// port: CompleteTrain.set_TotalForces
    pub fn set_total_forces(&mut self, v: f32) {
        self.total_forces = v;
    }

    /// port: CompleteTrain.get_TotalMass
    pub fn get_total_mass(&self) -> f32 {
        self.total_mass
    }

    /// port: CompleteTrain.set_TotalMass
    pub fn set_total_mass(&mut self, v: f32) {
        self.total_mass = v;
    }

    /// port: CompleteTrain.get_LinedUpToUnload
    pub fn get_lined_up_to_unload(&self) -> i32 {
        self.lined_up
    }
}

pub trait UnloaderEnv {
    /// `CoalingTower.IsUnderAnUnloader(car, out isLinedUp, out unloaderPos)`: `Some((isLinedUp, pos))`.
    fn under_an_unloader(&mut self, car: u64) -> Option<(bool, V3)>;
    /// `StartSetFlags(SendNetworkUpdate).Set(flag, on)` on `car`.
    fn set_flag(&mut self, car: u64, flag: i32, on: bool);
}

/// port: CompleteTrain.CheckLinedUpToUnload — `(index, unloaderPos)`; -1 and zero when none.
pub fn check_lined_up_to_unload(env: &mut dyn UnloaderEnv, disposed: bool, cars: &[u64]) -> (i32, V3) {
    if disposed {
        return (-1, [0.0; 3]);
    }
    for (i, car) in cars.iter().enumerate() {
        if let Some((lined_up, pos)) = env.under_an_unloader(*car) {
            env.set_flag(*car, RESERVED4, lined_up);
            if lined_up {
                return (i as i32, pos);
            }
        }
    }
    (-1, [0.0; 3])
}

/// A train car in a collision trigger: `transform.forward`, `GetPrevTrackSpeed()`, `rigidBody.mass`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TriggerTrain {
    pub id: u64,
    pub forward: V3,
    pub prev_track_speed: f32,
    pub mass: f32,
}

/// A non-train body in a collision trigger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TriggerBody {
    pub id: u64,
    pub linear_velocity: V3,
    pub mass: f32,
}

/// `HandleRigidbodyCollision`'s arguments: who runs into what.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyHit {
    pub at_our_front: bool,
    pub forward: V3,
    pub our_total_mass: f32,
    pub velocity: V3,
    pub mass: f32,
    pub dt: f32,
}

/// port: CompleteTrain.HandleRigidbodyCollision — `prev`: with `calcSecondaryForces`, the body's `prevTrackSpeeds` entry.
pub fn handle_rigidbody_collision(track_speed: f32, h: BodyHit, prev: Option<&mut Option<f32>>) -> f32 {
    let d = |f: f32| f64::from(f);
    if h.mass < 500.0 {
        return track_speed;
    }
    let num = dot(h.forward, h.velocity);
    let num2 = track_speed - num;
    if if h.at_our_front { num2 <= 0.0 } else { num2 >= 0.0 } {
        return track_speed;
    }
    let mut num3 = (d(num2) / d(h.dt) * d(h.mass) * 0.75) as f32;
    if let Some(prev) = prev {
        if let Some(was) = prev {
            let num4 = (d(num2) / d(h.dt) * d(h.our_total_mass) * 0.75 / d(h.mass) * d(h.dt)) as f32;
            let num5 = *was - num;
            num3 -= clamp(((d(num5) - d(num4)) * d(h.our_total_mass)) as f32, 0.0, 1_000_000.0);
            *was = num;
        } else if num != 0.0 {
            *prev = Some(num);
        }
    }
    let value = (d(num3) / d(h.our_total_mass) * d(h.dt)) as f32;
    let most = d((num - track_speed).abs());
    track_speed - clamp(value, (0.0 - most - 0.5) as f32, (most + 0.5) as f32)
}

pub trait ApplyCollisionsEnv {
    /// A static content `GameObject` that Unity still considers alive (`!= null`).
    fn game_object_alive(&mut self, id: u64) -> bool;
    /// `trigger.HasAnyStaticContents`
    fn has_any_static_contents(&mut self, front: bool) -> bool;
    fn static_contents(&mut self, front: bool) -> Vec<u64>;
    fn train_contents(&mut self, front: bool) -> Vec<TriggerTrain>;
    fn other_rigidbody_contents(&mut self, front: bool) -> Vec<TriggerBody>;
    /// `CompleteTrain.HandleTrainCollision(atOurFront, forward, trackSpeed, ourCar.transform, other, dt, ref ours)`
    fn handle_train_collision(&mut self, track_speed: f32, e: CollisionEnd, other: u64, dt: f32, ours: &mut EndState) -> f32;
    /// `CompleteTrain.HandleRigidbodyCollision(…, calcSecondaryForces: true)`
    fn handle_rigidbody_collision(&mut self, track_speed: f32, body: u64, hit: BodyHit) -> f32;
    /// `trigger.owner.ApplyCollisionDamage(force)`
    fn apply_collision_damage(&mut self, owner: u64, force: f32) -> f32;
    /// Each of `trigger.colliderContents`: `ClosestPointOnBounds(owner.position)`, then
    /// `owner.TryShowCollisionFX(point, owner.collisionEffect)`.
    fn show_collision_fx_at_colliders(&mut self, owner: u64, front: bool);
}

/// `ApplyCollisions`'s inputs for one end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionEnd {
    pub our_car: u64,
    pub forward: V3,
    pub at_our_front: bool,
    /// `ourTrainCar.FrontAtEndOfLine` / `RearAtEndOfLine` for this end.
    pub at_end_of_line: bool,
    pub our_total_mass: f32,
    pub other_end_state: StaticCollision,
    /// `(float)timeSinceLastChange`
    pub time_since_last_change: f32,
}

/// port: CompleteTrain.ApplyCollisions — `ours` is `wasStaticColliding`; `trigger_owner` its trigger's owner.
pub fn apply_collisions(env: &mut dyn ApplyCollisionsEnv, mut track_speed: f32, e: CollisionEnd, ours: &mut EndState, trigger_owner: u64, dt: f32) -> f32 {
    let vector = scale(e.forward, track_speed);
    let mut flag = env.has_any_static_contents(e.at_our_front);
    if e.at_end_of_line {
        flag = true;
    }
    let mut num = if flag { (magnitude(vector) as f64 * clamp(e.our_total_mass, 1.0, 13000.0) as f64) as f32 } else { 0.0 };
    let statics = env.static_contents(e.at_our_front);
    track_speed = handle_static_collisions(&mut |o| env.game_object_alive(o), flag, e.at_our_front, track_speed, ours, Some(&statics));
    if !flag && e.other_end_state == StaticCollision::Free {
        for t in env.train_contents(e.at_our_front) {
            let vector2 = scale(t.forward, t.prev_track_speed);
            track_speed = env.handle_train_collision(track_speed, e, t.id, dt, ours);
            num = (num as f64 + magnitude(sub(vector2, vector)) as f64 * clamp(t.mass, 1.0, 13000.0) as f64) as f32;
        }
        for b in env.other_rigidbody_contents(e.at_our_front) {
            let hit = BodyHit { at_our_front: e.at_our_front, forward: e.forward, our_total_mass: e.our_total_mass, velocity: b.linear_velocity, mass: b.mass, dt };
            track_speed = env.handle_rigidbody_collision(track_speed, b.id, hit);
            num = (num as f64 + magnitude(sub(b.linear_velocity, vector)) as f64 * clamp(b.mass, 1.0, 13000.0) as f64) as f32;
        }
    }
    if num >= 70000.0 && e.time_since_last_change > 1.0 && env.apply_collision_damage(trigger_owner, num) > 5.0 {
        env.show_collision_fx_at_colliders(trigger_owner, e.at_our_front);
    }
    track_speed
}
