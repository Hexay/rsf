//! `AIInformationZone.GetBestMovePointNear` / `GetBestCoverPoint` and
//! `HumanPathFinder.GetBestRoamPoint` vectors: the zone (`this`, or the path finder's
//! `npc.cachedInfoZone.…`) carries its point arrays, each point's user and parent-active bit, and
//! its grid cells; `CanSeeTarget` and `GetInformationZone` are recorded leaves.

use std::collections::{HashMap, HashSet};

use rsf_ai::math::V3;
use rsf_vectors::check::Observed;
use rsf_vectors::format::Node;
use rsf_vectors::Vector;
use serde_json::Value;

use super::catch;
use super::oracle::Oracle;
use super::value::{f, v3, v3_val};
use super::zone_build::{build, ZoneState};
use crate::draws::{inside_unit_circle, Draws};
use crate::roam_point::{best_roam_point, RoamQuery};
use crate::zone::{best_cover_point, best_move_point_near, CoverQuery, MoveQuery, ZoneHost};

const HUMAN: [&str; 6] = ["HumanNPC", "ScientistNPC", "TunnelDweller", "UnderwaterDweller", "BanditGuard", "GingerbreadNPC"];
const OTHER_PLAYERS: [&str; 4] = ["BasePlayer", "NPCPlayer", "ScarecrowNPC", "NPCShopKeeper"];

struct ZoneVec<'o, 'v> {
    o: &'o mut Oracle<'v>,
    users: HashMap<u64, Option<u64>>,
}

impl ZoneVec<'_, '_> {
    fn ty(&self, id: u64) -> &str {
        self.o.node(id).map_or("", |n| n.ty.as_str())
    }
    fn stat(&self, k: &str) -> Option<&Value> {
        self.o.v.pre.s.get(k)
    }
}

impl Draws for ZoneVec<'_, '_> {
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

impl ZoneHost for ZoneVec<'_, '_> {
    fn position(&mut self, id: u64) -> Option<V3> {
        self.o.position_of(id)
    }
    fn point_user(&mut self, point: u64) -> Option<u64> {
        self.users.get(&point).copied().flatten()
    }
    fn is_player(&mut self, id: u64) -> bool {
        let t = self.ty(id);
        HUMAN.contains(&t) || OTHER_PLAYERS.contains(&t)
    }
    fn is_human_npc(&mut self, id: u64) -> bool {
        HUMAN.contains(&self.ty(id))
    }
    fn can_see_target(&mut self, npc: u64, target: u64, from_offset: V3) -> bool {
        let args = [("entity", Value::from(target)), ("fromOffset", v3_val(from_offset))];
        self.o.leaf("HumanNPC.CanSeeTarget", Some(npc), &args).as_bool().unwrap_or(false)
    }
    fn linecast(&mut self, _a: V3, _b: V3, _mask: i32) -> bool {
        super::host_impl::unrecorded("Physics.Linecast")
    }
    fn ocean_level(&mut self) -> f32 {
        self.stat("WaterSystem.OceanLevel").map_or_else(|| super::host_impl::unrecorded("WaterSystem.OceanLevel"), f)
    }
    fn use_grid(&mut self) -> bool {
        self.stat("ConVar.AI.usegrid").and_then(Value::as_bool).unwrap_or_else(|| super::host_impl::unrecorded("ConVar.AI.usegrid"))
    }
    fn use_simple_los_check(&mut self) -> bool {
        self.stat("AIInformationZone.UseSimpleLOSCheck").and_then(Value::as_bool).unwrap_or(false)
    }
}

fn this_node(v: &Vector, post: bool) -> Option<&Node> {
    let s = if post { &v.post } else { &v.pre };
    s.nodes.iter().find(|n| n.id.is_none())
}

/// A zone field: post's when the call changed it (the path finder's cache refresh), else pre's.
fn field<'a>(v: &'a Vector, k: &str) -> Option<&'a Value> {
    let get = |post| this_node(v, post).and_then(|n| n.v.get(k)).filter(|x| !x.is_null());
    get(true).or_else(|| get(false))
}

