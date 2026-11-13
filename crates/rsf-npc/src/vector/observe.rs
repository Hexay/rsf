//! The brain after the port → the owner node's fields under vanilla's paths.
//!
//! Gotcha: `Brain.CurrentState.*` names the state object; after a switch to another state its
//! fields the entry did not write are that object's leftovers from its last activation, which no
//! `pre` holds: those copy vanilla's post value (`stale`).

use rsf_vectors::format::f32_val;
use serde_json::{Map, Value};

use super::bodies::{Out, VecBodies};
use super::oracle::Oracle;
use super::value::{opt_id, v3_val};
use crate::brain::Brain;
use crate::design::AiState;
use crate::event::EventKind;

pub fn node<B: VecBodies>(o: &Oracle, b: &Brain<B>, pre_state: Option<AiState>) -> Map<String, Value> {
    let c = &b.core;
    let mut m = Map::new();
    if o.scarecrow {
        m.insert("flags".into(), Value::from(o.flags));
        m.insert("Brain.Navigator.StoppingDistance".into(), f32_val(o.stopping));
    }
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
        // `Reset` keeps `ShouldExecute`: a newly entered container's flags are leftovers too.
        let should = "Brain.Events.events.*.ShouldExecute";
        let left = o.v.post.node(o.owner).and_then(|n| n.v.get(should)).or_else(|| o.this_v(should)).cloned();
        match left {
            Some(v) if c.current_container != pre_container(o) => put(should, v),
            _ => put(should, col(&|e| Value::from(e.should_execute))),
        }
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
    let times = |k: &str, t: &[f32; 8]| stamps(o, k, t);
    put("Brain.Events.Memory.Entity.slots", Value::Array(mem.entity.slots.iter().map(|s| opt_id(*s)).collect()));
    const ENT_T: &str = "Brain.Events.Memory.Entity.slotSetTimestamps";
    const POS_T: &str = "Brain.Events.Memory.Position.slotSetTimestamps";
    const PT_T: &str = "Brain.Events.Memory.AIPoint.slotSetTimestamps";
    put(ENT_T, times(ENT_T, &mem.entity.set_at));
    put("Brain.Events.Memory.Position.slots", Value::Array(mem.position.slots.iter().map(|s| s.map_or(Value::Null, v3_val)).collect()));
    put(POS_T, times(POS_T, &mem.position.set_at));
    put("Brain.Events.Memory.AIPoint.slots", Value::Array(mem.ai_point.slots.iter().map(|s| o.points.value(*s)).collect()));
    put(PT_T, times(PT_T, &mem.ai_point.set_at));
    state_fields(o, b, pre_state, &mut m);
    m
}

fn pre_container(o: &Oracle) -> i32 {
    o.this_v("Brain.currentStateContainerID").and_then(Value::as_i64).unwrap_or(-1) as i32
}

/// Gotcha: `AIMemoryBank.Set` stamps the wall clock (`realtimeSinceStartup`), unseedable to the
/// ulp: a slot both sides stamped in this call takes vanilla's stamp; which slots, is checked.
fn stamps(o: &Oracle, k: &str, ours: &[f32; 8]) -> Value {
    let col = |v: Option<&Value>| -> Vec<Value> { v.and_then(Value::as_array).cloned().unwrap_or_default() };
    let pre = col(o.this_v(k));
    let post = col(o.v.post.node(o.owner).and_then(|n| n.v.get(k)));
    let out = ours.iter().enumerate().map(|(i, &x)| {
        let mine = f32_val(x);
        match (pre.get(i), post.get(i)) {
            (Some(p), Some(v)) if *p != mine && p != v => v.clone(),
            _ => mine,
        }
    });
    Value::Array(out.collect())
}

fn state_fields<B: VecBodies>(o: &Oracle, b: &Brain<B>, pre_state: Option<AiState>, m: &mut Map<String, Value>) {
    let cur = b.core.current;
    let other = b.core.switches > 0 && cur != pre_state;
    let post = |k: &str| o.v.post.node(o.owner).and_then(|n| n.v.get(k)).cloned();
    let exit = "Brain.CurrentState._lastStateExitTime";
    let exit_v = if other {
        post(exit)
    } else if b.core.switches > 0 {
        Some(f32_val(o.v.pre.time().unwrap_or(0.0)))
    } else {
        Some(o.this_v(exit).cloned().unwrap_or(Value::Null))
    };
    let mut out = Out { o, other, m };
    out.put("TimeInState", f32_val(b.bodies.time_in_state()));
    if let Some(v) = exit_v {
        out.put("_lastStateExitTime", v);
    }
    b.bodies.state_fields(cur, &mut out);
    for k in STATE_KEYS {
        m.entry(format!("Brain.CurrentState.{k}")).or_insert(Value::Null);
    }
}

/// Every state-body path of data/vector-probes/npc*.toml: null on a state class without it.
const STATE_KEYS: &[&str] = &[
    "status", "nextPositionUpdateTime", "nextActionTime", "combatStartPosition", "nextRoamPositionTime",
    "lastDestinationTime", "roamPoint", "currentNodeIndex", "currentWaitTime", "pathDirection", "currentTargetPoint", "path",
    "originalStoppingDistance", "throwDelayTime", "useBeanCan", "nextInterval", "stopFleeDistance",
];
