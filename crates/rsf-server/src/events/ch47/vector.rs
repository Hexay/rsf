//! The vector bench's view of a CH47 (crate::vector, docs/net/PROBES.md § Vectors). A brain state's
//! `this` is a plain `BasicAIState` recorded by value; its `brain` edge brings the CH47 host, built
//! from its save. A `&Ch47` param is the host's `Ch47` with the state node's fields applied
//! (data/vector-probes/server/include.txt lists the keys). `AirfieldCallChinookTerminal`'s
//! statics are read off `Ch47Data::airfield` (no terminal is spawned here: a vector holding another
//! value fails to build).

use rsf_vectors::format::Node;
use serde_json::Value;

use super::Ch47;
use super::brain::{ORDER, State};
use super::data::Ch47Data;
use crate::probe::V;
use crate::vector::{Cx, FromProbe, FromValue};

inventory::submit! {
    crate::watch::Static {
        path: "AirfieldCallChinookTerminal.isActive",
        read: |w| V::Bool(w.get_resource::<Ch47Data>().is_some_and(|d| d.airfield.active)),
        set: None,
    }
}

inventory::submit! {
    crate::watch::Static {
        path: "AirfieldCallChinookTerminal.selectedChinook",
        read: |w| w.get_resource::<Ch47Data>().and_then(|d| d.airfield.selected).map_or(V::Null, |e| V::ent(w, e)),
        set: None,
    }
}

// a state's callees record the CH47 as `ent`, as vanilla's OwnerOf does
impl crate::probe::ProbeHost for Ch47 {}

crate::part_fields!(Ch47 {
    "numCrates" => |h| h.num_crates;
    "shouldLand" => |h| h.should_land;
});

/// The state a node's C# type names (`CH47AIBrain.PatrolState` records as `PatrolState`).
fn state_of(ty: &str) -> Option<State> {
    Some(match ty {
        "IdleState" => State::Idle,
        "PatrolState" => State::Patrol,
        "OrbitState" => State::Orbit,
        "EgressState" => State::Egress,
        "DropCrate" => State::DropCrate,
        "LandState" => State::Land,
        _ => return None,
    })
}

fn get<T: FromValue>(n: &Node, key: &str) -> Result<Option<T>, String> {
    match n.v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => T::from_value(v).map(Some).ok_or_else(|| format!("this.{key}: can't decode {v}")),
    }
}

/// The state node's fields onto `h`: its own timers and those it reads through `brain`. Every
/// non-null key must be one of these, so a recorded field ours drops fails the build.
fn apply(h: &mut Ch47, n: &Node) -> Result<(), String> {
    const TIME_IN: &str = "<TimeInState>k__BackingField";
    const CUR_TYPE: &str = "brain.<CurrentState>k__BackingField.<StateType>k__BackingField";
    const CUR_TIME: &str = "brain.<CurrentState>k__BackingField.<TimeInState>k__BackingField";
    const KNOWN: &[&str] = &[
        TIME_IN,
        CUR_TYPE,
        CUR_TIME,
        "_lastStateExitTime",
        "brain.mainInterestPoint",
        "brain.<Age>k__BackingField",
        "nextDropTime",
        "landedForSeconds",
        "lastLandtime",
        "patrolApproachDist",
        "transform.rotation",
    ];
    if let Some(k) = n.v.iter().find(|(k, v)| !v.is_null() && !KNOWN.contains(&k.as_str())).map(|(k, _)| k) {
        return Err(format!("this.{k}: no Ch47 field"));
    }
    let s = state_of(&n.ty).ok_or_else(|| format!("this: not a CH47 state ({})", n.ty))?;
    if !n.v.contains_key(TIME_IN) {
        return Err("this: brain state not recorded (probe lacks include.txt's CH47 keys)".into());
    }
    let times = &mut h.brain.times[s.index()];
    times.in_state = get(n, TIME_IN)?.unwrap_or(times.in_state);
    times.last_exit = get(n, "_lastStateExitTime")?.unwrap_or(times.last_exit);
    h.brain.current = match get::<i32>(n, CUR_TYPE)? {
        Some(id) => Some(ORDER.into_iter().find(|c| c.id() == id).ok_or_else(|| format!("brain.CurrentState: AIState {id}"))?),
        None => None,
    };
    if let (Some(c), Some(t)) = (h.brain.current, get::<f32>(n, CUR_TIME)?) {
        h.brain.times[c.index()].in_state = t;
    }
    h.brain.mip = get(n, "brain.mainInterestPoint")?.unwrap_or(h.brain.mip);
    h.brain.age = get(n, "brain.<Age>k__BackingField")?.unwrap_or(h.brain.age);
    h.brain.next_drop = get(n, "nextDropTime")?.unwrap_or(h.brain.next_drop);
    h.brain.landed_for = get(n, "landedForSeconds")?.unwrap_or(h.brain.landed_for);
    h.brain.last_land = get(n, "lastLandtime")?.unwrap_or(h.brain.last_land);
    // ours' AtPatrolDestination holds the prefab's 75 (weights.rs)
    match get::<f32>(n, "patrolApproachDist")? {
        Some(d) if d != 75.0 => Err(format!("this.patrolApproachDist {d}, ours 75")),
        _ => Ok(()),
    }
}

impl FromProbe for Ch47 {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        let mut h = cx.world.get::<Ch47>(cx.host()?).cloned().ok_or("this: no Ch47 host")?;
        apply(&mut h, cx.this_node().ok_or("this: no state node")?)?;
        Ok(h)
    }
}
