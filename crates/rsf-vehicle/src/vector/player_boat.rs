//! `PlayerBoat`, `Sail` and `SmallEngine` vectors ↔ [`crate::player_boat`]: the boat and its
//! pieces from the graph (the boat is `this` or a piece's parent), leaves from the recorded callees.

use std::collections::HashSet;

use rsf_vectors::check::Observed;
use rsf_vectors::format::{f32_of, f32_val};
use rsf_vectors::{Node, Snap, Vector};
use serde_json::{Map, Value};

use super::build::{BOAT_FUEL, bool_of, f32_of as nf32, fuel_of, i64_of};
use super::oracle::{VehOracle, unrecorded};
use crate::env::Ret;
use crate::player_boat::drag::V3;
use crate::player_boat::parts::{self, Sail, SmallEngine};
use crate::player_boat::{self as pb, BoatEnv, Convars, PlayerBoat};

pub fn handles(f: &str) -> bool {
    matches!(f.split_once('.').map(|(t, _)| t), Some("PlayerBoat" | "Sail" | "SmallEngine"))
}

fn v3(x: &Value) -> Option<V3> {
    let a = x.as_array()?;
    Some([f32_of(a.first()?)?, f32_of(a.get(1)?)?, f32_of(a.get(2)?)?])
}

pub(super) fn vec3(n: &Node, k: &str) -> Result<V3, String> {
    n.v.get(k).and_then(v3).ok_or_else(|| format!("{k} not recorded"))
}

fn flags(n: &Node) -> Result<i32, String> {
    i64_of(n, "flags").map(|f| f as i32).ok_or_else(|| "flags not recorded".into())
}

fn stat(s: &Snap, k: &str) -> Option<Value> {
    s.s.get(k).cloned()
}

pub(super) fn sail_of(n: &Node, mult: f32) -> Result<Sail, String> {
    let f = |k: &str| nf32(n, k).ok_or_else(|| format!("sail {k} not recorded"));
    Ok(Sail {
        id: n.id.ok_or("sail id")?,
        flags: flags(n)?,
        max_thrust: (f64::from(f("maxThrust")?) * f64::from(mult)) as f32,
        lower_duration: f("LowerDuration")?,
        raise_duration: f("RaiseDuration")?,
        until: f("timeUntilLoweredRaised")?,
    })
}

fn engine_of(n: &Node, mult: f32) -> Result<SmallEngine, String> {
    let f = |k: &str| nf32(n, k).ok_or_else(|| format!("engine {k} not recorded"));
    Ok(SmallEngine {
        id: n.id.ok_or("engine id")?,
        flags: flags(n)?,
        max_thrust: (f64::from(f("maxThrust")?) * f64::from(mult)) as f32,
        reverse_speed_ratio: 0.5,
        fuel_per_sec: f("fuelPerSec")?,
        fuel: fuel_of(n, BOAT_FUEL)?,
    })
}

