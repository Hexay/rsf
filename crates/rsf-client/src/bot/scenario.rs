//! One bot's life: join, admin setup (rally, kit), then the coverage-guided loop until the
//! deadline — re-joining after a kick, respawning after a death, standing still when held.

use std::time::Instant;

use serde_json::{Value, json};
use tracing::warn;

use super::agent::Bot;
use super::catalog::{self, Choice};
use super::observe::Outcome;
use super::steps::item;
use super::templates::Template;
use crate::error::Result;

/// What every bot is given at setup (itemid, amount).
const KIT: [(i32, i32); 12] = [
    (item::BOX, 3),
    (item::CODE_LOCK, 2),
    (item::HATCHET, 1),
    (item::HAMMER, 1),
    (item::SPEAR, 1),
    (item::WOOD, 1000),
    (item::STONES, 300),
    (item::CLOTH, 40),
    (item::BANDAGE, 3),
    (item::SYRINGE, 2),
    (item::REVOLVER, 1),
    (item::PISTOL_AMMO, 30),
];
/// Bots wander inside this radius of the rally point.
const ROAM: f32 = 12.0;
/// Share of steps spent walking somewhere near the rally instead of acting.
const ROAM_SHARE: f32 = 0.06;
/// In a template's scenario, the share of steps that run it (when it is ready); the rest pick
/// as `auto` does, so no scenario spends its time on one flow.
const THEME_SHARE: f32 = 0.5;

pub async fn run_bot(mut bot: Bot, deadline: Instant) {
    let mut joins = 0;
    while Instant::now() < deadline {
        if !bot.connected() {
            joins += 1;
            if joins > 5 {
                warn!(bot = bot.idx, "giving up after 5 joins");
                break;
            }
            if let Err(e) = join(&mut bot).await {
                bot.note("setup", "join", Value::Null, &Outcome::failed(e.to_string()));
            }
            continue;
        }
        if let Err(e) = step(&mut bot).await {
            warn!(bot = bot.idx, "step: {e}");
        }
    }
    leave(&mut bot).await;
}

pub(super) async fn leave(bot: &mut Bot) {
    // A player that leaves dead rejoins dead in the next scenario, which the replay cannot plan
    // (no sleeping spawn snapshot): leave as a live sleeper, on dry ground.
    if bot.connected()
        && bot.view().dead
        && let Err(e) = respawn_at_rally(bot).await
    {
        warn!(bot = bot.idx, "respawn before leaving: {e}");
    }
    if let Err(e) = bot.disconnect().await {
        warn!(bot = bot.idx, "disconnect: {e}");
    }
}

pub(super) async fn join(bot: &mut Bot) -> Result<()> {
    bot.connect().await?;
    bot.note("setup", "join", json!({"userid": bot.userid, "group": bot.sh.group(bot.idx)}), &Outcome::default());
    // Its sleeper died since it left (bears, the cold): a dead player gets no kit.
    if bot.view().dead {
        respawn(bot).await?;
    }
    let v = bot.view();
    // Without precomputed spots the group's first bot picks a spot near its spawn.
    if bot.sh.member(bot.idx) == 0 && bot.board().borrow().rally.is_none() {
        let (x, z) = bot.sh.ground.as_ref().and_then(|g| g.rally_near(v.pos.x, v.pos.z)).unwrap_or((v.pos.x, v.pos.z));
        bot.board().borrow_mut().rally = Some(bot.sh.rally_at(x, z, v.pos.y));
    }
    for _ in 0..60 {
        if bot.board().borrow().rally.is_some() {
            break;
        }
        bot.idle(500).await?;
    }
    let rally = bot.board().borrow().rally.clone();
    // The kit does not depend on where we stand: it goes out before the teleport.
    kit(bot).await?;
    if let Some(r) = rally {
        let a = bot.sh.member(bot.idx) as f32 * 1.3;
        let (x, z) = (r.x + 4.0 * a.cos(), r.z + 4.0 * a.sin());
        if (v.pos.x - x).hypot(v.pos.z - z) > 3.0 {
            bot.teleport(x, r.y, z).await?;
        }
    }
    Ok(())
}

/// Every kit `inventory.giveid` at once (vanilla runs a connection's commands in order), then
/// one check that the inventory holds them all.
async fn kit(bot: &mut Bot) -> Result<()> {
    let lines: Vec<String> = KIT.iter().map(|(id, n)| format!("inventory.giveid {id} {n}")).collect();
    bot.intent("setup", "inventory.giveid", json!(KIT), 0, 2000, |c| {
        lines.iter().try_for_each(|l| c.console(l))
    })
    .await?;
    for _ in 0..10 {
        let v = bot.view();
        let missing: Vec<i32> = KIT.iter().map(|k| k.0).filter(|id| v.item(*id).is_none()).collect();
        if missing.is_empty() {
            return Ok(());
        }
        bot.idle(100).await?;
    }
    let o = Outcome::failed("kit incomplete");
    bot.note("setup", "kit", Value::Null, &o);
    Ok(())
}

