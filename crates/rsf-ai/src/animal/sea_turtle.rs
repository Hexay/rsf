//! `SeaTurtleFSM.State_Flee`: a [`SwimToPoint`] away from the senses' target, diving.

use super::swimming_fsm::{SwimFsmEnv, SwimToPoint};
use super::water::can_swim_at;
use crate::fsm::Status;
use crate::math::{self, V3, normalize_xz_2d as normalize_xz};
use crate::timer::TimeSince;
use rsf_unity::wide::Wide;

/// What the flee reads beyond [`SwimFsmEnv`].
pub trait TurtleFleeEnv: SwimFsmEnv {
    /// `Senses.FindTargetPosition(out p)`.
    fn find_target_position(&mut self) -> Option<V3>;
    /// `Blackboard.Remove(key)`.
    fn blackboard_remove(&mut self, key: &'static str);
    /// `transform.forward` / `transform.right`.
    fn forward(&mut self) -> V3;
    fn right(&mut self) -> V3;
    /// `SeaTurtle.IsFleeing()` / `SetFleeing(b)`.
    fn is_fleeing(&mut self) -> bool;
    fn set_fleeing(&mut self, fleeing: bool);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurtleFlee {
    pub desired_distance: f32,
    pub distance: f32,
    pub max_attempts: i32,
    pub flee_duration: f32,
    pub dive_bias: f32,
    pub flee_retreat_steps: i32,
    pub attempts: i32,
    pub start_distance: f32,
    pub since_flee_started: TimeSince,
}

impl Default for TurtleFlee {
    fn default() -> Self {
        Self {
            desired_distance: 50.0,
            distance: 20.0,
            max_attempts: 3,
            flee_duration: 5.0,
            dive_bias: 0.5,
            flee_retreat_steps: 4,
            attempts: 0,
            start_distance: 0.0,
            since_flee_started: TimeSince::default(),
        }
    }
}

/// The flee's own target lookups: [`SwimToPoint::try_pick_destination`] has only a [`SwimFsmEnv`].
struct Target(Option<V3>, V3, V3);

impl TurtleFlee {
    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.OnStateEnter
    pub fn enter(&mut self, env: &mut impl TurtleFleeEnv) -> Status {
        env.blackboard_remove("HitByFire");
        let Some(target) = env.find_target_position() else { return Status::SUCCESS };
        self.attempts = 0;
        let now = env.time();
        self.since_flee_started.set(now, 0.0);
        self.start_distance = math::distance(env.position(), target);
        self.set_destination_toward(env)
    }

    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.OnStateUpdate
    pub fn update(&mut self, env: &mut impl TurtleFleeEnv) -> Status {
        let target = env.find_target_position();
        // Mono keeps the unstored sum in double (as State_Flee, animal/chase.rs)
        let w = f64::from;
        if let Some(t) = target
            && w(math::distance(t, env.position())) > w(self.desired_distance) + w(self.start_distance)
        {
            return Status::SUCCESS;
        }
        if self.since_flee_started.get(env.time()) <= self.flee_duration {
            // State_SwimToPoint.OnStateUpdate: FSMStateBase's
            return Status::NONE;
        }
        if target.is_none() {
            return Status::SUCCESS;
        }
        self.attempts += 1;
        let now = env.time();
        self.since_flee_started.set(now, 0.0);
        if self.attempts >= self.max_attempts {
            return Status::SUCCESS;
        }
        self.set_destination_toward(env)
    }

    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.SetUrgent
    pub fn set_urgent_on(env: &mut impl TurtleFleeEnv, urgent: bool) {
        if env.is_fleeing() != urgent {
            env.set_fleeing(urgent);
        }
    }

    /// `SwimToPoint.OnStateExit` with this state's `SetUrgent`.
    pub fn exit(&mut self, env: &mut impl TurtleFleeEnv) {
        Self::set_urgent_on(env, false);
        let p = env.position();
        env.set_destination(p);
    }

    /// `SwimToPoint.SetDestination` with this state's `TryPickDestination` and (`IsUrgent`) `SetUrgent`.
    fn set_destination_toward(&mut self, env: &mut impl TurtleFleeEnv) -> Status {
        let target = Target(env.find_target_position(), env.forward(), env.right());
        let status = Picker { flee: self, target }.set_destination(env);
        if status == Status::NONE {
            Self::set_urgent_on(env, true);
        }
        status
    }

    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.GetFleeDirection
    pub fn flee_direction(&self, pos: V3, target: V3, forward: V3, right: V3) -> V3 {
        let mut v = normalize_xz(math::sub(pos, target));
        if math::sqr_magnitude(v) < 0.001 {
            v = normalize_xz(forward);
        }
        if math::sqr_magnitude(v) < 0.001 {
            v = normalize_xz(right);
        }
        math::normalized(math::add(v, math::scale([0.0, -1.0, 0.0], self.dive_bias)))
    }
}

/// [`TurtleFlee`] as `State_SwimToPoint` (its `IsUrgent` is true; the caller applies `SetUrgent`).
struct Picker<'a> {
    flee: &'a TurtleFlee,
    target: Target,
}

impl SwimToPoint for Picker<'_> {
    /// port: Rust.Ai.Gen2.SeaTurtleFSM+State_Flee.TryPickDestination
    fn try_pick_destination(&mut self, env: &mut impl SwimFsmEnv) -> (bool, V3) {
        let Target(Some(target), forward, right) = self.target else { return (false, [0.0; 3]) };
        let position = env.position();
        let dir = self.flee.flee_direction(position, target, forward, right);
        let d = math::add(position, math::scale(dir, self.flee.distance));
        if can_swim_at(env, d) {
            return (true, d);
        }
        let steps = self.flee.flee_retreat_steps;
        for num in (1..steps).rev() {
            let f = (Wide::load(self.flee.distance) * Wide::load(num as f32) / Wide::load(steps as f32)).store();
            let v = math::add(position, math::scale(dir, f));
            if can_swim_at(env, v) {
                return (true, v);
            }
        }
        (true, position)
    }
}
