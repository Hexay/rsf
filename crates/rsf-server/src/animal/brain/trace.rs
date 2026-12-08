//! `rsf.ai.trace <file>`: one jsonl line per brain state change and per moving brain every 0.5 s,
//! `{t, uid, state, pos, rot, dest, speed}`, plus `via` (the transition taken) on a state change (`t` on the pins' clock once a window opened; before,
//! sim seconds and `pre`). `replay aicmp` compares it with vanilla's pinned tracks (docs/server/AI.md § Trace).

use std::collections::HashMap;
use std::io::{BufWriter, Write};

use bevy_ecs::prelude::*;

use super::Brain;
use crate::entity::Networkable;
use crate::sim::SimTime;

#[derive(Resource)]
pub struct Trace {
    out: BufWriter<std::fs::File>,
    /// Per uid: the last state written and when its pose was.
    last: HashMap<u64, (String, f64)>,
}

pub fn install(world: &mut World) {
    let Some(path) = world.resource::<crate::config::ServerConfig>().ai.trace.clone() else { return };
    match std::fs::File::create(&path) {
        Ok(f) => world.insert_resource(Trace { out: BufWriter::new(f), last: HashMap::new() }),
        Err(e) => tracing::warn!("rsf.ai.trace {}: {e}", path.display()),
    }
}

/// After brain `e`'s tick.
pub(super) fn record(world: &mut World, e: Entity) {
    if !world.contains_resource::<Trace>() {
        return;
    }
    let now = world.resource::<SimTime>().now;
    let start = crate::animal::puppet::clock_start(world);
    let t = start.map_or(now.as_secs_f64(), |s| now.as_secs_f64() - s.as_secs_f64());
    let Some(uid) = world.get::<Networkable>(e).map(|n| n.id.0) else { return };
    let Some(brain) = world.get::<Brain>(e) else { return };
    let state = brain.fsm.current_name().unwrap_or("-").to_string();
    let via = brain.fsm.taken();
    let Some(parts) = brain.parts.as_ref().map(|p| &p.0) else { return };
    let Some(a) = parts.agent.as_ref() else { return };
    let (pos, rot, speed, dest) = (a.position, a.rotation, a.speed, a.following.then(|| a.destination()));
    let flags = format!(r#""desired":{},"paused":{},"unported":"{}""#, a.desired, a.paused, a.unported.unwrap_or(""));
    let mut tr = world.resource_mut::<Trace>();
    // the window's first tick (`t` jumps to the pins' clock) re-states every brain
    let opened = start.is_some() && tr.last.get(&uid).is_some_and(|(_, at)| *at > t + 1.0);
    let changed = opened || tr.last.get(&uid).is_none_or(|(s, _)| *s != state);
    let moving = speed != 0.0 && tr.last.get(&uid).is_some_and(|(_, at)| t - at >= 0.5);
    if !changed && !moving {
        return;
    }
    tr.last.insert(uid, (state.clone(), t));
    let dest = dest.map_or("null".to_string(), |d| format!("[{},{},{}]", d[0], d[1], d[2]));
    let pre = if start.is_none() { r#""pre":true,"# } else { "" };
    let via = match via.filter(|_| changed) {
        Some(v) => format!(r#","via":"{v}""#),
        None => String::new(),
    };
    _ = writeln!(
        tr.out,
        r#"{{"t":{t:.4},{pre}"uid":{uid},"state":"{state}","pos":[{},{},{}],"rot":[{},{},{},{}],"dest":{dest},"speed":{speed},{flags}{via}}}"#,
        pos[0], pos[1], pos[2], rot[0], rot[1], rot[2], rot[3]
    );
}

pub fn flush(world: &mut World) {
    if let Some(mut tr) = world.get_resource_mut::<Trace>() {
        _ = tr.out.flush();
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "FSMComponent.CurrentState.Name",
        read: |w, e| w.get::<Brain>(e).map(|b| crate::probe::V::Str(b.fsm.current_name().unwrap_or_default().into())),
        set: None,
    }
}
