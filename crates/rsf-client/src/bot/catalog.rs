//! The action catalog: (surface entry, precondition on the state model, argument generator).
//! A surface RPC is available when an entity of its handler's class is near (or held, or is us);
//! of the classes no prefab derives from, only the player's components target us. A gap group
//! (`gaps.rs`) is a reach step: set up an entity of its class, then a burst of its RPCs.

use serde_json::{Value, json};

use super::agent::Bot;
use super::args::{Ctx, generate};
use super::observe::Outcome;
use super::precond;
use super::shared::Shared;
use super::surface::{RpcEntry, is_melee};
use super::templates::{self, Template};
use super::view::{NEARBY, Near, View};
use crate::action::Action;
use crate::error::Result;

/// Console commands a bot never runs at random: they end the session, wreck the world or the
/// run's setup, or are setup's own. Convar queries (no value) skip only the first five.
const CONSOLE_DENY: [&str; 24] = [
    "quit", "restart", "shutdown", "writecfg", "wipe", "kick", "ban", "stop", "delete", "kill",
    "reset", "clear", "disconnect", "teleport", "spawn", "give", "admin", "owner", "moderator",
    "server.", "god", "noclip", "env.", "debug",
];
/// `BasePlayer` components with RPCs: the rest of the non-entity classes (an AI brain, the old
/// mortar) are on entities the bots cannot target, and sent to us they are only `unhandled`.
const SELF_COMPONENTS: [&str; 2] = ["PlayerInventory", "SteamInventory"];

#[derive(Debug, Clone)]
pub enum Choice {
    Rpc { entry: usize, targets: Vec<Near> },
    Console(usize),
    Template(Template),
    /// A gap group (`Shared::gaps`).
    Reach(usize),
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub choice: Choice,
    /// Surface keys this choice exercises.
    pub keys: Vec<String>,
    /// Its pick weight when not the keys' coverage (a gap group's).
    pub weight: Option<f32>,
}

/// Entities of `e`'s class that can pass its ownership and mount guards (`precond::fits`).
fn targets_for(sh: &Shared, v: &View, e: &RpcEntry) -> Vec<Near> {
    let class = e.ty.as_str();
    if !sh.truth.is_entity_class(class) {
        return if SELF_COMPONENTS.contains(&class) { vec![v.own()] } else { Vec::new() };
    }
    let mut out: Vec<Near> = v.held_of(&sh.truth, class).cloned().collect();
    if out.is_empty() && sh.truth.is(v.own_prefab, class) {
        out.push(v.own());
    }
    out.extend(v.near_of(&sh.truth, class).filter(|n| n.parent != v.own_id).take(4).cloned());
    out.extend(v.globals.iter().filter(|g| sh.truth.is(g.prefab, class)).cloned());
    out.retain(|t| precond::fits(e, &sh.truth, v, t));
    out
}

/// Whether a random pick may run the command: a convar is only queried (no value), so the deny
/// list keeps just its session-ending head for those.
pub fn console_ok(name: &str, admin: bool, var: bool) -> bool {
    match (admin, var) {
        (_, true) => !CONSOLE_DENY[..5].iter().any(|d| name.contains(d)),
        (false, false) => !CONSOLE_DENY.iter().any(|d| name.contains(d)),
        (true, false) => false,
    }
}

pub fn candidates(sh: &Shared, v: &View, me: usize) -> Vec<Candidate> {
    let mut out = Vec::new();
    for (i, e) in sh.surface.rpcs.iter().enumerate().filter(|(_, e)| e.generic()) {
        let targets = targets_for(sh, v, e);
        if !targets.is_empty() {
            out.push(Candidate { choice: Choice::Rpc { entry: i, targets }, keys: vec![e.key()], weight: None });
        }
    }
    for (i, c) in sh.surface.console.iter().enumerate() {
        if console_ok(&c.name, c.admin, c.var) {
            out.push(Candidate { choice: Choice::Console(i), keys: vec![c.name.clone()], weight: None });
        }
    }
    for t in templates::ALL {
        if t.ready(sh, v, me) {
            out.push(Candidate {
                choice: Choice::Template(t),
                keys: t.keys().iter().map(|k| (*k).to_owned()).collect(),
                weight: None,
            });
        }
    }
    let group = sh.group(me);
    for g in 0..sh.gaps.groups.len() {
        let weight = Some(sh.gaps.weight(sh, g, group));
        out.push(Candidate { choice: Choice::Reach(g), keys: sh.gaps.keys(&sh.surface, g), weight });
    }
    out
}

