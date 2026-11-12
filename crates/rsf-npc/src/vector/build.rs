//! A `HumanNPC.ServerThink` vector's `pre` → a [`Brain`]: the design from the install's
//! `cfg/ai/<Designs[loadedDesignIndex].Filename>`, the current container's event fields, memory,
//! and the current state's body fields.

use std::path::PathBuf;

use serde_json::Value;

use super::oracle::Oracle;
use super::value::{f, v3};
use crate::brain::{Brain, Core};
use crate::design::{AiState, Design};
use crate::memory::Memory;
use crate::scientist::Scientist;

/// `StateStatus.Error`.
const ERROR: i64 = 2;

fn install() -> PathBuf {
    std::env::var("RSF_INSTALL").map_or_else(|_| PathBuf::from("/srv/agents/work/rust-builds/26139947"), PathBuf::from)
}

pub fn design_name(o: &Oracle) -> Result<String, String> {
    let idx = o.this_v("Brain.loadedDesignIndex").and_then(Value::as_u64).unwrap_or(0) as usize;
    let names = o.this_v("Brain.Designs.*.Filename").and_then(Value::as_array).ok_or("no Designs recorded")?;
    names.get(idx).and_then(Value::as_str).map(str::to_string).ok_or_else(|| "no design at loadedDesignIndex".into())
}

fn arr<'a>(o: &'a Oracle, k: &str) -> Vec<&'a Value> {
    o.this_v(k).and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default()
}

pub fn brain(o: &mut Oracle, name: &str) -> Result<Brain<Scientist>, String> {
    let bytes = std::fs::read(install().join("cfg/ai").join(name)).map_err(|e| format!("design {name}: {e}"))?;
    let design = Design::decode(&bytes)?;
    let g = |k: &str| o.this_v(k).map_or(0.0, f);
    let b = |k: &str| o.this_v(k).and_then(Value::as_bool).unwrap_or(false);
    let container = o.this_v("Brain.currentStateContainerID").and_then(Value::as_i64).unwrap_or(-1) as i32;
    let mut core = Core {
        owner: o.owner,
        events_of: design.container(container),
        design,
        current: o.this_v("Brain.CurrentState.StateType").and_then(Value::as_i64).and_then(|s| AiState::from_i32(s as i32)),
        current_container: container,
        age: g("Brain.Age"),
        last_think_time: g("Brain.lastThinkTime"),
        think_rate: g("Brain.thinkRate"),
        sleeping: b("Brain.sleeping"),
        disabled: b("Brain.disabled"),
        time_in_aggressive: g("Brain.Senses.TimeInAgressiveState"),
        can_be_blinded: b("Brain.CanBeBlinded"),
        unblind_time: g("Brain.unblindTime"),
        path_finder: true,
        heal_below_health_fraction: g("Brain.HealBelowHealthFraction"),
        heal_chance: g("Brain.HealChance"),
        switches: 0,
        memory: Memory::default(),
    };
    events(o, &mut core)?;
    memory(o, &mut core.memory);
    let bodies = bodies(o, core.current);
    Ok(Brain { core, bodies })
}

fn events(o: &Oracle, core: &mut Core) -> Result<(), String> {
    let Some(ci) = core.events_of else { return Ok(()) };
    let types = arr(o, "Brain.Events.events.*.EventType");
    let list = &mut core.design.containers[ci].events;
    if types.len() != list.len() {
        return Err(format!("events: {} recorded, design has {}", types.len(), list.len()));
    }
    let col = |k: &str| arr(o, &format!("Brain.Events.events.*.{k}"));
    let (should, result, dt, timer) = (col("ShouldExecute"), col("Result"), col("deltaTime"), col("executeTimer"));
    let (cur, elapsed, last) = (col("currentDuration"), col("elapsedDuration"), col("lastExecuteTime"));
    for (i, e) in list.iter_mut().enumerate() {
        if types[i].as_i64() != Some(e.kind as i64) {
            return Err(format!("event {i}: recorded type {} vs design {:?}", types[i], e.kind));
        }
        let fl = |c: &Vec<&Value>| c.get(i).map_or(0.0, |x| f(x));
        let bl = |c: &Vec<&Value>| c.get(i).and_then(|x| x.as_bool()).unwrap_or(false);
        e.should_execute = bl(&should);
        e.result = bl(&result);
        e.delta_time = fl(&dt);
        e.execute_timer = fl(&timer);
        e.current_duration = fl(&cur);
        e.elapsed = fl(&elapsed);
        e.last_execute_time = last.get(i).filter(|x| !x.is_null()).map_or(f32::NEG_INFINITY, |x| f(x));
    }
    Ok(())
}

