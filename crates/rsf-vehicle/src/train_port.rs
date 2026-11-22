//! `TrainCar` / `TrainEngine` / `TrainCouplingController` / `TrainSignal` / `TrainTrackSpline` /
//! `CompleteTrain` leftovers. Breadth pass: unwired. Float expressions evaluate in double and round
//! at the store (Mono).

use rsf_unity::arr::{magnitude, scale, sub};
use rsf_unity::mathf::clamp;

use crate::complete_train::CompleteTrain;
use crate::math::V3;
use crate::train_collide::{EndState, StaticCollision, TrainCollideEnv, handle_static_collisions};

const RESERVED2: i32 = 0x100;
const RESERVED3: i32 = 0x200;
const RESERVED4: i32 = 0x400;
const RESERVED5: i32 = 0x800;
const RESERVED10: i32 = 0x4_0000;

/// port: TrainEngine.get_LightsAreOn
pub fn engine_lights_are_on(flags: i32) -> bool {
    flags & RESERVED5 != 0
}

/// port: TrainEngine.get_EngineIsSlowed
pub fn engine_is_slowed(flags: i32) -> bool {
    flags & RESERVED10 != 0
}

/// port: TrainCouplingController.get_IsFrontCoupled — `owner_flags`: the car's.
pub fn is_front_coupled(owner_flags: i32) -> bool {
    owner_flags & RESERVED2 != 0
}

/// port: TrainCouplingController.get_IsRearCoupled
pub fn is_rear_coupled(owner_flags: i32) -> bool {
    owner_flags & RESERVED3 != 0
}

/// `TrainCar`'s end-of-line state and collision triggers (`frontCollisionTrigger` …: trigger ids).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CarEnds {
    pub front_at_end_of_line: bool,
    pub rear_at_end_of_line: bool,
    pub front_collision_trigger: u64,
    pub rear_collision_trigger: u64,
}

impl CarEnds {
    /// port: TrainCar.get_FrontAtEndOfLine
    pub fn front_at_end_of_line(&self) -> bool {
        self.front_at_end_of_line
    }

    /// port: TrainCar.get_RearAtEndOfLine
    pub fn rear_at_end_of_line(&self) -> bool {
        self.rear_at_end_of_line
    }

    /// port: TrainCar.get_FrontCollisionTrigger
    pub fn front_collision_trigger(&self) -> u64 {
        self.front_collision_trigger
    }

    /// port: TrainCar.get_RearCollisionTrigger
    pub fn rear_collision_trigger(&self) -> u64 {
        self.rear_collision_trigger
    }
}

/// Which hurt triggers `TrainCar.VehicleFixedUpdate` leaves active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HurtTriggers {
    pub front: bool,
    pub rear: bool,
    /// Every `hurtOrRepelTriggersInternal` object.
    pub internal: bool,
}

/// port: TrainCar.VehicleFixedUpdate — after `base.VehicleFixedUpdate()`; with a complete train,
/// `update_tick` (`CompleteTrain.UpdateTick(fixedDeltaTime)`) then `track_speed` (`GetTrackSpeed()`).
pub fn car_vehicle_fixed_update(
    base: &mut dyn FnMut(),
    has_complete_train: bool,
    update_tick: &mut dyn FnMut(),
    track_speed: &mut dyn FnMut() -> f32,
    flags: i32,
    hurt_trigger_min_speed: f32,
) -> Option<HurtTriggers> {
    base();
    if !has_complete_train {
        return None;
    }
    update_tick();
    let s = track_speed();
    Some(HurtTriggers {
        front: !is_front_coupled(flags) && s > hurt_trigger_min_speed,
        rear: !is_rear_coupled(flags) && (s as f64) < 0.0 - hurt_trigger_min_speed as f64,
        internal: s.abs() > hurt_trigger_min_speed,
    })
}