fn boat_of(v: &Vector, n: &Node) -> Result<PlayerBoat, String> {
    let s = &v.pre;
    let sf = |k: &str| stat(s, k).as_ref().and_then(f32_of).ok_or_else(|| format!("static {k} not recorded"));
    let cv = Convars {
        powerdown_on_no_players: stat(s, "PlayerBoat.PowerdownOnNoPlayers").and_then(|x| x.as_bool()).ok_or("PowerdownOnNoPlayers")?,
        velocity_max: sf("PlayerBoat.VelocityMax")?,
        decay_minutes: sf("PlayerBoat.decayminutes")?,
        decay_start_delay_minutes: sf("PlayerBoat.decaystartdelayminutes")?,
    };
    let (sail_mult, engine_mult) = (sf("Sail.MaxThrustMultiplier")?, sf("SmallEngine.MaxThrustMultiplier")?);
    let f = |k: &str| nf32(n, k).ok_or_else(|| format!("{k} not recorded"));
    let mut b = PlayerBoat {
        id: n.id.ok_or("boat id")?,
        flags: flags(n)?,
        health_fraction: (f64::from(f("_health")?) / f64::from(f("_maxHealth")?)) as f32,
        steering: f("steering")?,
        anchored: bool_of(n, "<Anchored>k__BackingField").ok_or("Anchored not recorded")?,
        cached_players_aboard: bool_of(n, "cachedPlayersAboard").ok_or("cachedPlayersAboard not recorded")?,
        no_players_since: f("approxTimestampNoPlayersAboard")?,
        power_down_grace_expire: f("powerDownGraceExpireTimestamp")?,
        last_used: f("timeSinceLastUsed")?,
        drag_table: n.v.get("dragByAngle.dragByDirectionOfTravel").and_then(Value::as_array).map(|a| {
            (a.iter().filter_map(f32_of).collect(), i64_of(n, "dragByAngle.directionIncrements").unwrap_or(45) as i32)
        }),
        forward: vec3(n, "transform.forward")?,
        up: vec3(n, "transform.up")?,
        velocity: vec3(n, "rigidBody.linearVelocity")?,
        plane_fit: n.v.get("planeFitPoints.*.position").and_then(Value::as_array).map(|a| a.iter().filter_map(v3).collect()).unwrap_or_default(),
        cv,
        ..Default::default()
    };
    let kids = n.v.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
    for c in kids.iter().filter_map(Value::as_u64).filter_map(|id| s.node(id)) {
        match c.ty.as_str() {
            "Sail" => b.sails.push(sail_of(c, sail_mult)?),
            "SmallEngine" => b.engines.push(engine_of(c, engine_mult)?),
            "SteeringWheel" => b.wheels.push((c.id.ok_or("wheel id")?, nf32(c, "ServerSteeringRotation").unwrap_or(0.0))),
            _ => {}
        }
    }
    Ok(b)
}

impl BoatEnv for VehOracle<'_> {
    fn realtime(&self) -> f32 {
        self.v.pre.realtime().unwrap_or_else(|| unrecorded("realtimeSinceStartup"))
    }

    fn any_players_on_boat(&mut self, _ent: u64) -> bool {
        self.leaf_bool("PlayerBoat.AnyPlayersOnBoat")
    }

    /// Unprobed (`IsFlipped` runs per clipping check): upright.
    fn is_flipped(&mut self, _ent: u64) -> bool {
        false
    }

    fn overall_water_depth(&mut self, _pos: V3) -> f32 {
        self.recorded("WaterLevel.GetOverallWaterDepth").as_ref().and_then(f32_of).unwrap_or_else(|| unrecorded("WaterLevel.GetOverallWaterDepth"))
    }

    fn coarse_shore_distance(&mut self, pos: V3) -> f32 {
        self.shore.map(|s| s.coarse_distance(pos)).unwrap_or_else(|| unrecorded("TerrainTexturing.GetCoarseDistancesToShoreIndirect (no truth shore map)"))
    }

    fn water_vehicle_decay(&mut self, _ent: u64, _since_used: f32, _minutes: f32, _delay: f32) {}
}

