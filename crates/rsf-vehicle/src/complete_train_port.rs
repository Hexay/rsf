//! `CompleteTrain` leftovers: totals, unloader line-up and `ApplyCollisions` (split from
//! train_port for size). Breadth pass: unwired. Float expressions evaluate in double and round
//! at the store (Mono).

use rsf_unity::arr::{magnitude, scale, sub};
use rsf_unity::mathf::clamp;

use crate::complete_train::CompleteTrain;
use crate::math::V3;
use crate::train_collide::{EndState, StaticCollision, TrainCollideEnv, handle_static_collisions};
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

#[allow(clippy::too_many_arguments)]
pub trait ApplyCollisionsEnv: TrainCollideEnv {
    /// `trigger.HasAnyStaticContents`
    fn has_any_static_contents(&mut self, front: bool) -> bool;
    fn static_contents(&mut self, front: bool) -> Vec<u64>;
    fn train_contents(&mut self, front: bool) -> Vec<TriggerTrain>;
    fn other_rigidbody_contents(&mut self, front: bool) -> Vec<TriggerBody>;
    /// `CompleteTrain.HandleTrainCollision(atOurFront, forward, trackSpeed, ourCar.transform, other, dt, ref ours)`
    fn handle_train_collision(&mut self, front: bool, forward: V3, track_speed: f32, our_car: u64, other: u64, dt: f32, ours: &mut StaticCollision) -> f32;
    /// `CompleteTrain.HandleRigidbodyCollision(atOurFront, trackSpeed, forward, ourMass, body, v, mass, dt, true)`
    fn handle_rigidbody_collision(&mut self, front: bool, track_speed: f32, forward: V3, our_total_mass: f32, body: u64, velocity: V3, mass: f32, dt: f32) -> f32;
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
            track_speed = env.handle_train_collision(e.at_our_front, e.forward, track_speed, e.our_car, t.id, dt, &mut ours.state);
            num = (num as f64 + magnitude(sub(vector2, vector)) as f64 * clamp(t.mass, 1.0, 13000.0) as f64) as f32;
        }
        for b in env.other_rigidbody_contents(e.at_our_front) {
            track_speed = env.handle_rigidbody_collision(e.at_our_front, track_speed, e.forward, e.our_total_mass, b.id, b.linear_velocity, b.mass, dt);
            num = (num as f64 + magnitude(sub(b.linear_velocity, vector)) as f64 * clamp(b.mass, 1.0, 13000.0) as f64) as f32;
        }
    }
    if num >= 70000.0 && e.time_since_last_change > 1.0 && env.apply_collision_damage(trigger_owner, num) > 5.0 {
        env.show_collision_fx_at_colliders(trigger_owner, e.at_our_front);
    }
    track_speed
}