/// port: TrainCar.OnChildAdded — `true`: `itemStorageInstance.Set(child)` (after `base.OnChildAdded`).
pub fn car_on_child_added(item_storage_prefab_id: Option<u32>, child_prefab_id: u32) -> bool {
    item_storage_prefab_id == Some(child_prefab_id)
}

/// port: TrainCar.InitShared — `base.InitShared()`, then `coupling = new TrainCouplingController(this)`.
pub fn car_init_shared(base: &mut dyn FnMut(), new_coupling: &mut dyn FnMut()) {
    base();
    new_coupling();
}

/// What `TrainEngine.OnChildAdded` does after `base.OnChildAdded(child)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EngineChildAdded {
    /// `GetFuelSystem().CheckNewChild(child)`
    pub check_fuel_child: bool,
    /// `child.EnableSaving(false)` + `InvalidateNetworkCache()`
    pub disable_child_saving: bool,
}

/// port: TrainEngine.OnChildAdded
pub fn engine_on_child_added(is_spawned: bool, enable_saving: bool, child_is_storage: bool) -> EngineChildAdded {
    EngineChildAdded { check_fuel_child: is_spawned, disable_child_saving: !enable_saving && child_is_storage }
}

/// port: TrainSignal.get_HasNextSignal
pub fn signal_has_next(next_signal: Option<u64>) -> bool {
    next_signal.is_some()
}

/// port: TrainSignal.get_SplineDist — `ourSplineDist`.
pub fn signal_spline_dist(our_spline_dist: f32) -> f32 {
    our_spline_dist
}

/// port: TrainSignal.OnFlagsChanged — `base.OnFlagsChanged`; the light swap is client-only.
pub fn signal_on_flags_changed(base: &mut dyn FnMut()) {
    base();
}

/// `TrainTrackSpline.MoveResult`'s fields the hand-off touches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplineMove {
    pub spline: u64,
    pub dist_along_spline: f32,
    pub total_dist_moved: f32,
    pub at_end_of_line: bool,
}

/// `TrainTrackSpline.MoveRequest` (the track request is opaque: `track_request`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplineRequest {
    pub dist_along_spline: f32,
    pub max_move_dist: f32,
    pub track_request: u64,
}

pub trait SplineEnv {
    /// `HasNextTrack` / `HasPrevTrack`
    fn has_track(&mut self, spline: u64, next: bool) -> bool;
    /// `GetTrackSelection(next ? nextTracks : prevTracks, straightest…, next, facingForward, request)`:
    /// `(track, orientation == Same)`.
    fn track_selection(&mut self, spline: u64, next: bool, facing_forward: bool, track_request: u64) -> (u64, bool);
    /// `GetData().Length`
    fn spline_length(&mut self, spline: u64) -> f32;
    /// `track.MoveAlongSpline(request, facingForward, prevDistMoved)`
    fn move_along_spline(&mut self, track: u64, request: SplineRequest, facing_forward: bool, prev_dist_moved: f32) -> SplineMove;
    /// `GetPointCubicHermiteWorld(distance)`
    fn point_cubic_hermite_world(&mut self, spline: u64, distance: f32) -> V3;
}

/// port: TrainTrackSpline.GetLength
pub fn spline_get_length(env: &mut dyn SplineEnv, spline: u64) -> f32 {
    env.spline_length(spline)
}

/// port: TrainTrackSpline.GetPosition
pub fn spline_get_position(env: &mut dyn SplineEnv, spline: u64, distance: f32) -> V3 {
    env.point_cubic_hermite_world(spline, distance)
}

/// port: TrainTrackSpline.RegisterSignal
pub fn spline_register_signal(signals: &mut Vec<u64>, signal: u64) {
    signals.push(signal);
}