/// port: AIInformationZone.GetBestMovePointNear
/// Also `GetBestCoverPoint` and `HumanPathFinder.GetBestRoamPoint`.
pub fn run(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let roam = v.f == "HumanPathFinder.GetBestRoamPoint";
    let prefix = if roam { "npc.cachedInfoZone." } else { "" };
    let zone_key = if roam { "npc.cachedInfoZone" } else { "transform.position" };
    if field(v, zone_key).is_none() && !(roam && v.ret.is_none() && v.calls.is_empty()) {
        return Err("no zone state (pre-npc8 capture)".into());
    }
    let mut o = Oracle::new(v, probed, 0);
    let st: ZoneState = build(&mut o, &|k| field(v, &format!("{prefix}{k}")).cloned(), !roam && v.f.ends_with("CoverPoint"))?;
    let mut zone = st.zone;
    let cached = field(v, "npc.cachedInfoZone").and_then(|z| z.get("iid")).and_then(Value::as_i64);
    let a = |k: &str| v.args.get(k).ok_or_else(|| format!("no arg {k}"));
    let p3 = |k: &str| a(k).ok().and_then(v3).ok_or_else(|| format!("no arg {k}"));
    let id = |k: &str| v.args.get(k).and_then(Value::as_u64);
    let b = |k: &str| v.args.get(k).and_then(Value::as_bool).unwrap_or(false);
    o.trace.enter(&v.f, None, &[]);
    let ret = catch(|| -> Result<Option<u64>, String> {
        let mut h = ZoneVec { o: &mut o, users: st.users };
        Ok(match v.f.as_str() {
            "AIInformationZone.GetBestMovePointNear" => {
                let q = MoveQuery {
                    min_range: f(a("minRange")?),
                    max_range: f(a("maxRange")?),
                    check_los: b("checkLOS"),
                    for_object: id("forObject"),
                    return_closest: b("returnClosest"),
                    return_random: b("returnRandom"),
                };
                let r = best_move_point_near(&mut zone, &mut h, id("targetEntity"), id("fromEntity"), q);
                if q.return_random && r.is_none() && v.ret.as_ref().is_some_and(|x| !x.is_null()) {
                    return Err("returnRandom drew a stale grid slot (buffer unrecorded)".into());
                }
                r
            }
            "AIInformationZone.GetBestCoverPoint" => {
                let q = CoverQuery {
                    min_range: f(a("minRange")?),
                    max_range: f(a("maxRange")?),
                    for_object: id("forObject"),
                    allow_object_to_reuse: b("allowObjectToReuse"),
                };
                best_cover_point(&mut zone, &mut h, p3("currentPosition")?, p3("hideFromPosition")?, q)
            }
            _ => {
                if field(v, "npc.VirtualInfoZone").is_some() {
                    return Err("VirtualInfoZone (its points unrecorded)".into());
                }
                let q = RoamQuery {
                    anchor: p3("anchorPos")?,
                    current: p3("currentPos")?,
                    direction: p3("currentDirection")?,
                    clamp_distance: f(a("anchorClampDistance")?),
                    lookup_max_range: a("lookupMaxRange").map_or(20.0, f),
                };
                let npc = v.calls.first().and_then(|c| c.ent);
                let z = h.o.leaf("HumanNPC.GetInformationZone", npc, &[("pos", v3_val(q.current))]);
                let zid = z.get("iid").and_then(Value::as_i64);
                if zid.is_some() && zid != cached {
                    return Err("GetInformationZone answered a zone other than the cached one".into());
                }
                best_roam_point(zid.map(|_| &mut zone), &mut h, q)
            }
        })
    })??;
    o.trace.exit(None);
    Ok(Observed {
        rng: Some(o.rng_state()),
        ret: Some(o.points.value(ret)),
        calls: std::mem::take(&mut o.trace.calls),
        ..Default::default()
    })
}
