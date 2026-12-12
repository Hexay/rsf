//! `BaseAIBrain`'s shared state bodies: `BasicAIState`'s clock, `BaseRoamState`'s fields,
//! `BaseFollowPathState`, `BaseMoveTorwardsState`, the "error, else moving" thinks.

use rsf_ai::math::{distance, normalized, V3};

use crate::brain::Core;
use crate::design::AiState;
use crate::event::Status;
use crate::math::distance_2d;
use crate::nav::{Npc, Speed};
use crate::scientist::input_target;

/// `BasicAIState.TimeInState` / `_lastStateExitTime`, kept per state.
#[derive(Debug, Clone, Default)]
pub struct Common {
    pub time_in_state: f32,
    pub last_exit: Vec<(AiState, f32)>,
}

impl Common {
    /// port: BasicAIState.StateEnter
    pub fn enter(&mut self, _s: AiState) {
        self.time_in_state = 0.0;
    }

    /// port: BaseAIBrain+BasicAIState.StateThink — the base: the clock, Running.
    pub fn think(&mut self, delta: f32) -> Status {
        self.time_in_state += delta;
        Status::Running
    }

    /// port: BaseAIBrain+BasicAIState.get_TimeInState
    pub fn time_in_state(&self) -> f32 {
        self.time_in_state
    }

    /// port: BaseAIBrain+BasicAIState.Reset
    pub fn reset(&mut self) {
        self.time_in_state = 0.0;
    }

    /// port: BaseAIBrain+BasicAIState.TimeSinceState
    /// `_lastStateExitTime` starts at 0 for a state never left.
    pub fn time_since_state(&self, s: AiState, time: f32) -> f32 {
        time - self.last_exit.iter().find(|(k, _)| *k == s).map_or(0.0, |e| e.1)
    }

    /// port: BasicAIState.StateLeave
    pub fn leave(&mut self, s: AiState, time: f32) {
        self.time_in_state = 0.0;
        match self.last_exit.iter_mut().find(|(k, _)| *k == s) {
            Some(e) => e.1 = time,
            None => self.last_exit.push((s, time)),
        }
    }
}

/// A state whose body only records `status = Error` at entry.
#[derive(Debug, Clone, Default)]
pub struct Flag {
    pub error: bool,
}

/// `BaseRoamState`'s fields.
#[derive(Debug, Clone, Default)]
pub struct Roam {
    pub next_roam_position_time: f32,
    pub last_destination_time: f32,
}

impl Roam {
    /// port: BaseRoamState.StateEnter
    pub fn enter(&mut self, time: f32) {
        self.next_roam_position_time = -1.0;
        self.last_destination_time = time;
    }
}

/// port: BaseRoamState.GetRoamAnchorPosition
pub fn roam_anchor(core: &Core, max_roam_from_home: f32, pos: V3) -> V3 {
    if max_roam_from_home > -1.0 { core.memory.position.get(4).unwrap_or_default() } else { pos }
}

/// port: BaseAIBrain+BaseMountedState.StateEnter
/// After [`Common::enter`].
pub fn mounted_enter(h: &mut dyn Npc) {
    h.stop();
}

/// The NavigateHome / Dismounted / TakeCover tail: Error, else Running while moving.
pub fn moving_status(error: bool, h: &mut dyn Npc) -> Status {
    if error {
        Status::Error
    } else if h.moving() {
        Status::Running
    } else {
        Status::Finished
    }
}

/// port: BaseAIBrain+BaseMoveTorwardsState.StateThink
pub fn move_towards_think(core: &Core, h: &mut dyn Npc) -> Status {
    let Some(t) = input_target(core) else {
        h.stop();
        return Status::Error;
    };
    if h.nav_params().face_move_towards_target {
        let me = h.position(core.owner).unwrap_or_default();
        if distance(h.position(t).unwrap_or_default(), me) <= 1.5 {
            h.set_facing_entity(t);
        }
    }
    let at = h.position(t).unwrap_or_default();
    let speed = h.nav_params().move_towards_speed;
    if !h.set_destination(at, speed, 0.25) {
        Status::Error
    } else if !h.moving() {
        Status::Finished
    } else {
        Status::Running
    }
}

/// `BaseFleeState`.
#[derive(Debug, Clone)]
pub struct Flee {
    pub next_interval: f32,
    pub stop_distance: f32,
}

impl Default for Flee {
    fn default() -> Self {
        Self { next_interval: 2.0, stop_distance: 0.0 }
    }
}

