//! World-system ticks whose phase the save does not carry — the `clock` records of `rand.jsonl`
//! (tools/tap ClockTap) — into the pins' `clock_ticks`: per kind, per entity net id (`spoil`: item
//! uid), each tick on the pins' clock in recorded order (rsf_server::clocks). `recorded` tells a
//! capture whose tap had the hooks from an older one (no ticks: ours leaves those clocks alone).

pub mod fish;
pub mod frame_times;
pub mod graze;
pub mod livestock;
mod pre_roll;
pub mod realtime;
mod rt_steps;
mod tick;
mod tod;

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};
pub use rt_steps::rt_steps;
pub use tick::{ClockTicks, Kinds, Tick};
pub use tod::{engine_times, tod_samples, tod_steps, tod_times};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Rec {
    pub t: f64,
    #[serde(default)]
    pub tt: Option<u32>,
    pub clock: String,
    #[serde(default)]
    pub ent: Option<u64>,
    /// A batch of one frame's jobs with one dt (spoil, needs), with `flags` per id (needs).
    #[serde(default)]
    pub ids: Vec<u64>,
    #[serde(default)]
    pub flags: Vec<u8>,
    #[serde(default)]
    pub dt: Option<u32>,
    #[serde(default)]
    pub s0: Option<[u32; 4]>,
    #[serde(default)]
    pub aim0: Option<[u32; 3]>,
    #[serde(default)]
    pub target0: Option<[u32; 3]>,
    #[serde(default)]
    pub fwd: Option<[u32; 3]>,
    #[serde(default)]
    pub target: Option<[u32; 3]>,
    /// gen2_state: the roam's home (`State_Roam.spawnPosition`).
    #[serde(default)]
    pub home: Option<[u32; 3]>,
    /// gen2_state at a mark: the senses' `nextRefreshTime`, `LastTickTime` (f64 bits).
    #[serde(default)]
    pub sense: Option<[u64; 2]>,
    /// gen2_state at a mark: the senses' `Target` (net id, 0 = none) and `lastTargetTime` (f64 bits).
    #[serde(default)]
    pub mark_target: Option<[u64; 2]>,
    /// gen2_state at a mark: the animal's `health` (f32 bits).
    #[serde(default)]
    pub health: Option<u32>,
    /// gen2_state at a mark: the FSM's tick phase and critter checks (tools/tap Gen2PhaseTap.cs).
    #[serde(default)]
    pub fsm: Option<[u64; 2]>,
    #[serde(default)]
    pub interest: Option<u32>,
    /// gen2_state: the agent's `currentSpeed` and `dampVelocity` at the entry (f32 bits; captures
    /// since fix-wolfacq).
    #[serde(default)]
    pub speed: Option<u32>,
    #[serde(default)]
    pub damp: Option<u32>,
    #[serde(default)]
    pub checks: Vec<(String, u32, bool)>,
    #[serde(default)]
    pub max: Option<u32>,
    #[serde(default)]
    pub unsaved: Option<[u32; 3]>,
    /// relations: the player's SteamID (keys its ticks instead of `ent`) and realtime.
    #[serde(default)]
    pub user: Option<u64>,
    #[serde(default)]
    pub rt: Option<u32>,
    /// frames: one run of consecutive frames' `Time.deltaTime` (f32 bits) and realtime bit
    /// deltas after `rt`; subs: the previous call's realtime, the players that passed (realtime.rs).
    #[serde(default)]
    pub dts: Vec<u32>,
    #[serde(default)]
    pub drts: Vec<u32>,
    #[serde(default)]
    pub prev: Option<u32>,
    #[serde(default)]
    pub pass: Vec<u64>,
    /// gather: the admitted players, (SteamID, `lastPlayerTick` f64 bits) (realtime.rs).
    #[serde(default)]
    pub users: Vec<(u64, u64)>,
    #[serde(default)]
    pub f: Option<i64>,
    /// entity_decay: `decayVariance` (f32 bits).
    #[serde(default)]
    pub var: Option<u32>,
    /// herd_state / overgraze (HerdTap): the pose then; herd_state's FSM state; herd_flag's
    /// entity flag and value.
    #[serde(default)]
    pub pos: Option<[u32; 3]>,
    #[serde(default)]
    pub rot: Option<[u32; 3]>,
    /// gen2_state rewritten at a mark (Gen2PhaseTap): the animal's pose then (f32 bits), prefab.
    /// TODO(exact): its `health` too; unread (every pre-window animal so far is at full health).
    #[serde(default)]
    pub mark_pos: Option<[u32; 3]>,
    #[serde(default)]
    pub mark_rot: Option<[u32; 3]>,
    #[serde(default)]
    pub prefab: Option<u32>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub bit: Option<i32>,
    #[serde(default)]
    pub on: Option<bool>,
    /// SeenClockTap: seen's (other SteamID, `lastSeenTime` bits); set_seen's other; save_seen's
    /// reads (bits); until's `RealTimeUntil` target (bits).
    #[serde(default)]
    pub pairs: Vec<[u64; 2]>,
    #[serde(default)]
    pub other: Option<u64>,
    #[serde(default)]
    pub rts: Vec<u32>,
    #[serde(default)]
    pub until: Option<u32>,
    /// BodyTap: body's `bodyRotation` (site in `state`); save_body's rotation, velocities (`on` = asleep).
    #[serde(default)]
    pub q: Option<[u32; 4]>,
    #[serde(default)]
    pub v: Option<[u32; 3]>,
    #[serde(default)]
    pub w: Option<[u32; 3]>,
    /// BodyTap launch: the dropped item's `itemid` (0: a bag or corpse); launch / save_body: the
    /// body's PhysX RigidSim ID.
    #[serde(default)]
    pub item: Option<i32>,
    #[serde(default)]
    pub rid: Option<u32>,
    /// tod_frac: `TOD_Time.timeFraction` (f32 bits) and the `dateTime` its save wrote.
    #[serde(default)]
    pub frac: Option<u32>,
    #[serde(default)]
    pub date: Option<i64>,
    /// livestock_cond: the mark it was written at, `conditionUnsentHealth` bits, `DecayStarted`.
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub unsent: Option<u32>,
    #[serde(default)]
    pub decay: Option<bool>,
    /// overgraze_cell (at a mark, `label`): the GrazedCells key, Count, LastGrazed's Time.time bits.
    #[serde(default)]
    pub cell: Option<[i32; 2]>,
    #[serde(default)]
    pub count: Option<i32>,
    #[serde(default)]
    pub last: Option<u32>,
    /// fish_order (at a mark, `label`): FishLookup.AvailableFish's itemids; `last` is lastShuffle's Time.time.
    #[serde(default)]
    pub fish: Vec<i32>,
    /// fsm_order: the work queue (`default`, `critter`) and its `currentIndex`, `ids` its workList.
    #[serde(default)]
    pub queue: Option<String>,
    #[serde(default)]
    pub at: Option<u32>,
    /// group_order: the network group whose members `ids` lists in slot order, `members` each one's
    /// [prefab id, world position f32 bits] (older captures: none).
    #[serde(default)]
    pub group: Option<u32>,
    #[serde(default)]
    pub members: Vec<[u32; 4]>,
    /// invoke_at: the handler (`default`, `fixed`, `unscaled`), the invoke's `Type.Method`, and
    /// (f32 bits) `initial` when still on addList, its `repeat` and `random`; `at` its due.
    #[serde(default)]
    pub handler: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub initial: Option<u32>,
    #[serde(default)]
    pub repeat: Option<u32>,
    #[serde(default)]
    pub random: Option<u32>,
    /// invoke_at of a NetworkPositionTick: `ticksSinceStopped` and `transform.hasChanged`.
    #[serde(default)]
    pub stopped: Option<u8>,
    #[serde(default)]
    pub changed: Option<bool>,
}

