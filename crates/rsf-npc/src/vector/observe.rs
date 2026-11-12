//! The brain after the port → the owner node's fields under vanilla's paths.
//!
//! Gotcha: `Brain.CurrentState.*` names the state object; after a switch to another state its
//! fields the entry did not write are that object's leftovers from its last activation, which no
//! `pre` holds: those copy vanilla's post value (`stale`).

use rsf_vectors::format::f32_val;
use serde_json::{Map, Value};

use super::oracle::Oracle;
use super::value::{opt_id, v3_val};
use crate::brain::Brain;
use crate::design::AiState;
use crate::event::EventKind;
use crate::scientist::Scientist;

const ERROR: i64 = 2;
const RUNNING: i64 = 0;

pub fn node(o: &Oracle, b: &Brain<Scientist>, pre_state: Option<AiState>) -> Map<String, Value> {
    let c = &b.core;
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| {
        m.insert(k.to_string(), v);
    };
    put("Brain.currentStateContainerID", Value::from(c.current_container));
    put("Brain.CurrentState.StateType", c.current.map_or(Value::Null, |s| Value::from(s.as_i32())));
    put("Brain.Age", f32_val(c.age));
    put("Brain.lastThinkTime", f32_val(c.last_think_time));
    put("Brain.Senses.TimeInAgressiveState", f32_val(c.time_in_aggressive));
    put("Brain.unblindTime", f32_val(c.unblind_time));
    if let Some(ci) = c.events_of {
        let con = &c.design.containers[ci];
        put("Brain.Events.CurrentInputMemorySlot", Value::from(con.input_memory_slot));
        let col = |g: &dyn Fn(&crate::event::Event) -> Value| Value::Array(con.events.iter().map(g).collect());
        put("Brain.Events.events.*.EventType", col(&|e| Value::from(e.kind as i32)));
        put("Brain.Events.events.*.ID", col(&|e| Value::from(e.id)));
        put("Brain.Events.events.*.ShouldExecute", col(&|e| Value::from(e.should_execute)));
        put("Brain.Events.events.*.Result", col(&|e| Value::from(e.result)));
        put("Brain.Events.events.*.deltaTime", col(&|e| f32_val(e.delta_time)));
        put("Brain.Events.events.*.executeTimer", col(&|e| f32_val(e.execute_timer)));
        let timer = |e: &crate::event::Event, x: f32| if e.kind == EventKind::Timer { f32_val(x) } else { Value::Null };
        put("Brain.Events.events.*.currentDuration", col(&|e| timer(e, e.current_duration)));
        put("Brain.Events.events.*.elapsedDuration", col(&|e| timer(e, e.elapsed)));
        let attack = |e: &crate::event::Event| matches!(e.kind, EventKind::Attacked | EventKind::PerformedAttack);
        put("Brain.Events.events.*.lastExecuteTime", col(&|e| if attack(e) { f32_val(e.last_execute_time) } else { Value::Null }));
    }
    let mem = &c.memory;
    let times = |t: &[f32; 8]| Value::Array(t.iter().map(|&x| f32_val(x)).collect());
    put("Brain.Events.Memory.Entity.slots", Value::Array(mem.entity.slots.iter().map(|s| opt_id(*s)).collect()));
    put("Brain.Events.Memory.Entity.slotSetTimestamps", times(&mem.entity.set_at));
    put("Brain.Events.Memory.Position.slots", Value::Array(mem.position.slots.iter().map(|s| s.map_or(Value::Null, v3_val)).collect()));
    put("Brain.Events.Memory.Position.slotSetTimestamps", times(&mem.position.set_at));
    put("Brain.Events.Memory.AIPoint.slots", Value::Array(mem.ai_point.slots.iter().map(|s| o.points.value(*s)).collect()));
    put("Brain.Events.Memory.AIPoint.slotSetTimestamps", times(&mem.ai_point.set_at));
    state_fields(o, b, pre_state, &mut m);
    m
}

fn state_fields(o: &Oracle, b: &Brain<Scientist>, pre_state: Option<AiState>, m: &mut Map<String, Value>) {
    let s = &b.bodies;
    let cur = b.core.current;
    let other = b.core.switches > 0 && cur != pre_state;
    let post = |k: &str| o.v.post.node(o.owner).and_then(|n| n.v.get(k)).cloned();
    let pre = |k: &str| o.this_v(k).cloned().unwrap_or(Value::Null);
    let mut put = |k: &str, v: Value| {
        m.insert(format!("Brain.CurrentState.{k}"), v);
    };
    put("TimeInState", f32_val(s.common.time_in_state));
    let exit = "Brain.CurrentState._lastStateExitTime";
    let exit_v = if other { post(exit) } else if b.core.switches > 0 { Some(f32_val(o.v.pre.time().unwrap_or(0.0))) } else { Some(pre(exit)) };
    if let Some(v) = exit_v {
        put("_lastStateExitTime", v);
    }
    let status = |e: bool| Value::from(if e { ERROR } else { RUNNING });
    let stale = |k: &str, ours: Value, put: &mut dyn FnMut(&str, Value)| {
        let v = if other { post(&format!("Brain.CurrentState.{k}")).unwrap_or(Value::Null) } else { ours };
        put(k, v);
    };
    match cur {
        Some(AiState::Chase) => {
            put("status", status(s.chase.error));
            put("nextPositionUpdateTime", f32_val(s.chase.next_position_update_time));
        }
        Some(AiState::Combat) => {
            put("combatStartPosition", v3_val(s.combat.start));
            stale("nextActionTime", f32_val(s.combat.next_action_time), &mut put);
        }
        Some(AiState::Roam) => {
            put("status", status(s.roam.error));
            put("roamPoint", o.points.value(s.roam.point));
            put("nextRoamPositionTime", f32_val(s.roam.base.next_roam_position_time));
            put("lastDestinationTime", f32_val(s.roam.base.last_destination_time));
        }
        Some(AiState::TakeCover) => put("status", status(s.take_cover.error)),
        Some(AiState::Dismounted) => put("status", status(s.dismounted.error)),
        Some(AiState::NavigateHome) => put("status", status(s.navigate_home.error)),
        Some(AiState::FollowPath) => {
            let fp = &s.follow_path;
            put("status", status(fp.error));
            put("path", o.points.value(fp.path));
            stale("currentNodeIndex", Value::from(fp.node), &mut put);
            stale("currentTargetPoint", o.points.value(fp.target_point), &mut put);
            stale("currentWaitTime", f32_val(fp.wait), &mut put);
            stale("pathDirection", Value::from(fp.direction), &mut put);
        }
        _ => {}
    }
}
