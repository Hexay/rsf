//! The action catalog: (surface entry, precondition on the state model, argument generator).
//! A surface RPC is available when an entity of its handler's class is near (or held, or is us);
//! a class no prefab derives from is a player component (`PlayerInventory`, …) and targets us.

use serde_json::{Value, json};

use super::agent::Bot;
use super::args::{Ctx, generate};
use super::shared::Shared;
use super::surface::RpcEntry;
use super::templates::{self, Template};
use super::view::{NEARBY, Near, View};
use crate::action::Action;
use crate::error::Result;

/// Entries whose arguments only a template can build (structured protos, multi-step state).
const TEMPLATE_ONLY: [&str; 4] = ["DoPlace", "CLProject", "OnProjectileAttack", "DoDeploy"];
/// Console commands a bot never runs at random: they end the session, wreck the world or the
/// run's setup, or are setup's own.
const CONSOLE_DENY: [&str; 24] = [
    "quit", "restart", "shutdown", "kick", "ban", "stop", "writecfg", "delete", "kill", "wipe",
    "reset", "clear", "disconnect", "teleport", "spawn", "give", "admin", "owner", "moderator",
    "server.", "god", "noclip", "env.", "debug",
];

#[derive(Debug, Clone)]
pub enum Choice {
    Rpc { entry: usize, targets: Vec<Near> },
    Console(usize),
    Template(Template),
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub choice: Choice,
    /// Surface keys this choice exercises.
    pub keys: Vec<String>,
}

/// The only proto a generic entry can build: a melee `PlayerAttack`.
fn is_melee(proto: &str) -> bool {
    proto.rsplit('.').next() == Some("PlayerAttack")
}

fn targets_for(sh: &Shared, v: &View, class: &str) -> Vec<Near> {
    if !sh.truth.is_entity_class(class) {
        return vec![v.own()];
    }
    let mut out: Vec<Near> = v.held_of(&sh.truth, class).cloned().collect();
    if out.is_empty() && sh.truth.is(v.own_prefab, class) {
        out.push(v.own());
    }
    out.extend(v.near_of(&sh.truth, class).filter(|n| n.parent != v.own_id).take(4).cloned());
    out
}

pub fn candidates(sh: &Shared, v: &View, me: usize) -> Vec<Candidate> {
    let mut out = Vec::new();
    for (i, e) in sh.surface.rpcs.iter().enumerate() {
        if TEMPLATE_ONLY.contains(&e.name.as_str()) {
            continue;
        }
        if e.proto.as_deref().is_some_and(|p| !is_melee(p)) {
            continue;
        }
        let targets = targets_for(sh, v, &e.ty);
        if !targets.is_empty() {
            out.push(Candidate { choice: Choice::Rpc { entry: i, targets }, keys: vec![e.key()] });
        }
    }
    for (i, c) in sh.surface.console.iter().enumerate() {
        if !c.admin && !CONSOLE_DENY.iter().any(|d| c.name.contains(d)) {
            out.push(Candidate { choice: Choice::Console(i), keys: vec![c.name.clone()] });
        }
    }
    for t in templates::ALL {
        if t.ready(sh, v, me) {
            out.push(Candidate {
                choice: Choice::Template(t),
                keys: t.keys().iter().map(|k| (*k).to_owned()).collect(),
            });
        }
    }
    out
}

/// Share of picks per kind (rpc, template, console): the surface has ~4x more console commands
/// than RPCs, mostly convars, so per-entry weights alone would drown the RPCs.
const KIND_SHARE: [f32; 3] = [0.55, 0.3, 0.15];

fn kind(c: &Candidate) -> usize {
    match c.choice {
        Choice::Rpc { .. } => 0,
        Choice::Template(_) => 1,
        Choice::Console(_) => 2,
    }
}

