//! `LivestockAnimalFSM` (cow, bull, calf): the component's fields ([`Mind`]), its overrides
//! (redirects, `Hurt`, `OnDied`, `OnTicked`), the graph ([`graph`]), guards ([`trans`]), the
//! consume search ([`consume`]) and its own states. Every `Owner is LivestockAnimal` and
//! `TryGetComponent<LivestockAnimalFSM>` cast holds here: the env is that owner. Unwired.

pub mod consume;
pub mod consume_state;
pub mod env;
pub mod follow;
mod geo;
pub mod graph;
mod graph_parts;
mod kinds;
pub mod motion;
pub mod profiler;
pub mod reactions;
pub mod routine;
pub mod states;
pub mod trans;

pub use env::{BaseStateEnv, Hit, LivestockFsmEnv, MateView};
pub use graph::Handles;

use crate::agent::DestParams;
use crate::animal::env::{AnimalEnv, Gait};
use crate::fsm::{Fsm, Host, StateId};
use crate::livestock::DayActivity;
use crate::math::{self, V3};
use crate::timer::{TimeSince, TimeUntil};

/// The component's `[NonSerialized]` fields. Entity refs are net ids.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mind {
    pub consume_location: Option<V3>,
    pub consume_source: Option<u64>,
    pub mate_target: Option<u64>,
    pub mate_suitor: Option<u64>,
    pub mate_request_expiry: TimeUntil,
    pub mate_partner: Option<u64>,
    pub next_mate_search: TimeUntil,
    pub next_companion_search: TimeUntil,
    pub next_curious_follow: TimeUntil,
    pub last_food_search_failed: TimeSince,
    pub startled_out_of_sleep: bool,
}

impl Mind {
    /// `InitShared`'s `LastFoodSearchFailed = float.MaxValue`.
    pub fn new(now: f32) -> Self {
        let mut m = Self::default();
        m.last_food_search_failed.set(now, f32::MAX);
        m
    }
}

/// `Time.time`.
pub(crate) fn time(env: &impl AnimalEnv) -> f32 {
    env.now() as f32
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.get_CurrentDayActivity
pub fn current_day_activity(env: &mut impl LivestockFsmEnv, current: Option<StateId>, h: &Handles) -> DayActivity {
    let Some(c) = current else { return DayActivity::Other };
    if c == h.graze {
        return if env.is_grazing() { DayActivity::Grazing } else { DayActivity::Idling };
    }
    if c == h.rest {
        return DayActivity::Resting;
    }
    if c == h.random_idle || c == h.roam || c == h.food_search {
        return DayActivity::Idling;
    }
    DayActivity::Other
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.get_WantsToBeAlone
pub fn wants_to_be_alone(current: Option<StateId>, h: &Handles) -> bool {
    current.is_some_and(|c| c == h.seek_mate || c == h.await_mate || c == h.frolic || c == h.mate)
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.RedirectStateChange
pub fn redirect_state_change(env: &mut impl LivestockFsmEnv, mind: &mut Mind, current: Option<StateId>, h: &Handles, new: StateId) -> StateId {
    let Some(cur) = current else { return new };
    if !env.is_off_its_feet() {
        return redirect_head_down(env, cur, h, new);
    }
    if cur == h.get_up {
        return new;
    }
    if [h.get_up, h.dead, h.rest, h.newborn, h.pregnant].contains(&new) {
        return new;
    }
    if env.is_settling_down() && (new == h.hurt || new == h.turn_and_run) {
        return new;
    }
    mind.startled_out_of_sleep = env.is_sleeping();
    h.get_up
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.RedirectHeadDown
pub fn redirect_head_down(env: &mut impl LivestockFsmEnv, current: StateId, h: &Handles, new: StateId) -> StateId {
    if !env.is_head_down() || current == h.raise_head {
        return new;
    }
    if [h.raise_head, h.dead, h.hurt, h.turn_and_run, h.mount_vehicle].contains(&new) {
        return new;
    }
    h.raise_head
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.OnTicked
/// After `base.OnTicked` (the FSM's); the caller wraps both in [`profiler::Profiler::sample`] (Fsm).
pub fn on_ticked(env: &mut impl LivestockFsmEnv, current: Option<StateId>, h: &Handles, dt: f32) {
    let activity = current_day_activity(env, current, h);
    env.tick_day_budget(activity, dt);
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.OnDied
pub fn on_died<H: Host>(env: &mut impl LivestockFsmEnv, fsm: &mut Fsm<H>, h: &Handles, hit: Option<&Hit>, payload: H::Payload) -> bool {
    env.record_death(hit);
    fsm.trigger(env.now(), h.death_trans, Some(payload));
    false
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.Hurt
/// `bull_stands_ground_above` = `wouldRunFromAHitTransition`'s field.
#[allow(clippy::too_many_arguments)]
pub fn hurt<H: Host>(
    env: &mut (impl LivestockFsmEnv + BaseStateEnv),
    fsm: &mut Fsm<H>,
    h: &Handles,
    hurt: &reactions::LivestockHurt,
    turn: &reactions::TurnAndRun,
    bull_stands_ground_above: f32,
    hit: Option<&Hit>,
    payload: H::Payload,
) {
    if fsm.current == Some(h.dead) {
        return;
    }
    if let Some(clip) = &hurt.weak_hit_additive {
        env.play_server_additive(clip);
    }
    if fsm.current.is_some_and(|c| c == h.hurt || c == h.turn_and_run || c == h.get_up) {
        return;
    }
    if env.is_off_its_feet() && !env.is_settling_down() {
        fsm.force_tick();
    } else if !env.own_in_safe_zone() {
        if hurt.has_stagger_animation() && env.hurt_should_stagger(hit) {
            fsm.trigger(env.now(), h.hurt_trans, Some(payload));
            fsm.force_tick();
        } else if turn.should_bridge_to_flee(env, hit) && trans::would_run_from_a_hit(env, bull_stands_ground_above) {
            fsm.trigger(env.now(), h.turn_and_run_trans, Some(payload));
            fsm.force_tick();
        }
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.MoveWithRampedSpeed
pub fn move_with_ramped_speed(env: &mut impl AnimalEnv, destination: V3, full_speed_distance: f32, min: Gait, max: Gait) -> bool {
    if !env.set_destination(destination, true, DestParams::default()) {
        return false;
    }
    let ratio = math::inverse_lerp(0.0, full_speed_distance, math::distance(env.position(), destination));
    env.set_speed_ratio(ratio, min, max);
    true
}
