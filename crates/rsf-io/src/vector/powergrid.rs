//! The rsf-vectors `Port` for `crate::powergrid`: PowergridManager's static arithmetic and the
//! stage config, re-run from the recorded args, watched fields and convar statics.

use std::collections::HashSet;

use rsf_vectors::Vector;
use rsf_vectors::check::{Observed, Port};
use rsf_vectors::format::{f32_of, f32_val};
use serde_json::{Map, Value};

use crate::powergrid::{self as pg, GridConvars};

pub struct PowergridPort;

fn int(m: &Map<String, Value>, k: &str) -> Result<i32, String> {
    m.get(k).and_then(Value::as_i64).map(|x| x as i32).ok_or_else(|| format!("no {k}"))
}

fn real(m: &Map<String, Value>, k: &str) -> Result<f32, String> {
    m.get(k).and_then(f32_of).ok_or_else(|| format!("no {k}"))
}

/// The convars a vector recorded, defaults for the rest.
fn convars(s: &Map<String, Value>) -> GridConvars {
    let d = GridConvars::default();
    let i = |k: &str, d: i32| int(s, &format!("Powergrid.{k}")).unwrap_or(d);
    let f = |k: &str, d: f32| real(s, &format!("Powergrid.{k}")).unwrap_or(d);
    GridConvars {
        simulate_fuses: i("simulatePowerPlantFuses", d.simulate_fuses),
        fuse_lifespan: f("fuseLifespanSeconds", d.fuse_lifespan),
        slow_min: f("fuseSlowDecayFractionMin", d.slow_min),
        slow_max: f("fuseSlowDecayFractionMax", d.slow_max),
        low_pop: i("fuseDecayLowPop", d.low_pop),
        high_pop: i("fuseDecayHighPop", d.high_pop),
        low_pop_scale: f("fuseDecayLowPopScale", d.low_pop_scale),
        base_output: i("powerlineBasePowerOutput", d.base_output),
        max_output: i("powerlineMaxPowerOutput", d.max_output),
        ..d
    }
}

/// `stages[*].requiredFuses` off the id-less `this` (the stage config asset).
fn stages(v: &Vector) -> Vec<i32> {
    let Some(n) = v.pre.nodes.iter().find(|n| n.id.is_none()) else { return Vec::new() };
    if let Some(a) = n.v.get("stages.*.requiredFuses").and_then(Value::as_array) {
        return a.iter().filter_map(|x| x.as_i64().map(|x| x as i32)).collect();
    }
    let mut at: Vec<(usize, i32)> = n
        .v
        .iter()
        .filter_map(|(k, x)| {
            let i = k.strip_prefix("stages.")?.strip_suffix(".requiredFuses")?.parse().ok()?;
            Some((i, x.as_i64()? as i32))
        })
        .collect();
    at.sort_unstable();
    at.into_iter().map(|(_, r)| r).collect()
}

fn run(v: &Vector) -> Result<Observed, String> {
    let (s, a) = (&v.pre.s, &v.args);
    let c = convars(s);
    let ret = match v.f.as_str() {
        "PowergridStageConfig.GetStageForFuseCount" => Value::from(pg::stage_for_fuse_count(&stages(v), int(a, "fuseCount")?)),
        "PowergridManager.Server_GetCurrentPowerlineEnergy" => {
            let spawned = s.get("PowergridManager.ServerInstance.isSpawned").is_some_and(|x| !x.is_null());
            let n = int(s, "PowergridManager.insertedFuses.Count")?.max(0) as usize;
            Value::from(if spawned { pg::powerline_energy(n, int(s, "PowergridManager.fuseSocketsCount")?, &c) } else { 0 })
        }
        "PowergridManager.Server_GetSlowDecayRateScale" => {
            let uid = a.get("fuse.uid.Value").and_then(Value::as_u64).ok_or("no fuse.uid.Value")?;
            f32_val(pg::slow_decay_rate_scale(uid, &c))
        }
        "PowergridManager.Server_GetPopDecayRateScale" => f32_val(pg::pop_decay_rate_scale(int(a, "playerCount")?, &c)),
        _ => unreachable!(),
    };
    Ok(Observed { ret: Some(ret), ..Default::default() })
}

impl Port for PowergridPort {
    fn run(&self, v: &Vector, _probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        let ours = ["GetStageForFuseCount", "Server_GetCurrentPowerlineEnergy", "Server_GetSlowDecayRateScale", "Server_GetPopDecayRateScale"];
        ours.iter().any(|f| v.f.ends_with(&format!(".{f}"))).then(|| run(v))
    }
}
