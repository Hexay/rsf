//! `BasePathFinder` vectors: GetRandomPositionAround (args + Random), and the roam / flee pickers
//! over the navigator's recorded leaves (`navigator.transform.position` / `fleeFrom.…` are watch
//! args). GetNearestNavmeshPosition's `out position` is the `position` arg of the predicate the
//! record shows next.

use std::collections::HashSet;

use rsf_ai::math::V3;
use rsf_vectors::check::Observed;
use rsf_vectors::Vector;
use serde_json::Value;

use super::oracle::Oracle;
use super::value::{f, v3, v3_val};
use super::{catch, UNRECORDED};
use crate::draws::{inside_unit_circle, Draws};
use crate::path_finder::{self, PathHost};

const NEAREST: &str = "BaseNavigator.GetNearestNavmeshPosition";

struct PathVec<'o, 'v> {
    o: &'o mut Oracle<'v>,
    nav_ent: Option<u64>,
}

impl Draws for PathVec<'_, '_> {
    fn range(&mut self, _site: &'static str, min: f32, max: f32) -> f32 {
        self.o.rng.range(min, max)
    }
    fn range_int(&mut self, _site: &'static str, min: i32, max: i32) -> i32 {
        self.o.rng.range_int(min, max)
    }
    fn inside_unit_circle(&mut self, _site: &'static str) -> (f32, f32) {
        inside_unit_circle(&mut self.o.rng)
    }
}

impl PathVec<'_, '_> {
    fn arg_v3(&self, k: &str) -> V3 {
        self.o.v.args.get(k).and_then(v3).unwrap_or_else(|| std::panic::panic_any(format!("{UNRECORDED}{k}")))
    }

    fn predicate(&mut self, fname: &'static str, arg: &str, p: V3) -> bool {
        let ent = self.nav_ent;
        self.o.leaf(fname, ent, &[(arg, v3_val(p))]).as_bool().unwrap_or(false)
    }
}

impl PathHost for PathVec<'_, '_> {
    fn navigator_position(&mut self) -> V3 {
        self.arg_v3("navigator.transform.position")
    }
    fn position(&mut self, _id: u64) -> Option<V3> {
        self.o.v.args.get("fleeFrom.transform.position").and_then(v3)
    }
    fn nearest_navmesh_position(&mut self, target: V3, max_range: f32) -> Option<V3> {
        let at = self.o.trace.calls.len();
        let ent = self.nav_ent;
        let hit = self.o.leaf(NEAREST, ent, &[("target", v3_val(target)), ("maxRange", Oracle::f_arg(max_range))]);
        if hit.as_bool() != Some(true) {
            return None;
        }
        let next = self.o.v.calls.get(at + 1).ok_or(()).and_then(|c| c.args.get("position").or(c.args.get("pos")).and_then(v3).ok_or(()));
        Some(next.unwrap_or_else(|_| std::panic::panic_any(format!("{UNRECORDED}out position"))))
    }
    fn is_position_a_biome_requirement(&mut self, p: V3) -> bool {
        self.predicate("BaseNavigator.IsPositionABiomeRequirement", "position", p)
    }
    fn is_acceptable_water_depth(&mut self, p: V3) -> bool {
        self.predicate("BaseNavigator.IsAcceptableWaterDepth", "pos", p)
    }
    fn is_position_prevent_topology(&mut self, p: V3) -> bool {
        self.predicate("BaseNavigator.IsPositionPreventTopology", "position", p)
    }
    fn is_position_a_biome_preference(&mut self, p: V3) -> bool {
        self.predicate("BaseNavigator.IsPositionABiomePreference", "position", p)
    }
    fn is_position_a_topology_preference(&mut self, p: V3) -> bool {
        self.predicate("BaseNavigator.IsPositionATopologyPreference", "position", p)
    }
}

/// port: BasePathFinder.GetRandomPositionAround
/// Also GetBestRoamPosition / GetBestRoamPositionFromAnchor / GetBestFleePosition.
pub fn run(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let mut o = Oracle::new(v, probed, 0);
    let a = |k: &str| v.args.get(k).ok_or_else(|| format!("no arg {k}"));
    let nav_ent = v.calls.first().and_then(|c| c.ent);
    o.trace.enter(&v.f, None, &[]);
    let ret = catch(|| {
        let mut h = PathVec { o: &mut o, nav_ent };
        let fname = v.f.rsplit('.').next().unwrap_or_default();
        if fname != "GetRandomPositionAround" && !v.args.contains_key("navigator.transform.position") {
            return Err("no navigator position (pre-npc8 capture)".into());
        }
        Ok(match fname {
            "GetRandomPositionAround" => {
                let p = a("position").ok().and_then(v3).ok_or("position")?;
                v3_val(path_finder::random_position_around(&mut h, p, f(a("minDistFrom")?), f(a("maxDistFrom")?)))
            }
            "GetBestRoamPosition" | "GetBestRoamPositionFromAnchor" => {
                let anchor = a("anchorPos").ok().and_then(v3).ok_or("anchorPos")?;
                let fallback = a("fallbackPos").ok().and_then(v3).ok_or("fallbackPos")?;
                let (min, max) = (f(a("minRange")?), f(a("maxRange")?));
                let p = if fname == "GetBestRoamPosition" {
                    path_finder::best_roam_position(&mut h, anchor, fallback, min, max)
                } else {
                    path_finder::best_roam_position_from_anchor(&mut h, anchor, fallback, min, max)
                };
                v3_val(p)
            }
            "GetBestFleePosition" => {
                let from = v.args.get("fleeFrom").and_then(Value::as_u64);
                Value::Bool(path_finder::best_flee_position(&mut h, from, f(a("minRange")?), f(a("maxRange")?)).is_ok())
            }
            _ => return Err(format!("{} not ported", v.f)),
        })
    })??;
    o.trace.exit(None);
    Ok(Observed { rng: Some(o.rng_state()), ret: Some(ret), calls: std::mem::take(&mut o.trace.calls), ..Default::default() })
}