fn memory(o: &mut Oracle, m: &mut Memory) {
    let times = |o: &Oracle, k: &str| -> [f32; 8] {
        let a = arr(o, k);
        std::array::from_fn(|i| a.get(i).map_or(0.0, |x| f(x)))
    };
    let ents = arr(o, "Brain.Events.Memory.Entity.slots");
    m.entity.slots = std::array::from_fn(|i| ents.get(i).and_then(|x| x.as_u64()));
    m.entity.set_at = times(o, "Brain.Events.Memory.Entity.slotSetTimestamps");
    let pos = arr(o, "Brain.Events.Memory.Position.slots");
    m.position.slots = std::array::from_fn(|i| pos.get(i).and_then(|x| v3(x)));
    m.position.set_at = times(o, "Brain.Events.Memory.Position.slotSetTimestamps");
    let pts: Vec<Value> = arr(o, "Brain.Events.Memory.AIPoint.slots").into_iter().cloned().collect();
    let handles: Vec<Option<u64>> = pts.iter().map(|x| o.handle(x)).collect();
    m.ai_point.slots = std::array::from_fn(|i| handles.get(i).copied().flatten());
    m.ai_point.set_at = times(o, "Brain.Events.Memory.AIPoint.slotSetTimestamps");
}

fn bodies(o: &mut Oracle, cur: Option<AiState>) -> Scientist {
    let g = |o: &Oracle, k: &str| o.this_v(&format!("Brain.CurrentState.{k}")).map_or(0.0, f);
    let error = o.this_v("Brain.CurrentState.status").and_then(Value::as_i64) == Some(ERROR);
    let mut s = Scientist::default();
    s.common.time_in_state = g(o, "TimeInState");
    match cur {
        Some(AiState::Chase) => {
            s.chase.error = error;
            s.chase.next_position_update_time = g(o, "nextPositionUpdateTime");
        }
        Some(AiState::Combat) => {
            s.combat.next_action_time = g(o, "nextActionTime");
            s.combat.start = o.this_v("Brain.CurrentState.combatStartPosition").and_then(v3).unwrap_or_default();
        }
        Some(AiState::Roam) => {
            s.roam.error = error;
            let p = o.this_v("Brain.CurrentState.roamPoint").cloned();
            s.roam.point = p.and_then(|p| o.handle(&p));
            s.roam.base.next_roam_position_time = g(o, "nextRoamPositionTime");
            s.roam.base.last_destination_time = g(o, "lastDestinationTime");
        }
        Some(AiState::TakeCover) => s.take_cover.error = error,
        Some(AiState::Dismounted) => s.dismounted.error = error,
        Some(AiState::NavigateHome) => s.navigate_home.error = error,
        Some(AiState::FollowPath) => {
            let fp = &mut s.follow_path;
            fp.error = error;
            let path = o.this_v("Brain.CurrentState.path").cloned();
            fp.path = path.and_then(|p| o.handle(&p));
            let tp = o.this_v("Brain.CurrentState.currentTargetPoint").cloned();
            fp.target_point = tp.and_then(|p| o.handle(&p));
            fp.wait = g(o, "currentWaitTime");
            fp.direction = o.this_v("Brain.CurrentState.pathDirection").and_then(Value::as_i64).unwrap_or(0) as i32;
            fp.node = o.this_v("Brain.CurrentState.currentNodeIndex").and_then(Value::as_i64).unwrap_or(0) as i32;
        }
        _ => {}
    }
    s
}
