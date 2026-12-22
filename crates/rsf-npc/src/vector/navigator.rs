//! `BaseNavigator.SetDestination` / `Stop` vectors: `this` = the id-less navigator node (owner =
//! `ent`), the agent's fields under `Agent.*`, its calls answered from the record.
//! Gotcha: a `SamplePosition` hit is an `out` the probe does not record: the one that becomes
//! `Destination` is post's `Destination`, the one PlaceOnNavMesh warps to is `Warp`'s argument.

use std::collections::HashSet;

use rsf_ai::math::V3;
use rsf_vectors::check::Observed;
use rsf_vectors::format::f32_val;
use rsf_vectors::Vector;
use serde_json::{Map, Value};

use super::host_impl::unrecorded;
use super::nav_nodes::{self, Nodes, STACK, TARGET};
use super::oracle::Oracle;
use super::value::{f, v3, v3_val};
use crate::navigator::{AgentHost, Arg, NavConvars, NavType, Navigator};

const AGENT: &str = "Rust.Ai.Gen2.RustNavMeshAgent.";

/// The agent fields the navigator writes, kept beside the oracle.
struct Agent<'o, 'v> {
    o: &'o mut Oracle<'v>,
    enabled: bool,
    stopped: bool,
    avoidance: i64,
    pos: V3,
    /// The pending `SamplePosition` answers, in order (see the module gotcha).
    hits: Vec<V3>,
    /// Nested probed calls entered (their leaves are not direct callees).
    depth: u32,
    /// CalculatePath ran: `path.status` is post's.
    path_written: bool,
    nodes: Nodes,
}

fn nav_v<'a>(v: &'a Vector, post: bool, k: &str) -> Option<&'a Value> {
    let s = if post { &v.post } else { &v.pre };
    s.nodes.iter().find(|n| n.id.is_none()).and_then(|n| n.v.get(k)).filter(|x| !x.is_null())
}

fn navigator(v: &Vector) -> Navigator {
    let g = |k: &str| nav_v(v, false, k);
    let fl = |k: &str| g(k).map_or(0.0, f);
    let b = |k: &str| g(k).and_then(Value::as_bool).unwrap_or(false);
    let s = |k: &str| v.pre.s.get(k).and_then(Value::as_bool);
    let d = NavConvars::default();
    let ty = |k: &str| NavType::from_i32(g(k).and_then(Value::as_i64).unwrap_or(0) as i32);
    Navigator {
        last_set_destination_time: fl("lastSetDestinationTime"),
        paused: b("paused"),
        current_speed_fraction: fl("currentSpeedFraction"),
        destination: g("Destination").and_then(v3).unwrap_or_default(),
        current: ty("CurrentNavigationType"),
        last_used: ty("LastUsedNavigationType"),
        stuck_timer: fl("stuckTimer"),
        stuck_check_position: g("stuckCheckPosition").and_then(v3).unwrap_or_default(),
        stuck_off_navmesh: b("StuckOffNavmesh"),
        can_use_navmesh: b("CanUseNavMesh"),
        can_use_base_nav: b("CanUseBaseNav"),
        can_use_astar: b("CanUseAStar"),
        astar_path: None,
        target_node: None,
        stopping_distance: fl("StoppingDistance"),
        speed_fractions: [fl("FastSpeedFraction"), fl("NormalSpeedFraction"), fl("SlowSpeedFraction"), fl("SlowestSpeedFraction")],
        speed_based_avoidance_priority: b("SpeedBasedAvoidancePriority"),
        cv: NavConvars {
            move_: s("ConVar.AI.move").unwrap_or(d.move_),
            navthink: s("ConVar.AI.navthink").unwrap_or(d.navthink),
            use_unity_navmesh: s("ConVar.AI.useUnityNavmesh").unwrap_or(d.use_unity_navmesh),
            nav_disable: s("Rust.Ai.AiManager.nav_disable").unwrap_or(d.nav_disable),
            sample_navmesh: s("ConVar.AI.setdestinationsamplenavmesh").unwrap_or(d.sample_navmesh),
            use_calculate_path: s("ConVar.AI.usecalculatepath").unwrap_or(d.use_calculate_path),
            set_destination_fallback: s("ConVar.AI.usesetdestinationfallback").unwrap_or(d.set_destination_fallback),
        },
    }
}

fn arg_val(a: Arg) -> Value {
    match a {
        Arg::B(b) => Value::from(b),
        Arg::F(x) => f32_val(x),
        Arg::V(p) => v3_val(p),
        Arg::Node(p) => nav_nodes::val(p),
    }
}