/// A kind by [`KIND_SHARE`], then within it: by coverage (never-exercised keys dominate,
/// repeats fade), or uniformly for the `explore` share.
pub fn pick(bot: &mut Bot, cands: &[Candidate]) -> Option<usize> {
    let present: Vec<f32> = (0..3)
        .map(|k| if cands.iter().any(|c| kind(c) == k) { KIND_SHARE[k] } else { 0.0 })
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
            let w = c
                .keys
                .iter()
                .map(|k| match bot.sh.times_exercised(k) {
                    0 => 8.0,
                    n => 1.0 / (1.0 + n as f32).sqrt(),
                })
                .fold(0.0_f32, f32::max);
            if c.keys.is_empty() { 0.3 } else { w }
        })
        .collect();
    bot.rng.weighted(&weights).map(|j| idx[j])
}

/// Share of generic RPCs sent deliberately invalid, so guard failures get exercised too.
const INVALID_SHARE: f32 = 0.1;

/// A deliberately invalid variant of a call: `far` skips the approach (outside the distance
/// guards), `wrong` aims it at a nearby entity of another class.
fn invalid_variant(bot: &mut Bot, e: &RpcEntry, t: &Near) -> Option<(&'static str, Near)> {
    if !bot.rng.chance(INVALID_SHARE) {
        return None;
    }
    let v = bot.view();
    if bot.rng.chance(0.5) && t.dist > e.reach() {
        return Some(("invalid_far", t.clone()));
    }
    let wrong: Vec<Near> = v
        .near
        .iter()
        .filter(|n| n.parent == 0 && !bot.sh.truth.is(n.prefab, &e.ty))
        .take(8)
        .cloned()
        .collect();
    bot.rng.pick(&wrong).map(|n| ("invalid_wrong", n.clone()))
}

/// Runs a generic surface RPC: pick a target, walk inside its guards, face it, send.
pub async fn run_rpc(bot: &mut Bot, entry: usize, targets: &[Near]) -> Result<()> {
    let e = bot.sh.surface.rpcs[entry].clone();
    let Some(t) = bot.rng.pick(targets).cloned() else { return Ok(()) };
    if let Some((kind, t)) = invalid_variant(bot, &e, &t) {
        return send_invalid(bot, &e, kind, &t).await;
    }
    let v = bot.view();
    let held = v.items.iter().find(|i| i.entity == t.id && t.id != 0).copied();
    if let Some(h) = held
        && v.active_item != h.uid
    {
        bot.client()?.act(Action::Hold(h.uid))?;
        bot.idle(1200).await?;
    }
    let world = t.id != v.own_id && held.is_none() && t.parent != v.own_id;
    let reach = e.reach();
    if world && t.dist > reach * 0.8 && t.dist < NEARBY && !bot.walk_to(&t.pos, (reach * 0.6).max(1.0)).await? {
        return Ok(());
    }
    if world {
        bot.face(&rsf_net::Vector3 { y: t.pos.y + 0.5, ..t.pos.clone() })?;
    }
    let v = bot.view();
    let melee = e.proto.as_deref().is_some_and(is_melee);
    let aim = if melee { super::templates::nearest_hittable(bot, &v) } else { Some(t.clone()) };
    if melee && let Some(a) = &aim && a.dist > 2.0 {
        bot.walk_to(&a.pos, 1.5).await?;
    }
    let v = bot.view();
    let pose = aim.as_ref().and_then(|a| bot.client().ok()?.cache.get(a.id).cloned());
    let cx = Ctx { view: &v, target: Some(&t), aim: aim.as_ref(), aim_pose: pose.as_ref() };
    let Some(enc) = generate(&e, &cx, &mut bot.rng) else { return Ok(()) };
    let args = Value::Array(enc.json);
    if melee {
        let Some(pa) = super::args::melee_attack(&cx) else { return Ok(()) };
        bot.intent("rpc", &e.key(), args, t.id, 900, |c| c.attack_with(t.id, &pa)).await?;
    } else {
        let (id, bytes) = (e.id, enc.bytes);
        bot.intent("rpc", &e.key(), args, t.id, 800, |c| c.rpc(t.id, id, bytes)).await?;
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
    bot.intent(kind, &e.key(), args, target, 800, |c| c.rpc(target, id, bytes)).await?;
    Ok(())
}

pub async fn run_console(bot: &mut Bot, i: usize) -> Result<()> {
    let c = bot.sh.surface.console[i].clone();
    let mut line = c.name.clone();
    let mut args = Vec::new();
    let v = bot.view();
    for a in &c.args {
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
