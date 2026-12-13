//! The rsf-vectors `Port` for this crate: a vector's `pre` → an `Io`, the named fn, `Io` → observed.

mod biofuel;
mod calls;
pub mod climate;
mod device;
mod device_calls;
mod fluid;
mod fluid_env;
mod jobs;
mod kinetic;
pub mod powergrid;
mod queued;
pub mod queues;
mod classes;
pub mod fields;
mod world;

use std::collections::HashSet;

use rsf_vectors::check::{Observed, Port};
use rsf_vectors::format::f32_of;
use rsf_vectors::{Trace, Vector};
use serde_json::{Map, Value};

use crate::graph::{BUSY, Convars, Io, OPEN};
use crate::kind::{self, Kind};
use crate::rng::UnityRandom;

pub struct IoPort;

/// Vanilla fields the port does not model (no server logic reads them).
/// `_cacheTime` / `_lastSentTime`: AppIOEntity's privilege cache and SmartAlarm's push throttle,
/// read only for app notifications (not ported).
const IGNORED: &[&str] = &["<lastUsedPlayer>k__BackingField", "lastResetIndex", "_cacheTime", "_lastSentTime"];

impl Port for IoPort {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        run_with(v, probed, calls::get(&v.f).or_else(|| device_calls::get(&v.f)), jobs::get(&v.f))
    }

    fn ignored(&self, ty: &str, field: &str) -> bool {
        // the gearbox's inventory is the host's (used-up gears linger at amount 0 until DoRemoves)
        // so are the fuel generator's and the SAM's (pendingFuel's drop checks the burn)
        let host_inventory = matches!(ty, "ItemRestrictedWheelSwitch" | "FuelGenerator" | "SamSite");
        // DoSplash's cache refresh moves its trigger: the host's (`Env::splash_candidates`, server io/splash.rs)
        let host_trigger = ty == "Sprinkler" && field.starts_with("DynamicObjectsTrigger.transform.");
        IGNORED.contains(&field) || (host_inventory && field.starts_with("inventory.")) || ty == "ElectricOven" || host_trigger
    }

    fn unordered_calls(&self, f: &str) -> bool {
        // sums over a HashSet<(IOEntity, int)>
        f == "ElectricBattery.GetDrain"
    }

    fn normalize_static(&self, key: &str, v: &Value) -> Value {
        world::normalize(key, v)
    }

    fn normalize_field(&self, _ty: &str, field: &str, v: &Value) -> Value {
        classes::normalize(field, v)
    }
}

pub use calls::Call;

/// A port panic the harness reports as a skip, not a crash: an unported kind, or (emit pilot) an
/// unbound member or a `todo!("emit: …")`.
fn skipped_panic(s: &str) -> bool {
    s.starts_with(kind::UNPORTED) || s.starts_with("emit-unbound: ") || s.starts_with("not yet implemented: emit: ")
}

/// [`IoPort::run`] with the fn to run given: the hand port's, or another binding of the same name (crate::emit).
pub fn run_with(v: &Vector, probed: &HashSet<String>, call: Option<Call>, job: Option<jobs::Job>) -> Option<Result<Observed, String>> {
    if call.is_none() && job.is_none() {
        return None;
    }
    Some(build(v).and_then(|mut io| {
        io.trace = Some(Trace::new(probed));
        io.door_finds = Some(v.calls.iter().filter(|c| c.f == "DoorManipulator.FindDoor").map(|c| c.ret.as_ref().and_then(Value::as_u64)).collect());
        let run = |io: &mut Io| match (call, job) {
            (Some(call), _) => call(io, v.ent, &v.args),
            (_, Some(job)) => {
                let id = v.ent.filter(|e| io.nodes.contains_key(e)).ok_or("no `this` node")?;
                let mut env = jobs::VectorEnv::new(v);
                // `cachedSplashables` isn't encodable: a cache kept from before is the first pass's targets
                if let Some(crate::kind::Kind::Sprinkler(s)) = io.nodes.get_mut(&id).map(|n| &mut n.kind) {
                    for w in &env.fluid.wanted {
                        if !s.cached.contains(w) {
                            s.cached.push(*w);
                        }
                    }
                }
                Ok(job(io, &mut env, id))
            }
            _ => unreachable!(),
        };
        let pre_open = door_open(&io);
        let ret = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut io)))
            .unwrap_or_else(|p| match p.downcast_ref::<String>().map(String::as_str).or_else(|| p.downcast_ref::<&str>().copied()) {
                Some(s) if skipped_panic(s) => Err(s.to_string()),
                _ => std::panic::resume_unwind(p),
            })?;
        start_door_animators(&mut io, &pre_open);
        biofuel::queue_sync_vars(&mut io);
        Ok(observe(io, ret))
    }))
}

/// A node's kind; a subclass without a kind of its own runs its base's (the overrides it has: see `turret`,
/// [`kind::INHERITS`]).
fn kind_of(ty: &str) -> Option<Kind> {
    match ty {
        "Door" => Some(Kind::Plain { consumption: 0 }),
        "NPCAutoTurret" => kind::of_type("AutoTurret"),
        "InvisibleVendingMachine" => kind::of_type("NPCVendingMachine"),
        _ => kind::of_type(ty),
    }
}