impl AgentHost for Agent<'_, '_> {
    fn time(&self) -> f32 {
        crate::host::Host::time(self.o)
    }
    fn position(&mut self) -> V3 {
        self.pos
    }
    fn set_position(&mut self, p: V3) {
        self.pos = p;
    }
    /// Inside a nested probed call (SetNavMeshEnabled) the record lacks it: the captured NPCs
    /// stay on the navmesh unless post says they got stuck off it.
    fn is_on_navmesh(&mut self) -> bool {
        if self.depth > 0 {
            let stuck = nav_v(self.o.v, true, "StuckOffNavmesh").and_then(Value::as_bool);
            return if stuck == Some(true) { unrecorded("nested isOnNavMesh") } else { true };
        }
        let owner = self.o.owner;
        self.o.leaf("Rust.Ai.Gen2.RustNavMeshAgent.get_isOnNavMesh", Some(owner), &[]).as_bool().unwrap_or(false)
    }
    fn agent_enabled(&mut self) -> bool {
        self.enabled
    }
    fn set_agent_enabled(&mut self, flag: bool) {
        self.enabled = flag;
    }
    fn set_agent_stopped(&mut self, flag: bool) {
        self.stopped = flag;
    }
    /// Probed, never recorded (no-op without `AI.useUnityNavmesh`).
    fn try_enable_internal_unity_agent(&mut self) {}
    fn is_active_and_enabled(&mut self) -> bool {
        self.enabled
    }
    fn sample_position(&mut self, pos: V3, max: f32) -> Option<V3> {
        let owner = self.o.owner;
        let args = [("positionWS", v3_val(pos)), ("maxDistance", f32_val(max))];
        let hit = self.o.leaf("Rust.Ai.Gen2.RustNavMeshAgent.SamplePosition", Some(owner), &args).as_bool().unwrap_or(false);
        hit.then(|| if self.hits.is_empty() { unrecorded("SamplePosition hit") } else { self.hits.remove(0) })
    }
    fn warp(&mut self, pos: V3) {
        let owner = self.o.owner;
        self.o.leaf("Rust.Ai.Gen2.RustNavMeshAgent.Warp", Some(owner), &[("position", v3_val(pos))]);
    }
    fn calculate_path(&mut self, from: V3, to: V3, doors: bool) -> Option<i32> {
        let args = [("sourcePositionWS", v3_val(from)), ("targetPositionWS", v3_val(to)), ("allowNpcDoors", Value::from(doors))];
        let ok = self.o.leaf("Rust.Ai.Gen2.RustNavMeshHelpers.CalculatePath", None, &args).as_bool().unwrap_or(false);
        self.path_written = true;
        let status = nav_v(self.o.v, true, "path.status").or_else(|| nav_v(self.o.v, false, "path.status"));
        ok.then(|| status.and_then(Value::as_i64).unwrap_or_else(|| unrecorded("path.status")) as i32)
    }
    fn set_path(&mut self) -> bool {
        let owner = self.o.owner;
        let ok = self.o.leaf("Rust.Ai.Gen2.RustNavMeshAgent.SetPath", Some(owner), &[]).as_bool().unwrap_or(false);
        // the agent's SetPath / SetDestination clear `_isStopped` on success
        self.stopped &= !ok;
        ok
    }
    fn agent_set_destination(&mut self, pos: V3) -> bool {
        let owner = self.o.owner;
        let args = [("targetPositionWS", v3_val(pos))];
        let ok = self.o.leaf("Rust.Ai.Gen2.RustNavMeshAgent.SetDestination", Some(owner), &args).as_bool().unwrap_or(false);
        self.stopped &= !ok;
        ok
    }
    fn npc_doors_will_open(&mut self) -> bool {
        nav_v(self.o.v, false, "Agent.npcDoorsWillOpen").and_then(Value::as_bool).unwrap_or(true)
    }
    fn set_avoidance_priority(&mut self, p: i32) {
        self.avoidance = i64::from(p);
    }
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        self.o.rng.range_int(min, max)
    }
    /// Inside the float overload's nested call only the start node is asked for, and only
    /// `FindPath` (answered by post's path) reads it.
    fn astar_closest(&mut self, p: V3) -> Option<(usize, V3)> {
        if self.depth > 0 {
            return Some((self.nodes.index(p), p));
        }
        let at = nav_nodes::pos(&self.o.leaf("BasePath.GetClosestToPoint", None, &[("point", v3_val(p))]))?;
        Some((self.nodes.index(at), at))
    }
    /// The path is an `out`: post's stack.
    fn astar_find_path(&mut self, start: usize, goal: usize) -> Option<Vec<usize>> {
        if self.depth == 0 {
            let args = [("start", nav_nodes::val(self.nodes.at(start))), ("goal", nav_nodes::val(self.nodes.at(goal)))];
            if self.o.leaf("AStarPath.FindPath", None, &args) == false {
                return None;
            }
        }
        let post = self.o.v.post.nodes.iter().find(|n| n.id.is_none()).and_then(|n| n.v.get(STACK));
        let mut path = self.nodes.stack(post.or_else(|| nav_v(self.o.v, false, STACK)))?;
        path.reverse();
        Some(path)
    }
    fn begin(&mut self, fname: &'static str, args: &[(&'static str, Arg)]) {
        let owner = self.o.owner;
        let a: Vec<(&str, Value)> = args.iter().map(|&(k, x)| (k, arg_val(x))).collect();
        self.o.trace.enter(fname, Some(owner), &a);
        self.depth += 1;
    }
    fn end(&mut self, ret: Option<bool>) {
        self.depth -= 1;
        self.o.trace.exit(ret.map(Value::from));
    }
}

