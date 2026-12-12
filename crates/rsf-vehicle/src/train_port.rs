//! `TrainCar` / `TrainEngine` / `TrainCouplingController` / `TrainSignal` / `TrainTrackSpline` /
//! leftovers (`CompleteTrain`: complete_train_port). Breadth pass: unwired. Float expressions
//! evaluate in double and round at the store (Mono).

use crate::math::V3;

const RESERVED2: i32 = 0x100;
const RESERVED3: i32 = 0x200;
pub(crate) const RESERVED4: i32 = 0x400;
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
