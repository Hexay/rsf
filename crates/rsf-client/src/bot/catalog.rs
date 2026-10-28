//! The action catalog: (surface entry, precondition on the state model, argument generator).
//! A surface RPC is available when an entity of its handler's class is near (or held, or is us);
//! a class no prefab derives from is a player component (`PlayerInventory`, …) and targets us.

use serde_json::{Value, json};

use super::agent::Bot;
use super::args::{Ctx, generate};
use super::shared::Shared;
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

/// Weight by coverage: never-exercised keys dominate, repeats fade; plus `explore` uniform.
pub fn pick(bot: &mut Bot, cands: &[Candidate]) -> Option<usize> {
    if bot.rng.chance(bot.sh.cfg.explore) {
        return (!cands.is_empty()).then(|| bot.rng.below(cands.len()));
    }
    let weights: Vec<f32> = cands
        .iter()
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
    bot.rng.weighted(&weights)
}

/// Runs a generic surface RPC: pick a target, walk inside its guards, face it, send.
pub async fn run_rpc(bot: &mut Bot, entry: usize, targets: &[Near]) -> Result<()> {
    let e = bot.sh.surface.rpcs[entry].clone();
    let Some(t) = bot.rng.pick(targets).cloned() else { return Ok(()) };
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
        let Some(hit) = super::args::melee_hit(&cx) else { return Ok(()) };
        bot.intent("rpc", &e.key(), args, t.id, 900, |c| c.act(Action::Attack(hit))).await?;
    } else {
        let (id, bytes) = (e.id, enc.bytes);
        bot.intent("rpc", &e.key(), args, t.id, 800, |c| c.rpc(t.id, id, bytes)).await?;
    }
    Ok(())
}

pub async fn run_console(bot: &mut Bot, i: usize) -> Result<()> {
    let c = bot.sh.surface.console[i].clone();
    let mut line = c.name.clone();
    let mut args = Vec::new();
    for a in &c.args {
        let v = match a.to_ascii_lowercase().as_str() {
            "int" | "int32" | "uint" | "uint32" | "uint64" | "ulong" => json!(bot.rng.below(4)),
            "float" | "single" => json!(bot.rng.f32()),
            "bool" | "boolean" => json!(bot.rng.chance(0.5)),
            _ => json!("rsfbot"),
        };
        line += &format!(" {}", v.as_str().map_or_else(|| v.to_string(), str::to_owned));
        args.push(v);
    }
    bot.intent("console", &c.name, Value::Array(args), 0, 600, |cl| cl.console(&line)).await?;
    Ok(())
}