fn build(v: &Vector) -> Result<Io, String> {
    let pre = &v.pre;
    if pre.nodes.len() >= 64 {
        return Err("graph at the probe's node cap".into());
    }
    let mut io = Io::default();
    if let Some(c) = &pre.clk {
        io.clock.time = f32_of(&c.0).ok_or("clock")?;
        io.clock.realtime = f32_of(&c.1).ok_or("clock")?;
        io.clock.frame = c.2 as i32;
        io.clock.delta = pre.s.get("UnityEngine.Time.deltaTime").and_then(f32_of).unwrap_or(0.0);
    }
    if let Some(r) = pre.rng {
        io.rng = UnityRandom { s: r.map(|x| x as u32) };
    }
    io.conv = convars(&pre.s);
    io.world = world::read(&pre.s);
    for n in &pre.nodes {
        // a destroyed node's net is freed: `IsValid` and every uid lookup miss it, so the graph runs without it
        let Some(id) = n.id else {
            if n.v.get("IsDestroyed").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            return Err("node without a net id".into());
        };
        let kind = kind_of(&n.ty).unwrap_or_else(|| Kind::Unported(n.ty.clone()));
        let int = |k: &str| n.v.get(k).and_then(Value::as_i64).unwrap_or(0);
        // below its stage and off without the grid, a generator gives 0 whatever `Powergrid.enabled` is
        if let Kind::Generator(_) = kind
            && int("requiredPowergridStage") > 0
            && (int("currentPowergridStage") >= int("requiredPowergridStage") || int("ifPowergridDisabled") != 0)
            && !pre.s.contains_key("Powergrid.enabled")
        {
            return Err("powergrid state not recorded".into());
        }
        io.nodes.insert(id, fields::node(id, &n.ty, kind, &n.v)?);
        for name in n.inv.iter().flatten() {
            io.invokes.seed(id, name);
        }
    }
    device_calls::link_parents(&mut io, &pre.nodes);
    // captures before io-broadcast don't record the broadcasters: the tanks among the nodes, in id order
    if !pre.s.contains_key(world::BROADCASTERS) {
        io.world.treatment_tanks = io.nodes.iter().filter(|(_, n)| matches!(n.kind, Kind::Tank(_))).map(|(&id, _)| id).collect();
    }
    if let Some(q) = pre.s.get(queues::PATH) {
        queues::set(&mut io, q)?;
    }
    Ok(io)
}

fn door_open(io: &Io) -> Vec<(u64, bool)> {
    io.nodes.values().filter(|n| n.ty == "Door").map(|n| (n.id, n.has(OPEN))).collect()
}

/// The host's door reaction to its `Open` flip (`rsf_deploy::doors::open::update_animation_parameters`):
/// an idle door's animator starts, `Busy` on.
fn start_door_animators(io: &mut Io, pre: &[(u64, bool)]) {
    for &(id, open) in pre {
        if io.nodes.get(&id).is_some_and(|n| n.has(OPEN) != open) {
            io.m(id).set(BUSY, true);
        }
    }
}

fn convars(s: &Map<String, Value>) -> Convars {
    let mut c = Convars::default();
    if let Some(x) = s.get("IOEntity.responsetime").and_then(f32_of) {
        c.responsetime = x;
    }
    if let Some(x) = s.get("IOEntity.backtracking").and_then(Value::as_i64) {
        c.backtracking = x as i32;
    }
    c.infinite_power = s.get("IOEntity._infinitePower").and_then(Value::as_bool).unwrap_or(false);
    c.water_leave_behind = s.get("ConVar.Server.waterContainersLeaveWaterBehind").and_then(Value::as_bool).unwrap_or(false);
    // `Powergrid.enabled && PowergridManager.ServerInstance != null` (null → no isSpawned)
    c.powergrid = s.get("Powergrid.enabled").and_then(Value::as_bool).unwrap_or(false)
        && s.get("PowergridManager.ServerInstance.isSpawned").is_some_and(|v| !v.is_null());
    let budgets = ["LowPriority", "HighPriority", "Fluid", "Kinetic", "Generic", "Industrial"];
    for (i, b) in budgets.iter().enumerate() {
        let key = if i < 2 { format!("IOEntity.frameBudgetElectric{b}Ms") } else { format!("IOEntity.frameBudget{b}Ms") };
        if let Some(x) = s.get(&key).and_then(f32_of) {
            c.budgets[i] = x;
        }
    }
    c
}

fn observe(io: Io, ret: Option<Value>) -> Observed {
    let mut o = Observed { ret, rng: Some(io.rng.s.map(i64::from)), ..Default::default() };
    // an electric furnace's oven cooks on the host (`cable::OVEN_START` / `OVEN_STOP`)
    for (id, n) in io.nodes.iter().filter(|(_, n)| n.ty != "ElectricOven") {
        o.nodes.insert(*id, fields::fields(n));
        if n.ty != "Door" {
            o.inv.insert(*id, io.invokes.names(*id));
        }
    }
    o.statics.insert(queues::PATH.into(), queues::read(&io));
    world::write(&io.world, &mut o.statics);
    o.calls = io.trace.map(|t| t.calls).unwrap_or_default();
    o
}