impl Flee {
    /// port: BaseAIBrain+BaseFleeState.StateEnter
    pub fn enter(&mut self, core: &Core, h: &mut dyn Npc) {
        let target = input_target(core);
        if let Some(t) = target {
            let me = h.position(core.owner).unwrap_or_default();
            let them = h.position(t).unwrap_or_default();
            let r = h.range("BaseFleeState.StateEnter", 80.0, 100.0);
            self.stop_distance = r + distance_2d(me, them).clamp(0.0, 50.0);
        }
        self.flee_from(core, target, h);
    }

    /// port: BaseAIBrain+BaseFleeState.StateThink
    pub fn think(&mut self, core: &Core, h: &mut dyn Npc) -> Status {
        let Some(t) = input_target(core) else { return Status::Finished };
        let me = h.position(core.owner).unwrap_or_default();
        if distance_2d(me, h.position(t).unwrap_or_default()) >= self.stop_distance {
            return Status::Finished;
        }
        let due = h.update_interval_elapsed(self.next_interval) || !h.moving();
        if due && !self.flee_from(core, Some(t), h) {
            return Status::Error;
        }
        Status::Running
    }

    /// port: BaseAIBrain+BaseFleeState.FleeFrom
    fn flee_from(&mut self, core: &Core, from: Option<u64>, h: &mut dyn Npc) -> bool {
        let Some(from) = from else { return false };
        self.next_interval = h.range("BaseFleeState.FleeFrom", 3.0, 6.0);
        let home = core.memory.position.get(4).unwrap_or_default();
        let Some(to) = h.best_flee_position(from, home, 50.0, 100.0) else { return false };
        let ok = h.set_destination(to, Speed::Fast, 0.0);
        if !ok {
            h.stop();
        }
        ok
    }
}

/// `BaseFollowPathState`.
#[derive(Debug, Clone, Default)]
pub struct FollowPath {
    pub path: Option<u64>,
    pub error: bool,
    pub target_point: Option<u64>,
    pub wait: f32,
    pub direction: i32,
    pub node: i32,
}

impl FollowPath {
    /// port: BaseAIBrain+BaseFollowPathState.StateEnter
    pub fn enter(&mut self, core: &Core, h: &mut dyn Npc) {
        self.error = true;
        h.set_braking(false);
        let pos = h.position(core.owner).unwrap_or_default();
        self.path = h.nav_path();
        if self.path.is_none() {
            let Some(zone) = h.zone_for_point(pos) else { return };
            self.path = h.zone_nearest_path(zone, pos);
        }
        let Some(path) = self.path else { return };
        self.node = h.path_nearest_index(path, pos);
        self.target_point = h.path_nearest_point(path, pos);
        if let Some(p) = self.target_point {
            self.error = false;
            self.wait = 0.0;
            let at = h.point_position(p);
            h.set_destination(at, Speed::Slow, 0.0);
        }
    }

    /// port: BaseAIBrain+BaseFollowPathState.StateLeave
    /// After [`Common::leave`].
    pub fn leave(&mut self, h: &mut dyn Npc) {
        h.clear_facing_override();
        h.set_braking(true);
    }

    /// port: BaseAIBrain+BaseFollowPathState.StateThink
    pub fn think(&mut self, delta: f32, core: &Core, h: &mut dyn Npc) -> Status {
        if self.error {
            return Status::Error;
        }
        if h.moving() {
            if let Some(point) = self.target_point {
                let at = h.point_position(point);
                h.set_destination(at, Speed::Slow, 1.0);
            }
            return Status::Running;
        }
        // Gotcha: vanilla throws here (null point) after a path end; ours reports Error.
        let (Some(path), Some(point)) = (self.path, self.target_point) else { return Status::Error };
        if self.wait <= 0.0
            && h.point_has_look_at_points(point)
            && let Some(look) = h.point_random_look_at(point)
        {
            let me = h.position(core.owner).unwrap_or_default();
            h.set_facing_direction(normalized([look[0] - me[0], 0.0, look[2] - me[2]]));
        }
        let wait_time = h.point_wait_time(point);
        if wait_time > 0.0 {
            self.wait += delta;
        }
        if wait_time <= 0.0 || self.wait >= wait_time {
            h.clear_facing_override();
            self.wait = 0.0;
            let prev = self.node;
            self.node = h.path_next_index(path, self.node, &mut self.direction);
            self.target_point = h.path_point_at(path, self.node);
            let same = self.target_point.is_some() && self.node == prev;
            if !same {
                let Some(next) = self.target_point else { return Status::Error };
                let at = h.point_position(next);
                if !h.set_destination(at, Speed::Slow, 0.0) {
                    return Status::Error;
                }
            }
        }
        Status::Running
    }
}