/// Share of picks per kind (rpc, template, console, reach): the surface has ~4x more console
/// commands than RPCs, mostly convars, so per-entry weights alone would drown the RPCs.
pub type Shares = [f32; 4];
pub const AUTO: Shares = [0.35, 0.15, 0.15, 0.35];
/// The `reach` scenario: mostly setups of unexercised classes.
pub const REACH: Shares = [0.15, 0.05, 0.05, 0.75];
/// The `gaps` scenario: only calls vanilla never accepted, on whatever stands near or a setup.
pub const GAPS: Shares = [0.35, 0.0, 0.03, 0.62];

/// The kind shares of `scenario`, and whether it ignores keys vanilla already accepted.
pub fn shares(scenario: &str) -> (Shares, bool) {
    match scenario {
        "reach" => (REACH, false),
        "gaps" => (GAPS, true),
        _ => (AUTO, false),
    }
}

fn kind(c: &Candidate) -> usize {
    match c.choice {
        Choice::Rpc { .. } => 0,
        Choice::Template(_) => 1,
        Choice::Console(_) => 2,
        Choice::Reach(_) => 3,
    }
}

/// A kind by `shares`, then within it: by coverage (never-exercised keys dominate, repeats fade,
/// all but vanish when `focus`) or the candidate's own weight, or uniformly for the `explore`
/// share.
pub fn pick(bot: &mut Bot, cands: &[Candidate], shares: &Shares, focus: bool) -> Option<usize> {
    let present: Vec<f32> = (0..shares.len())
        .map(|k| if cands.iter().any(|c| kind(c) == k) { shares[k] } else { 0.0 })
        .collect();
    let k = bot.rng.weighted(&present)?;
    let idx: Vec<usize> = (0..cands.len()).filter(|i| kind(&cands[*i]) == k).collect();
    if bot.rng.chance(bot.sh.cfg.explore) {
        return Some(idx[bot.rng.below(idx.len())]);
    }
    let weights: Vec<f32> = idx
        .iter()
        .map(|i| &cands[*i])
        .map(|c| {
            if let Some(w) = c.weight {
                return w;
            }
            let w = c
                .keys
                .iter()
                .map(|k| match bot.sh.times_exercised(k) {
                    0 => 8.0,
                    _ if focus => 0.01,
                    n => 1.0 / (1.0 + n as f32).sqrt(),
                })
                .fold(0.0_f32, f32::max);
            if c.keys.is_empty() { 0.3 } else { w }
        })
        .collect();
    bot.rng.weighted(&weights).map(|j| idx[j])
}

/// Share of generic RPCs sent deliberately invalid, so guard failures get exercised too.
const INVALID_SHARE: f32 = 0.05;

/// A deliberately invalid variant of a call: `far` skips the approach (outside the distance
/// guards). Never at another class: vanilla only answers `unhandled`, nothing a port checks.
fn invalid_variant(bot: &mut Bot, e: &RpcEntry, t: &Near) -> Option<(&'static str, Near)> {
    (t.dist > e.reach() && bot.rng.chance(INVALID_SHARE)).then(|| ("invalid_far", t.clone()))
}

/// Runs a generic surface RPC: pick a target, walk inside its guards, face it, send. False when
/// the target could not be made ready (walk stopped short, seat refused): a burst on it stops.
pub async fn run_rpc(bot: &mut Bot, entry: usize, targets: &[Near]) -> Result<bool> {
    let e = bot.sh.surface.rpcs[entry].clone();
    let Some(t) = bot.rng.pick(targets).cloned() else { return Ok(true) };
    if let Some((kind, t)) = invalid_variant(bot, &e, &t) {
        return send_invalid(bot, &e, kind, &t).await.map(|()| true);
    }
    let Some(ready) = prepare(bot, &e, &t).await? else { return Ok(false) };
    let r = send(bot, &e, &t).await;
    if let Some(s) = ready.seat {
        precond::dismount_from(bot, s).await?;
    }
    r.map(|()| true)
}

/// A call's target made ready; leave `seat` after the call.
pub struct Ready {
    pub seat: Option<u64>,
}