/// One decision: recover if needed, else roam or run a picked action.
async fn step(bot: &mut Bot) -> Result<()> {
    let v = bot.view();
    let rally = bot.board().borrow().rally.clone();
    if v.dead {
        return respawn_at_rally(bot).await;
    }
    if v.sleeping() {
        bot.resync()?;
        return bot.wake().await;
    }
    if v.mounted != 0 {
        super::precond::dismount(bot).await?;
    }
    let held = bot.board().borrow().hold.get(&bot.idx).is_some_and(|t| *t > Instant::now());
    if held || v.wounded() {
        return bot.idle(300).await;
    }
    if let Some(r) = rally {
        let away = (v.pos.x - r.x).hypot(v.pos.z - r.z);
        // Back by teleport (~0.3 s) rather than a walk of several seconds.
        if away > ROAM {
            bot.teleport(r.x + 2.0, r.y, r.z + 2.0).await?;
            return Ok(());
        }
        if bot.rng.chance(ROAM_SHARE) {
            return roam(bot, &r).await;
        }
    }
    let theme = Template::by_name(&bot.sh.cfg.scenario);
    match theme {
        Some(t) if bot.rng.chance(THEME_SHARE) && t.ready(&bot.sh, &bot.view(), bot.idx) => t.run(bot).await?,
        _ => {
            let (shares, focus) = catalog::shares(&bot.sh.cfg.scenario);
            pick_and_run(bot, &shares, focus).await?;
        }
    }
    let pause = bot.rng.below(120) as u64;
    bot.idle(pause).await
}

async fn respawn(bot: &mut Bot) -> Result<()> {
    bot.intent("setup", "global.respawn", Value::Null, 0, 3000, |c| c.console("respawn")).await?;
    // Gotcha: the reply can beat the new life's snapshot; `wake` would see the dead player awake.
    for _ in 0..30 {
        if !bot.view().dead {
            break;
        }
        bot.idle(100).await?;
    }
    bot.resync()?;
    bot.wake().await
}

/// Vanilla respawns on a random beach, knee-deep in the sea (soaked, then cold damage): back to
/// the rally's dry ground at once.
pub(super) async fn respawn_at_rally(bot: &mut Bot) -> Result<()> {
    respawn(bot).await?;
    let rally = bot.board().borrow().rally.clone();
    match rally {
        Some(r) => bot.teleport(r.x + 2.0, r.y, r.z + 2.0).await.map(|_| ()),
        None => Ok(()),
    }
}

async fn roam(bot: &mut Bot, r: &rsf_net::Vector3) -> Result<()> {
    let a = bot.rng.range_f32(0.0, std::f32::consts::TAU);
    let d = bot.rng.range_f32(2.0, ROAM * 0.8);
    let to = rsf_net::Vector3 { x: r.x + d * a.cos(), y: r.y, z: r.z + d * a.sin() };
    let seen = bot.client()?.corrections();
    let reached = bot.walk_to(&to, 0.5).await?;
    let corrections = (bot.client()?.corrections() - seen) as u32;
    let o = Outcome { corrections, error: (!reached).then(|| "stopped short".into()), ..Outcome::default() };
    bot.note("move", "walk", json!([to.x, to.z]), &o);
    // A corrected walk is a bad spot (a rock, a ledge), a short one is boxed in (every heading
    // blocked by entities): go back rather than retry into it.
    if corrections > 0 || !reached {
        bot.teleport(r.x, r.y, r.z).await?;
    }
    Ok(())
}

async fn pick_and_run(bot: &mut Bot, shares: &catalog::Shares, focus: bool) -> Result<()> {
    let v = bot.view();
    let cands = catalog::candidates(&bot.sh, &v, bot.idx);
    let Some(i) = catalog::pick(bot, &cands, shares, focus) else {
        return bot.idle(300).await;
    };
    match cands[i].choice.clone() {
        Choice::Rpc { entry, targets } => catalog::run_rpc(bot, entry, &targets).await.map(drop),
        Choice::Console(c) => catalog::run_console(bot, c).await,
        Choice::Template(t) => {
            bot.note("template", t.name(), Value::Null, &Outcome::default());
            t.run(bot).await
        }
        Choice::Reach(g) => super::reach::run(bot, g).await,
    }
}
