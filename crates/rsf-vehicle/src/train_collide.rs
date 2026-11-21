//! `CompleteTrain`'s collision pass over its two end triggers and its engine/sleep queries.

use crate::entity::EntityEnv;
use crate::math::V3;
use crate::train_set::TrainSet;

/// `CompleteTrain.StaticCollisionState`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StaticCollision {
    #[default]
    Free,
    StaticColliding,
    StayingStill,
}

/// One end's static-collision memory (`staticCollidingAt*`, `monitoredStaticContent*`: object ids).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EndState {
    pub state: StaticCollision,
    pub monitored: Vec<u64>,
}

pub trait TrainCollideEnv: EntityEnv {
    /// `trainCar.CarType == Engine && trainCar.IsOn()`
    fn car_is_running_engine(&mut self, car: u64) -> bool;
    /// A static content `GameObject` that Unity still considers alive (`!= null`).
    fn game_object_alive(&mut self, id: u64) -> bool;
    /// `frontCollisionTrigger.owner` / `rearCollisionTrigger.owner`
    fn trigger_owner(&mut self, front: bool) -> u64;
    /// `owner.IsCoupledBackwards()`
    fn car_is_coupled_backwards(&mut self, car: u64) -> bool;
    /// `CompleteTrain.ApplyCollisions(trackSpeed, owner, forward, atOurFront, trigger, totalMass, ref ours, theirs, dt)`.
    fn apply_collisions(&mut self, track_speed: f32, owner: u64, forward: V3, front: bool, total_mass: f32, dt: f32) -> f32;
    /// `frontCollisionTrigger.HasAnyContents` / `rearCollisionTrigger.HasAnyContents`
    fn trigger_has_any_contents(&mut self, front: bool) -> bool;
    /// `CompleteTrain.disposed`
    fn train_disposed(&mut self) -> bool;
    /// The first `prevTrackSpeeds` body that is gone or in neither trigger's `otherRigidbodyContents`, removed.
    fn drop_stale_prev_track_speed(&mut self);
}

/// port: CompleteTrain.HandleStaticCollisions(Boolean,Boolean,Single,StaticCollisionState&,TriggerTrainCollisions)
/// — `trigger_contents` is the trigger's `staticContents` (`None`: no trigger).
pub fn handle_static_collisions(env: &mut dyn TrainCollideEnv, colliding: bool, front: bool, mut track_speed: f32, end: &mut EndState, trigger_contents: Option<&[u64]>) -> f32 {
    let num = if front { -5.0 } else { 5.0 };
    if colliding && (if front { track_speed > num } else { track_speed < num }) {
        track_speed = num;
        end.state = StaticCollision::StaticColliding;
        end.monitored.clear();
        for &c in trigger_contents.unwrap_or_default() {
            if !end.monitored.contains(&c) {
                end.monitored.push(c);
            }
        }
    } else if end.state == StaticCollision::StaticColliding {
        track_speed = 0.0;
        end.state = StaticCollision::StayingStill;
    } else if end.state == StaticCollision::StayingStill {
        let mut flag = if front { track_speed > 0.01 } else { track_speed < -0.01 };
        let flag2 = !flag && if front { track_speed < -0.01 } else { track_speed > 0.01 };
        if flag && !end.monitored.is_empty() && !end.monitored.iter().any(|&o| env.game_object_alive(o)) {
            flag = false;
        }
        if flag {
            track_speed = 0.0;
        } else if flag2 {
            end.state = StaticCollision::Free;
        }
    } else {
        end.monitored.clear();
    }
    track_speed
}

/// port: CompleteTrain.ApplyCollisionsToTrackSpeed(Single,Single,Single)
pub fn apply_collisions_to_track_speed(env: &mut dyn TrainCollideEnv, mut track_speed: f32, total_mass: f32, dt: f32) -> f32 {
    for front in [true, false] {
        let owner = env.trigger_owner(front);
        let f = env.forward(owner);
        let forward = if env.car_is_coupled_backwards(owner) { [-f[0], -f[1], -f[2]] } else { f };
        track_speed = env.apply_collisions(track_speed, owner, forward, front, total_mass, dt);
        if env.train_disposed() {
            return track_speed;
        }
    }
    env.drop_stale_prev_track_speed();
    track_speed
}

/// port: CompleteTrain.HasAnyCollisions()
pub fn has_any_collisions(env: &mut dyn TrainCollideEnv) -> bool {
    env.trigger_has_any_contents(true) || env.trigger_has_any_contents(false)
}

/// port: CompleteTrain.HasAnyEnginesOn()
pub fn has_any_engines_on(env: &mut dyn TrainCollideEnv, t: &TrainSet) -> bool {
    !t.disposed && t.train_cars.iter().any(|&c| env.car_is_running_engine(c))
}

/// port: CompleteTrain.IsAllAsleep()
pub fn is_all_asleep(env: &mut dyn TrainCollideEnv, t: &TrainSet) -> bool {
    t.disposed || t.train_cars.iter().all(|&c| env.body_is_sleeping(c))
}

/// port: CompleteTrain.get_IsCinematicActive()
pub fn is_cinematic_active(braking: bool, driving: bool) -> bool {
    braking || driving
}

/// port: CompleteTrain.get_IsLinedUpToUnload()
pub fn is_lined_up_to_unload(lined_up_to_unload: i32) -> bool {
    lined_up_to_unload >= 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cinematic_and_lined_up() {
        assert!(is_cinematic_active(false, true));
        assert!(!is_lined_up_to_unload(-1));
    }
}