/// port: TrainTrackSpline.MoveToNextSpline
pub fn move_to_next_spline(env: &mut dyn SplineEnv, spline: u64, mut result: SplineMove, mut request: SplineRequest, mut facing_forward: bool, spline_length: f32) -> SplineMove {
    if env.has_track(spline, true) {
        let (track, same) = env.track_selection(spline, true, facing_forward, request.track_request);
        let over = (result.dist_along_spline as f64 - spline_length as f64) as f32;
        request.max_move_dist = if facing_forward { over } else { -over };
        if same {
            request.dist_along_spline = 0.0;
        } else {
            request.dist_along_spline = spline_get_length(env, track);
            facing_forward = !facing_forward;
        }
        return env.move_along_spline(track, request, facing_forward, result.total_dist_moved);
    }
    result.at_end_of_line = true;
    result.dist_along_spline = spline_length;
    result
}

/// port: TrainTrackSpline.MoveToPrevSpline
pub fn move_to_prev_spline(env: &mut dyn SplineEnv, spline: u64, mut result: SplineMove, mut request: SplineRequest, mut facing_forward: bool) -> SplineMove {
    if env.has_track(spline, false) {
        let (track, same) = env.track_selection(spline, false, facing_forward, request.track_request);
        request.max_move_dist = if facing_forward { result.dist_along_spline } else { -result.dist_along_spline };
        if same {
            request.dist_along_spline = spline_get_length(env, track);
        } else {
            request.dist_along_spline = 0.0;
            facing_forward = !facing_forward;
        }
        return env.move_along_spline(track, request, facing_forward, result.total_dist_moved);
    }
    result.at_end_of_line = true;
    result.dist_along_spline = 0.0;
    result
}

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
    track_speed = handle_static_collisions(env, flag, e.at_our_front, track_speed, ours, Some(&statics));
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

#[cfg(test)]
mod tests {
    use super::*;

    struct S;

    impl SplineEnv for S {
        fn has_track(&mut self, spline: u64, _: bool) -> bool { spline == 1 }
        fn track_selection(&mut self, _: u64, next: bool, _: bool, _: u64) -> (u64, bool) { (2, next) }
        fn spline_length(&mut self, _: u64) -> f32 { 50.0 }
        fn move_along_spline(&mut self, track: u64, r: SplineRequest, ff: bool, prev: f32) -> SplineMove {
            SplineMove { spline: track, dist_along_spline: r.dist_along_spline + if ff { r.max_move_dist } else { -r.max_move_dist }, total_dist_moved: prev, at_end_of_line: false }
        }
        fn point_cubic_hermite_world(&mut self, _: u64, d: f32) -> V3 { [d, 0.0, 0.0] }
    }

    fn res(d: f32) -> SplineMove {
        SplineMove { spline: 1, dist_along_spline: d, total_dist_moved: 3.0, at_end_of_line: false }
    }

    #[test]
    fn spline_hand_off() {
        let req = SplineRequest { dist_along_spline: 0.0, max_move_dist: 0.0, track_request: 0 };
        let r = move_to_next_spline(&mut S, 1, res(12.0), req, true, 10.0);
        assert_eq!((r.spline, r.dist_along_spline), (2, 2.0));
        let r = move_to_prev_spline(&mut S, 1, res(-4.0), req, true);
        assert_eq!((r.spline, r.dist_along_spline), (2, 4.0));
        let r = move_to_prev_spline(&mut S, 9, res(-4.0), req, true);
        assert!(r.at_end_of_line);
        assert_eq!(r.dist_along_spline, 0.0);
    }

    #[test]
    fn hurt_triggers_follow_speed_and_coupling() {
        let mut ticks = 0;
        let h = car_vehicle_fixed_update(&mut || {}, true, &mut || ticks += 1, &mut || -3.0, RESERVED2, 1.0);
        assert_eq!(h, Some(HurtTriggers { front: false, rear: true, internal: true }));
        assert_eq!(ticks, 1);
        assert!(car_vehicle_fixed_update(&mut || {}, false, &mut || {}, &mut || 0.0, 0, 1.0).is_none());
        assert!(engine_is_slowed(RESERVED10) && is_rear_coupled(RESERVED3));
    }
}
