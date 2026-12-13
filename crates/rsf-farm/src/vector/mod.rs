//! The rsf-vectors `Port` for this crate: a vector's `pre` → a [`Farm`], the named fn, `Farm` →
//! observed. Engine leaves come from the record ([`oracle`]).

mod calls;
mod fields;
pub mod oracle;

use std::collections::HashSet;
use std::sync::Arc;

use rsf_vectors::check::{Observed, Port};
use rsf_vectors::format::{Node, Snap, f32_of};
use rsf_vectors::{Trace, Vector};
use serde_json::{Map, Value};

use crate::model::{Convars, Farm};
use crate::props::Plants;
use crate::rng::UnityRandom;

pub struct FarmPort {
    pub plants: Arc<Plants>,
}

const QUEUE: &str = "GrowableEntity.growableEntityUpdateQueue.queue";

/// The id the bench gives an id-less `this` (a farm entity before its Spawn); [`observe`] hands
/// its fields back as `this_node`, which rsf-vectors compares with the id-less node.
pub const PRE_SPAWN: u64 = u64::MAX;

/// `snap`'s node of `ent`, [`PRE_SPAWN`] naming the id-less one.
pub fn node(snap: &Snap, ent: u64) -> Option<&Node> {
    if ent == PRE_SPAWN { snap.nodes.iter().find(|n| n.id.is_none()) } else { snap.node(ent) }
}

fn is_farm(n: &Node) -> bool {
    matches!(n.ty.as_str(), "GrowableEntity" | "PlanterBox" | "PlanterBoxStatic")
}

impl Port for FarmPort {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        let call = calls::get(&v.f)?;
        Some(self.build(v, probed).and_then(|mut fm| {
            fm.trace = Some(Trace::new(probed));
            let planters: Vec<u64> = fm.planters.keys().copied().collect();
            let pre_spawn = fm.growables.contains_key(&PRE_SPAWN) || fm.planters.contains_key(&PRE_SPAWN);
            let this = v.ent.or(pre_spawn.then_some(PRE_SPAWN));
            let mut env = oracle::Oracle::new(v, planters);
            let ret = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&mut fm, &mut env, this, &v.args)))
                .unwrap_or_else(|p| match p.downcast_ref::<String>() {
                    Some(s) if s.starts_with(oracle::UNRECORDED) => Err(s.clone()),
                    _ => std::panic::resume_unwind(p),
                })?;
            Ok(observe(fm, ret))
        }))
    }
}

impl FarmPort {
    fn build(&self, v: &Vector, probed: &HashSet<String>) -> Result<Farm, String> {
        let pre = &v.pre;
        if pre.nodes.len() >= 64 {
            return Err("graph at the probe's node cap".into());
        }
        let mut fm = Farm { plants: self.plants.clone(), ..Default::default() };
        let c = pre.clk.as_ref().ok_or("no clock")?;
        fm.time = f32_of(&c.0).ok_or("clock")?;
        fm.rng = UnityRandom { s: pre.rng.ok_or("no Random state")?.map(|x| x as u32) };
        let s = &pre.s;
        fm.conv = convars(s)?;
        fm.hour = s.get("TOD_Sky.Instance.Cycle.Hour").and_then(f32_of).ok_or("hour")?;
        fm.is_night = s.get("TOD_Sky.Instance.IsNight").and_then(Value::as_bool).ok_or("IsNight")?;
        fm.loading_save = s.get("Rust.Application.isLoadingSave").and_then(Value::as_bool).unwrap_or(false);
        for q in s.get(QUEUE).and_then(Value::as_array).ok_or("queue")? {
            fm.queue.push_back(q.as_u64().ok_or("queue member")?);
        }
        let mut pre_spawn = false;
        for n in &pre.nodes {
            // a static fn's or a queue's `this` (no net id) carries nothing the port reads
            let id = match n.id {
                Some(id) => id,
                None if !is_farm(n) => continue,
                // only `this` can stand in: an id-less arg or second entity has nothing to name it by
                None if v.ent.is_some() || pre_spawn => return Err("farm entity before its Spawn (no net id)".into()),
                None => {
                    pre_spawn = true;
                    PRE_SPAWN
                }
            };
            match n.ty.as_str() {
                "GrowableEntity" => {
                    let g = fields::growable(&n.v)?;
                    if self.plants.get(g.prefab).is_none() {
                        return Err(format!("no plant properties for prefab {}", g.prefab));
                    }
                    fm.growables.insert(id, g);
                }
                "PlanterBox" | "PlanterBoxStatic" => {
                    fm.planters.insert(id, fields::planter(&n.v, n.ty == "PlanterBoxStatic")?);
                }
                _ => {}
            }
        }
        // the probe walks no edge out of an id-less root: its planter cache names a node it never recorded.
        // Where GetPlanter was probed, a call with no callee never asked for it
        let asked = !v.calls.is_empty() || !probed.contains("GrowableEntity.GetPlanter");
        if asked && fm.growables.get(&PRE_SPAWN).and_then(|g| g.planter).is_some_and(|p| !fm.planters.contains_key(&p)) {
            return Err("pre-Spawn growable's planter not recorded".into());
        }
        Ok(fm)
    }
}

fn convars(s: &Map<String, Value>) -> Result<Convars, String> {
    let f = |k: &str| s.get(&format!("ConVar.Server.{k}")).and_then(f32_of).ok_or(format!("convar {k}"));
    let b = |k: &str| s.get(&format!("ConVar.Server.{k}")).and_then(Value::as_bool).ok_or(format!("convar {k}"));
    Ok(Convars {
        planttick: f("planttick")?,
        planttickscale: f("planttickscale")?,
        use_minimum_plant_condition: b("useMinimumPlantCondition")?,
        non_planter_death_chance_per_tick: f("nonPlanterDeathChancePerTick")?,
        optimal_planter_quality_saturation: f("optimalPlanterQualitySaturation")?,
        plant_light_detection: b("plantlightdetection")?,
    })
}

fn observe(fm: Farm, ret: Option<Value>) -> Observed {
    let mut o = Observed { ret, rng: Some(fm.rng.s.map(i64::from)), ..Default::default() };
    // a killed growable's net is freed: vanilla's exit snapshot has no node for it
    for (id, g) in fm.growables.iter().filter(|(_, g)| !g.freed) {
        o.nodes.insert(*id, fields::growable_fields(g));
    }
    for (id, p) in &fm.planters {
        o.nodes.insert(*id, fields::planter_fields(p));
    }
    o.statics.insert(QUEUE.into(), Value::from(fm.queue.iter().copied().collect::<Vec<_>>()));
    o.calls = fm.trace.map(|t| t.calls).unwrap_or_default();
    o.this_node = o.nodes.remove(&PRE_SPAWN);
    for c in &mut o.calls {
        c.ent = c.ent.filter(|&e| e != PRE_SPAWN);
        c.args.values_mut().filter(|a| a.as_u64() == Some(PRE_SPAWN)).for_each(|a| *a = Value::Null);
    }
    o
}