/// SamplePosition answers in call order: post `Destination` (a sampled SetDestination), then each
/// recorded `Warp` position (PlaceOnNavMesh).
fn hits(v: &Vector) -> Vec<V3> {
    let mut out = Vec::new();
    if v.args.get("navmeshSampleDistance").is_some_and(|x| f(x) > 0.0)
        && let Some(d) = nav_v(v, true, "Destination").and_then(v3)
    {
        out.push(d);
    }
    let warps = v.calls.iter().filter(|c| c.f == format!("{AGENT}Warp"));
    out.extend(warps.filter_map(|c| c.args.get("position").and_then(v3)));
    out
}

/// port: BaseNavigator.Stop
/// Also both `SetDestination` overloads (vector fn `BaseNavigator.SetDestination`).
pub fn run(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let owner = v.ent.ok_or("no owner id")?;
    if v.args.get("speed").is_some_and(|s| !s.is_null()) {
        // Its leaves sit under the float overload's record, which checks the body.
        return Err("NavigationSpeed overload: checked as its float call".into());
    }
    let mut o = Oracle::new(v, probed, owner);
    let mut nav = navigator(v);
    let g = |k: &str| nav_v(v, false, k);
    let pos = g("transform.position").and_then(v3).ok_or("no navigator position")?;
    let enabled = g("Agent.enabled").and_then(Value::as_bool).unwrap_or(false);
    let stopped = g("Agent.isStopped").and_then(Value::as_bool).unwrap_or(false);
    let avoidance = g("Agent.avoidancePriority").and_then(Value::as_i64).unwrap_or(0);
    let hits = hits(v);
    let mut nodes = Nodes::default();
    nav.astar_path = nodes.stack(g(STACK));
    nav.target_node = g(TARGET).and_then(v3).map(|p| nodes.index(p));
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut a = Agent { o: &mut o, enabled, stopped, avoidance, pos, hits, depth: 0, path_written: false, nodes };
        let arg = |k: &str| v.args.get(k);
        let ret = match v.f.as_str() {
            "BaseNavigator.Stop" => {
                a.o.trace.enter(&v.f, Some(owner), &[]);
                nav.stop(&mut a);
                None
            }
            _ if let Some(at) = arg("newTargetNode").and_then(nav_nodes::pos) => {
                a.o.trace.enter(&v.f, Some(owner), &[]);
                let node = a.nodes.index(at);
                Some(nav.set_destination_node(&mut a, node, at, arg("speedFraction").map_or(1.0, f)))
            }
            _ => {
                let p = arg("pos").and_then(v3).unwrap_or_else(|| unrecorded("pos"));
                let interval = arg("updateInterval").map_or(0.0, f);
                let sample = arg("navmeshSampleDistance").map_or(0.0, f);
                a.o.trace.enter(&v.f, Some(owner), &[]);
                Some(nav.set_destination(&mut a, p, arg("speedFraction").map_or(1.0, f), interval, sample))
            }
        };
        a.o.trace.exit(ret.map(Value::from));
        (ret, a.enabled, a.stopped, a.avoidance, a.pos, a.path_written, a.nodes)
    }));
    let (ret, enabled, stopped, avoidance, pos, path_written, nodes) = match run {
        Ok(x) => x,
        Err(e) => {
            return match e.downcast_ref::<String>() {
                Some(m) if m.starts_with(super::UNRECORDED) => Err(m.clone()),
                _ => std::panic::resume_unwind(e),
            };
        }
    };
    let mut m: Map<String, Value> = v.pre.nodes.iter().find(|n| n.id.is_none()).map(|n| n.v.clone()).unwrap_or_default();
    let mut put = |k: &str, x: Value| {
        if m.contains_key(k) {
            m.insert(k.into(), x);
        }
    };
    put("lastSetDestinationTime", f32_val(nav.last_set_destination_time));
    put("paused", Value::from(nav.paused));
    put("currentSpeedFraction", f32_val(nav.current_speed_fraction));
    put("Destination", v3_val(nav.destination));
    put("CurrentNavigationType", Value::from(nav.current as i32));
    put("LastUsedNavigationType", Value::from(nav.last_used as i32));
    put("stuckTimer", f32_val(nav.stuck_timer));
    put("stuckCheckPosition", v3_val(nav.stuck_check_position));
    put("StuckOffNavmesh", Value::from(nav.stuck_off_navmesh));
    put(STACK, nodes.stack_val(nav.astar_path.as_ref()));
    put(TARGET, nav.target_node.map_or(Value::Null, |i| v3_val(nodes.at(i))));
    put("transform.position", v3_val(pos));
    put("Agent.enabled", Value::from(enabled));
    put("Agent.isStopped", Value::from(stopped));
    put("Agent.avoidancePriority", Value::from(avoidance));
    if path_written && let Some(s) = nav_v(v, true, "path.status") {
        put("path.status", s.clone());
    }
    Ok(Observed {
        ret: ret.map(Value::from),
        rng: Some(o.rng_state()),
        calls: std::mem::take(&mut o.trace.calls),
        this_node: Some(m),
        ..Default::default()
    })
}