/// The `clock` records of `rand.jsonl` next to `capture`, in file order; empty when there is none.
pub fn load(capture: &str) -> Result<Vec<Rec>, String> {
    let path = Path::new(capture).with_file_name("rand.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.contains("\"clock\""))
        .map(|(i, l)| serde_json::from_str(l).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1)))
        .collect()
}

/// (t, `Time.time`) of every record with a game time, in file order.
pub fn frames(recs: &[Rec]) -> Vec<(f64, f32)> {
    recs.iter().filter_map(|r| Some((r.t, f32::from_bits(r.tt?)))).collect()
}

/// A call's frame time: the latest one recorded by `t` (records are written inside frames).
pub fn time_at(frames: &[(f64, f32)], t: f64) -> Option<f32> {
    frames.iter().filter(|f| f.0 <= t).map(|f| f.1).max_by(f32::total_cmp)
}

/// `turret_send` runs join their turret's `turret` ticks (no `dt`). Every record is kept, before
/// the window's start too: the server drops those its start save holds (by `tt`). Records
/// without `tt` (the first ClockTap) are ignored; `livestock_cond` goes to [`livestock`], `overgraze_cell` to [`graze`], `fish_order` to [`fish`],
/// `terrain` to `terrain_gate`, `subs` to
/// [`realtime`] (not pinned). `frames` runs
/// join into one `frames` list (rsf_server::clocks::frame_dts), each `save_rt` marked with its
/// place in it (`fi`).
pub fn clock_ticks(recs: &[Rec], origin: f64) -> ClockTicks<'_> {
    let starts = start_rewrites(recs, origin);
    let recs: Vec<&Rec> = recs.iter().filter(|r| r.tt.is_some() && !["terrain", "subs", "gather", livestock::KIND, graze::KIND, fish::KIND].contains(&r.clock.as_str())).collect();
    let mut out = Kinds::new();
    let mut frames: Vec<u32> = Vec::new();
    let mut runs: Vec<[u32; 2]> = Vec::new();
    let mut tod_frac: Vec<(u32, i64)> = Vec::new();
    let mut fsm_order = serde_json::Map::new();
    // the window save's invoke phases only (rsf_server item_physics::net_position `animal_tick`)
    let save_tt = recs.iter().filter(|r| r.clock == "invoke_at" && r.t <= origin).map(|r| r.tt).max().flatten();
    let mut invoke_at = serde_json::Map::new();
    // the last dump at or before the start (the start mark's, else the window save's): rsf_server entity::groups::seed_order
    let group_tt = recs.iter().filter(|r| r.clock == "group_order" && r.t <= origin).map(|r| r.tt).max().flatten();
    let mut group_order = serde_json::Map::new();
    let mut group_members = serde_json::Map::new();
    for r in &recs {
        if r.clock == "invoke_at" {
            if let (true, Some(e), Some(m)) = (r.tt == save_tt && r.t <= origin, r.ent, &r.method) {
                let h = r.handler.as_deref().unwrap_or("default");
                invoke_at.insert(format!("{h}/{e}/{m}"), json!({ "at": r.at, "initial": r.initial, "repeat": r.repeat, "random": r.random, "stopped": r.stopped, "changed": r.changed }));
            }
            continue;
        }
        if r.clock == "group_order" {
            if let (true, true, Some(g)) = (r.t <= origin, r.tt == group_tt, r.group) {
                group_order.insert(g.to_string(), json!(r.ids));
                if r.members.len() == r.ids.len() {
                    group_members.insert(g.to_string(), json!(r.members));
                }
            }
            continue;
        }
        if r.clock == "fsm_order" {
            // the window save's, the last before the start (rsf_server animal::brain::queue `seed`)
            if let (true, Some(q)) = (r.t <= origin, &r.queue) {
                fsm_order.insert(q.clone(), json!({ "at": r.at.unwrap_or(0), "ids": r.ids }));
            }
            continue;
        }
        if r.clock == "tod_frac" {
            tod_frac.extend(r.frac.zip(r.date));
            continue;
        }
        if r.clock == "frames" {
            runs.extend(r.tt.map(|tt| [u32::try_from(frames.len()).unwrap_or(u32::MAX), tt]));
            frames.extend(&r.dts);
            continue;
        }
        if r.clock == "frames_pre" {
            continue;
        }
        if r.clock == "seen" {
            join_seen(&mut out, r);
            continue;
        }
        let kind = if r.clock == "turret_send" { "turret" } else { r.clock.as_str() };
        let fi = (kind == "save_rt").then(|| u32::try_from(frames.len()).unwrap_or(u32::MAX));
        let per = out.entry(kind).or_default();
        let t = r.t - origin;
        if let Some(ent) = r.ent.or(r.user) {
            let tick = Tick {
                t,
                tt: r.tt,
                dt: r.dt,
                s0: r.s0,
                aim0: r.aim0,
                target0: r.target0,
                fwd: r.fwd,
                target: r.target,
                home: r.home,
                sense: r.sense,
                mark_target: r.mark_target,
                health: r.health,
                fsm: r.fsm,
                start: starts.contains(&std::ptr::from_ref::<Rec>(*r)),
                mark_pos: r.mark_pos,
                mark_rot: r.mark_rot,
                interest: r.interest,
                speed: r.speed,
                damp: r.damp,
                checks: r.checks.clone(),
                max: r.max,
                unsaved: r.unsaved,
                rt: r.rt,
                fi,
                var: r.var,
                flags: r.flags.first().copied(),
                pos: r.pos,
                rot: r.rot,
                state: r.state.clone(),
                bit: r.bit,
                on: r.on,
                pairs: r.pairs.clone(),
                seen: false,
                other: r.other,
                rts: r.rts.clone(),
                until: r.until,
                q: r.q,
                v: r.v,
                w: r.w,
                item: r.item,
                rid: r.rid,
                after: None,
                ran: None,
            };
            per.entry(ent).or_default().push(tick);
        }
        for (i, id) in r.ids.iter().enumerate() {
            let tick = Tick { t, tt: r.tt, dt: r.dt, flags: r.flags.get(i).copied(), ..Default::default() };
            per.entry(*id).or_default().push(tick);
        }
    }
    let (pre_runs, pre) = pre_roll::runs(&recs);
    let n = u32::try_from(pre.len()).unwrap_or(u32::MAX);
    if n > 0 {
        pre_roll::shift_save_rt(&mut out, n);
        runs = pre_runs.into_iter().chain(runs.into_iter().map(|[at, tt]| [at + n, tt])).collect();
        frames = pre.into_iter().chain(frames).collect();
    }
    let mut v = ClockTicks::new(out);
    if n > 0 {
        v.set("frames_pre", json!(n));
    }
    // An older capture's anchored vehicle decays alone are not the clock hooks.
    v.set("recorded", json!(recs.iter().any(|r| r.clock != crate::decay_ticks::UNTIMED)));
    if !fsm_order.is_empty() {
        v.set("fsm_order", Value::Object(fsm_order));
    }
    if !group_order.is_empty() {
        v.set("group_order", Value::Object(group_order));
    }
    if !group_members.is_empty() {
        v.set("group_members", Value::Object(group_members));
    }
    if !invoke_at.is_empty() {
        v.set("invoke_at", Value::Object(invoke_at));
    }
    if !tod_frac.is_empty() {
        v.set("tod_frac", json!(tod_frac));
    }
    if !frames.is_empty() {
        v.set("frames", json!(frames));
        v.set("frame_runs", json!(runs));
    }
    v
}