fn fields(b: &PlayerBoat) -> Vec<(u64, Vec<(&'static str, Value)>)> {
    let mut out = vec![(b.id, vec![
        ("flags", Value::from(b.flags)),
        ("steering", f32_val(b.steering)),
        ("cachedPlayersAboard", Value::Bool(b.cached_players_aboard)),
        ("approxTimestampNoPlayersAboard", f32_val(b.no_players_since)),
        ("powerDownGraceExpireTimestamp", f32_val(b.power_down_grace_expire)),
    ])];
    out.extend(b.sails.iter().map(|s| (s.id, vec![("flags", Value::from(s.flags)), ("timeUntilLoweredRaised", f32_val(s.until))])));
    out.extend(b.engines.iter().map(|e| {
        (e.id, vec![
            ("flags", Value::from(e.flags)),
            ("fuelSystem.pendingFuel", f32_val(e.fuel.pending_fuel)),
            ("fuelSystem.nextFuelCheckTime", f32_val(e.fuel.next_fuel_check_time)),
            ("fuelSystem.cachedHasFuel", Value::Bool(e.fuel.cached_has_fuel)),
        ])
    }));
    out.extend(b.wheels.iter().map(|w| (w.0, vec![("ServerSteeringRotation", f32_val(w.1))])));
    out
}

fn run_void(env: &mut dyn BoatEnv, b: &mut PlayerBoat, f: &str, v: &Vector, id: u64) -> Result<(), String> {
    let interactable = b.flags & parts::flag::BROKEN == 0;
    match f {
        "PlayerBoat.CheckForPlayersAboard" => pb::check_for_players_aboard(env, b),
        "PlayerBoat.PowerDown" => pb::power_down(env, b, v.args.get("force").and_then(Value::as_bool).ok_or("arg force")?),
        "PlayerBoat.BoatDecay" => pb::boat_decay(env, b),
        "Sail.Lower" | "Sail.Raise" => {
            if v.args.get("instant").and_then(Value::as_bool) == Some(true) {
                return Err("instant raise (OnFullyRaised) not ported".into());
            }
            let s = b.sails.iter_mut().find(|s| s.id == id).ok_or("sail not on its boat")?;
            if f == "Sail.Lower" { parts::sail_lower(env, s, interactable) } else { parts::sail_raise(env, s, interactable) }
        }
        "SmallEngine.TurnOn" | "SmallEngine.TurnOff" => {
            let e = b.engines.iter_mut().find(|e| e.id == id).ok_or("engine not on its boat")?;
            if f == "SmallEngine.TurnOn" { parts::engine_turn_on(env, e) } else { parts::engine_turn_off(env, e) }
        }
        _ => return Err(format!("{f} not dispatched")),
    }
    Ok(())
}

pub fn run(v: &Vector, probed: &HashSet<String>, shore: Option<&crate::shore::Shore>) -> Result<Observed, String> {
    let this = v.this().ok_or("no this node")?;
    let boat_node = if this.ty == "PlayerBoat" {
        this
    } else {
        let p = i64_of(this, "parentEntity.uid").unwrap_or(0) as u64;
        v.pre.node(p).filter(|n| n.ty == "PlayerBoat").ok_or("piece's boat not in graph")?
    };
    let mut b = boat_of(v, boat_node)?;
    let mut o = VehOracle::new(v, probed);
    o.shore = shore;
    let env: &mut dyn BoatEnv = &mut o;
    let id = this.id.ok_or("this id")?;
    let ret = match v.f.as_str() {
        "PlayerBoat.CurrentThrust" => pb::current_thrust(env, &b).ret(),
        "PlayerBoat.EngineOn" => pb::engine_on(env, &b).ret(),
        "PlayerBoat.EngineOnEligible" => pb::engine_on_eligible(env, &b).ret(),
        "PlayerBoat.CalculateDesiredDrag" => pb::calculate_desired_drag(env, &b).ret(),
        "PlayerBoat.CalculateAdjustedMaxVelocity" => pb::calculate_adjusted_max_velocity(env, &b).ret(),
        "SmallEngine.TryUseFuel" => {
            let e = b.engines.iter_mut().find(|e| e.id == id).ok_or("engine not on its boat")?;
            parts::engine_try_use_fuel(env, e).ret()
        }
        f => {
            run_void(env, &mut b, f, v, id)?;
            None
        }
    };
    let mut obs = o.observe(ret);
    let pre = &v.pre;
    for (nid, kv) in fields(&b) {
        let m: Map<String, Value> = kv.into_iter().filter(|(k, _)| pre.node(nid).and_then(|n| n.v.get(*k)).is_some_and(|x| !x.is_null())).map(|(k, x)| (k.to_string(), x)).collect();
        obs.nodes.entry(nid).or_default().extend(m);
    }
    Ok(obs)
}
