//! Per brain class: the current state's body fields from `pre`, and back to vanilla's
//! `Brain.CurrentState.*` paths after the port.

use rsf_vectors::format::f32_val;
use serde_json::{Map, Value};

use super::oracle::Oracle;
use super::value::{f, v3, v3_val};
use crate::brain::Bodies;
use crate::design::AiState;
use crate::scarecrow::Scarecrow;
use crate::scientist::Scientist;

/// `StateStatus.Error` / `Running`.
pub const ERROR: i64 = 2;
const RUNNING: i64 = 0;

/// Writes `Brain.CurrentState.<k>`; `stale` takes vanilla's post value when the port entered
/// another state object (observe.rs § gotcha).
pub struct Out<'m, 'o, 'v> {
    pub o: &'o Oracle<'v>,
    pub other: bool,
    pub m: &'m mut Map<String, Value>,
}

impl Out<'_, '_, '_> {
    pub fn put(&mut self, k: &str, v: Value) {
        self.m.insert(format!("Brain.CurrentState.{k}"), v);
    }

    pub fn stale(&mut self, k: &str, ours: Value) {
        let key = format!("Brain.CurrentState.{k}");
        let v = if self.other { self.o.v.post.node(self.o.owner).and_then(|n| n.v.get(&key)).cloned().unwrap_or(Value::Null) } else { ours };
        self.m.insert(key, v);
    }

    fn status(&mut self, error: bool) {
        self.put("status", Value::from(if error { ERROR } else { RUNNING }));
    }
}

pub trait VecBodies: Bodies + Sized {
    fn from_pre(o: &mut Oracle, cur: Option<AiState>) -> Self;
    fn time_in_state(&self) -> f32;
    fn state_fields(&self, cur: Option<AiState>, out: &mut Out);
}

fn cs(o: &Oracle, k: &str) -> f32 {
    o.this_v(&format!("Brain.CurrentState.{k}")).map_or(0.0, f)
}

fn cs_error(o: &Oracle) -> bool {
    o.this_v("Brain.CurrentState.status").and_then(Value::as_i64) == Some(ERROR)
}

fn cs_handle(o: &mut Oracle, k: &str) -> Option<u64> {
    let v = o.this_v(&format!("Brain.CurrentState.{k}")).cloned();
    v.and_then(|p| o.handle(&p))
}

impl VecBodies for Scientist {
    fn from_pre(o: &mut Oracle, cur: Option<AiState>) -> Self {
        let error = cs_error(o);
        let mut s = Scientist::default();
        s.common.time_in_state = cs(o, "TimeInState");
        match cur {
            Some(AiState::Chase) => {
                s.chase.error = error;
                s.chase.next_position_update_time = cs(o, "nextPositionUpdateTime");
            }
            Some(AiState::Combat) => {
                s.combat.next_action_time = cs(o, "nextActionTime");
                s.combat.start = o.this_v("Brain.CurrentState.combatStartPosition").and_then(v3).unwrap_or_default();
            }
            Some(AiState::Roam) => {
                s.roam.error = error;
                s.roam.point = cs_handle(o, "roamPoint");
                s.roam.base.next_roam_position_time = cs(o, "nextRoamPositionTime");
                s.roam.base.last_destination_time = cs(o, "lastDestinationTime");
            }
            Some(AiState::TakeCover) => s.take_cover.error = error,
            Some(AiState::Dismounted) => s.dismounted.error = error,
            Some(AiState::NavigateHome) => s.navigate_home.error = error,
            Some(AiState::FollowPath) => {
                let fp = &mut s.follow_path;
                fp.error = error;
                fp.path = cs_handle(o, "path");
                fp.target_point = cs_handle(o, "currentTargetPoint");
                fp.wait = cs(o, "currentWaitTime");
                fp.direction = o.this_v("Brain.CurrentState.pathDirection").and_then(Value::as_i64).unwrap_or(0) as i32;
                fp.node = o.this_v("Brain.CurrentState.currentNodeIndex").and_then(Value::as_i64).unwrap_or(0) as i32;
            }
            _ => {}
        }
        s
    }

    fn time_in_state(&self) -> f32 {
        self.common.time_in_state
    }

    fn state_fields(&self, cur: Option<AiState>, out: &mut Out) {
        let s = self;
        match cur {
            Some(AiState::Chase) => {
                out.status(s.chase.error);
                out.put("nextPositionUpdateTime", f32_val(s.chase.next_position_update_time));
            }
            Some(AiState::Combat) => {
                out.put("combatStartPosition", v3_val(s.combat.start));
                out.stale("nextActionTime", f32_val(s.combat.next_action_time));
            }
            Some(AiState::Roam) => {
                out.status(s.roam.error);
                let p = out.o.points.value(s.roam.point);
                out.put("roamPoint", p);
                out.put("nextRoamPositionTime", f32_val(s.roam.base.next_roam_position_time));
                out.put("lastDestinationTime", f32_val(s.roam.base.last_destination_time));
            }
            Some(AiState::TakeCover) => out.status(s.take_cover.error),
            Some(AiState::Dismounted) => out.status(s.dismounted.error),
            Some(AiState::NavigateHome) => out.status(s.navigate_home.error),
            Some(AiState::FollowPath) => {
                let fp = &s.follow_path;
                out.status(fp.error);
                let (path, tp) = (out.o.points.value(fp.path), out.o.points.value(fp.target_point));
                out.put("path", path);
                out.stale("currentNodeIndex", Value::from(fp.node));
                out.stale("currentTargetPoint", tp);
                out.stale("currentWaitTime", f32_val(fp.wait));
                out.stale("pathDirection", Value::from(fp.direction));
            }
            _ => {}
        }
    }
}

impl VecBodies for Scarecrow {
    fn from_pre(o: &mut Oracle, cur: Option<AiState>) -> Self {
        let mut s = Scarecrow::default();
        s.common.time_in_state = cs(o, "TimeInState");
        match cur {
            Some(AiState::Attack) => s.attack.original_stopping_distance = cs(o, "originalStoppingDistance"),
            Some(AiState::Chase) => {
                s.chase.throw_delay_time = cs(o, "throwDelayTime");
                s.chase.use_bean_can = o.this_v("Brain.CurrentState.useBeanCan").and_then(Value::as_bool).unwrap_or(false);
            }
            Some(AiState::Roam) => s.roam_error = cs_error(o),
            Some(AiState::Flee) => {
                s.flee.next_interval = cs(o, "nextInterval");
                s.flee.stop_distance = cs(o, "stopFleeDistance");
            }
            _ => {}
        }
        s
    }

    fn time_in_state(&self) -> f32 {
        self.common.time_in_state
    }

    fn state_fields(&self, cur: Option<AiState>, out: &mut Out) {
        let s = self;
        match cur {
            Some(AiState::Attack) => out.put("originalStoppingDistance", f32_val(s.attack.original_stopping_distance)),
            Some(AiState::Chase) => {
                out.put("throwDelayTime", f32_val(s.chase.throw_delay_time));
                out.put("useBeanCan", Value::from(s.chase.use_bean_can));
            }
            Some(AiState::Roam) => out.status(s.roam_error),
            Some(AiState::Flee) => {
                out.stale("nextInterval", f32_val(s.flee.next_interval));
                out.stale("stopFleeDistance", f32_val(s.flee.stop_distance));
            }
            _ => {}
        }
    }
}