/// A `seen` record (UpdateAcquaintancesFor's writes) onto its run: the same player's `relations`
/// tick of that frame, written just before it.
fn join_seen<'a>(out: &mut Kinds<'a>, r: &Rec) {
    let Some(user) = r.user else { return };
    let run = out.get_mut("relations").and_then(|m| m.get_mut(&user)).and_then(|q| q.last_mut());
    if let Some(run) = run.filter(|t| t.tt == r.tt) {
        run.pairs.clone_from(&r.pairs);
        run.seen = true;
    }
}

/// `save_rt` of each replayed player keyed by its SteamID: a player the window created has
/// another net id in ours (`rsf_server::clocks::save_clock::player_save_realtime`).
/// The `gen2_state` rows rewritten at the window's start mark. A rewrite keeps its entry's `t`, so
/// only file order places it: a mark writes its rewrites, then its labelled rows (`label`, a body
/// `mark`), so each rewrite belongs to the next labelled row's mark.
pub(crate) fn start_rewrites(recs: &[Rec], origin: f64) -> std::collections::HashSet<*const Rec> {
    let mut next_mark: Option<f64> = None;
    let mut out = std::collections::HashSet::new();
    for r in recs.iter().rev() {
        if r.label.is_some() || (r.clock == "body" && r.state.as_deref() == Some("mark")) {
            next_mark = Some(r.t);
        } else if r.clock == "gen2_state" && r.mark_pos.is_some() && next_mark.is_some_and(|t| (t - origin).abs() < 1.0) {
            out.insert(std::ptr::from_ref(r));
        }
    }
    out
}

pub fn by_user(save_rt: &Value, own: impl Iterator<Item = (u64, u64)>) -> Value {
    let mut out = serde_json::Map::new();
    for (net, user) in own {
        if let Some(q) = save_rt.get(net.to_string()) {
            out.insert(user.to_string(), q.clone());
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests;