/// Holds `t`'s item when it is a held entity, sits on its mountable when the guards want it,
/// walks inside its reach and faces it; `None` when that failed.
pub async fn prepare(bot: &mut Bot, e: &RpcEntry, t: &Near) -> Result<Option<Ready>> {
    let v = bot.view();
    let held = v.items.iter().find(|i| i.entity == t.id && t.id != 0).copied();
    if let Some(h) = held
        && v.active_item != h.uid
    {
        bot.client()?.act(Action::Hold(h.uid))?;
        bot.idle(1200).await?;
    }
    let global = v.globals.iter().any(|g| g.id == t.id);
    let world = t.id != v.own_id && held.is_none() && t.parent != v.own_id && !global;
    let seated = precond::needs_mount(e, &v, t);
    let seat = if seated { precond::mount(bot, t).await? } else { None };
    if seated && seat.is_none() {
        bot.note("setup", &e.key(), json!("not mounted"), &Outcome::failed("not mounted"));
        return Ok(None);
    }
    let reach = e.reach();
    if world && !seated && t.dist > reach * 0.8 && t.dist < NEARBY && !bot.go_to(&t.pos, (reach * 0.6).max(1.0)).await? {
        return Ok(None);
    }
    if world {
        bot.face(&rsf_net::Vector3 { y: t.pos.y + 0.5, ..t.pos.clone() })?;
    }
    Ok(Some(Ready { seat }))
}

/// Settle cap of a generic RPC, ms: vanilla answers on loopback within a frame or two.
const RPC_SETTLE: u64 = 500;

/// Builds `e`'s arguments against `t` (a melee swing aims at the nearest hittable) and sends it;
/// nothing when `t` is gone (demolished, picked up: vanilla answers `no-entity`).
async fn send(bot: &mut Bot, e: &RpcEntry, t: &Near) -> Result<()> {
    let v = bot.view();
    let present = t.id == v.own_id || v.near.iter().chain(&v.globals).any(|n| n.id == t.id);
    if !present {
        return Ok(());
    }
    let melee = e.proto.as_deref().is_some_and(is_melee);
    let aim = if melee { super::templates::nearest_hittable(bot, &v) } else { Some(t.clone()) };
    if melee && let Some(a) = &aim && a.dist > 2.0 {
        bot.go_to(&a.pos, 1.5).await?;
    }
    let v = bot.view();
    let pose = aim.as_ref().and_then(|a| bot.client().ok()?.cache.get(a.id).cloned());
    let cx = Ctx { view: &v, target: Some(t), aim: aim.as_ref(), aim_pose: pose.as_ref() };
    let Some(enc) = generate(e, &cx, &mut bot.rng) else { return Ok(()) };
    let args = Value::Array(enc.json);
    if melee {
        let Some(pa) = super::args::melee_attack(&cx) else { return Ok(()) };
        bot.intent("rpc", &e.key(), args, t.id, 900, |c| c.attack_with(t.id, &pa)).await?;
    } else {
        let (id, bytes) = (e.id, enc.bytes);
        bot.intent("rpc", &e.key(), args, t.id, RPC_SETTLE, |c| c.rpc(t.id, id, bytes)).await?;
    }
    Ok(())
}

/// Sends `e` to `t` as is: no approach, no item swap.
async fn send_invalid(bot: &mut Bot, e: &RpcEntry, kind: &str, t: &Near) -> Result<()> {
    let v = bot.view();
    let cx = Ctx { view: &v, target: Some(t), aim: Some(t), aim_pose: None };
    let Some(enc) = generate(e, &cx, &mut bot.rng) else { return Ok(()) };
    let args = json!({"target": t.id, "dist": t.dist, "args": enc.json});
    let (id, bytes, target) = (e.id, enc.bytes, t.id);
    bot.intent(kind, &e.key(), args, target, RPC_SETTLE, |c| c.rpc(target, id, bytes)).await?;
    Ok(())
}

pub async fn run_console(bot: &mut Bot, i: usize) -> Result<()> {
    let c = bot.sh.surface.console[i].clone();
    let mut line = c.name.clone();
    let mut args = Vec::new();
    let v = bot.view();
    let values = if c.var { &[][..] } else { &c.args[..] };
    for a in values {
        let v = match a.to_ascii_lowercase().as_str() {
            "int" | "int32" | "uint" | "uint32" | "long" => json!(bot.rng.below(4)),
            "float" | "single" => json!(bot.rng.f32()),
            "bool" | "boolean" => json!(bot.rng.chance(0.5)),
            "player" | "ulong" | "uint64" => json!(bot.userid.to_string()),
            "entityid" => json!(bot.rng.pick(&v.near).map_or(0, |n| n.id).to_string()),
            "itemid" => json!(bot.rng.pick(&v.items).map_or(0, |i| i.uid).to_string()),
            "vector3" => json!(format!("{},{},{}", v.pos.x, v.pos.y, v.pos.z)),
            _ => json!("rsfbot"),
        };
        line += &format!(" {}", v.as_str().map_or_else(|| v.to_string(), str::to_owned));
        args.push(v);
    }
    bot.intent("console", &c.name, Value::Array(args), 0, 600, |cl| cl.console(&line)).await?;
    Ok(())
}
