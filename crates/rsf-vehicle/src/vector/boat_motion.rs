//! Vectors of a moving `PlayerBoat` (data/vectors/boat-motion): their probes keep only the fields the fn reads, less than
//! `player_boat`'s builder wants. A sail's thrust comes from its recorded `get_CurrentThrust`, so callees aren't compared.

use rsf_unity::arr::{V3, add, rotate};
use rsf_vectors::check::Observed;
use rsf_vectors::format::{f32_of, f32_val};
use rsf_vectors::{Node, Vector};
use serde_json::Value;

use super::build::i64_of;
use super::player_boat::{sail_of, vec3};
use crate::player_boat::drag::get_drag;
use crate::player_boat::engines::{Push, calc_engines_forces};
use crate::player_boat::parts::flag;
use crate::player_boat::sails::{Pull, calc_sails_forces};

const FNS: [&str; 7] = ["CalcSailsForces", "CalcEnginesForces", "CalculateMass", "CalculateBuoyancy", "BakeDragAngles", "OnAnchoredChanged", "VehicleFixedUpdate"];

/// Whether `v` is one of these: a fn only they have, or a boat or sail recorded without `player_boat`'s fields.
pub fn handles(v: &Vector) -> bool {
    let Some((ty, f)) = v.f.split_once('.') else { return false };
    let bare = |field: &str| v.this().is_some_and(|n| !n.v.contains_key(field));
    match (ty, f) {
        ("PlayerBoat", "CalculateDesiredDrag" | "CalculateAdjustedMaxVelocity") => bare("_health"),
        ("PlayerBoat", f) => FNS.contains(&f),
        ("Sail", "get_CurrentThrust") => true,
        _ => false,
    }
}

fn quat(n: &Node) -> Result<[f32; 4], String> {
    let q: Vec<f32> = n.v.get("transform.rotation").and_then(Value::as_array).into_iter().flatten().filter_map(f32_of).collect();
    q.try_into().map_err(|_| "transform.rotation not recorded".into())
}

fn value(v: V3) -> Value {
    v.iter().map(|&x| f32_val(x)).collect()
}

/// The thrust of `ty` `id`, as its recorded call answered.
fn thrust(v: &Vector, ty: &str, id: u64) -> f32 {
    let call = v.calls.iter().find(|c| c.f.strip_suffix(".get_CurrentThrust") == Some(ty) && c.ent == Some(id));
    call.and_then(|c| f32_of(c.ret.as_ref()?)).unwrap_or(0.0)
}

/// The boat's parts of type `ty`, each with its thrust.
fn parts<'a>(v: &'a Vector, ty: &'a str) -> impl Iterator<Item = (f32, &'a Node)> {
    v.pre.nodes.iter().filter(move |n| n.ty == ty).filter_map(move |n| Some((thrust(v, ty, n.id?), n)))
}

fn out(o: &mut Observed, (force, torque): (V3, V3)) {
    o.out.insert("accumForce".into(), value(force));
    o.out.insert("accumTorque".into(), value(torque));
}

fn centre(this: &Node) -> Result<V3, String> {
    Ok(add(vec3(this, "rigidBody.centerOfMass")?, vec3(this, "rigidBody.position")?))
}

pub fn run(v: &Vector) -> Result<Observed, String> {
    let this = v.this().ok_or("no this node")?;
    let mut o = Observed { unobserved: true, ..Default::default() };
    match v.f.as_str() {
        "Sail.get_CurrentThrust" => {
            let mult = v.pre.s.get("Sail.MaxThrustMultiplier").and_then(f32_of).ok_or("MaxThrustMultiplier not recorded")?;
            let now = v.pre.time().ok_or("Time.time not recorded")?;
            o.ret = Some(f32_val(sail_of(this, mult)?.current_thrust(now)));
        }
        "PlayerBoat.CalculateDesiredDrag" => {
            let (q, velocity) = (quat(this)?, vec3(this, "rigidBody.linearVelocity")?);
            let table = this.v.get("dragByAngle.dragByDirectionOfTravel").and_then(Value::as_array);
            let table = table.map(|a| (a.iter().filter_map(f32_of).collect(), 45));
            let driven = parts(v, "Sail").chain(parts(v, "SmallEngine")).any(|(thrust, _)| thrust > 0.0);
            o.ret = Some(f32_val(if driven { get_drag(table.as_ref(), rotate(q, [0.0, 0.0, 1.0]), rotate(q, [0.0, 1.0, 0.0]), velocity) } else { 1.5 }));
        }
        "PlayerBoat.CalcSailsForces" => {
            let pulls: Result<Vec<Pull>, String> = parts(v, "Sail").map(|(thrust, n)| Ok(Pull::new(thrust, vec3(n, "transform.position")?, quat(n)?))).collect();
            out(&mut o, calc_sails_forces(&pulls?, centre(this)?));
        }
        "PlayerBoat.CalcEnginesForces" => {
            let running: Vec<_> = parts(v, "SmallEngine").filter(|(thrust, _)| *thrust > 0.0).collect();
            let mut pushes = Vec::new();
            for (thrust, n) in running {
                let reversed = i64_of(n, "flags").ok_or("the engine's flags not recorded")? & i64::from(flag::RESERVED3) != 0;
                let ratio = n.v.get("ReverseSpeedRatio").and_then(f32_of).ok_or("ReverseSpeedRatio not recorded")?;
                let reverse = reversed.then_some(-ratio);
                pushes.push(Push::new(thrust, reverse, vec3(n, "transform.position")?, quat(n)?));
            }
            let steering = this.v.get("steering").and_then(f32_of).ok_or("steering not recorded")?;
            out(&mut o, calc_engines_forces(&pushes, centre(this)?, rotate(quat(this)?, [0.0, 0.0, 1.0]), steering));
        }
        "PlayerBoat.CalculateAdjustedMaxVelocity" => return Err("water depth not recorded".into()),
        "PlayerBoat.CalculateMass" => return Err("the blocks' ContributingMass not recorded; the tensor is PhysX's".into()),
        _ => return Err("physics (rsf-server tests physx_player_boat)".into()),
    }
    Ok(o)
}
