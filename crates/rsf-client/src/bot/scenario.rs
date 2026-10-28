//! One bot's life: join, admin setup (rally, kit), then the coverage-guided loop until the
//! deadline — re-joining after a kick, respawning after a death, standing still when held.

use std::time::{Duration, Instant};

use rsf_net::Vector3;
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

pub async fn run_bot(mut bot: Bot, deadline: Instant) {
    // Vanilla's RakNet refuses a second connect from one address inside a short window.
    tokio::time::sleep(Duration::from_millis(2500 * bot.idx as u64)).await;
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
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
            continue;
        }
        if let Err(e) = step(&mut bot).await {
            warn!(bot = bot.idx, "step: {e}");
        }
    }
    if let Err(e) = bot.disconnect().await {
        warn!(bot = bot.idx, "disconnect: {e}");
    }
}

async fn join(bot: &mut Bot) -> Result<()> {
    bot.connect().await?;
    bot.note("setup", "join", json!({"userid": bot.userid}), &Outcome::default());
    let v = bot.view();
    if bot.idx == 0 || bot.sh.cfg.rally.is_some() {
        let spawn = (v.pos.x, v.pos.z);
        let near = || bot.sh.ground.as_ref().and_then(|g| g.rally_near(spawn.0, spawn.1));
        let (x, z) = bot.sh.cfg.rally.or_else(near).unwrap_or(spawn);
        let y = bot.sh.ground(x, z).unwrap_or(v.pos.y);
        bot.sh.board.borrow_mut().rally.get_or_insert(Vector3 { x, y, z });
    }
    for _ in 0..60 {
        if bot.sh.board.borrow().rally.is_some() {
            break;
        }
        bot.idle(500).await?;
    }
    let rally = bot.sh.board.borrow().rally.clone();
    if let Some(r) = rally {
        let a = bot.idx as f32 * 1.3;
        let (x, z) = (r.x + 4.0 * a.cos(), r.z + 4.0 * a.sin());
        if (v.pos.x - x).hypot(v.pos.z - z) > 3.0 {
            bot.teleport(x, r.y, z).await?;
        }
    }
    for (id, n) in KIT {
        let line = format!("inventory.giveid {id} {n}");
        bot.intent("setup", "inventory.giveid", json!([id, n]), 0, 250, |c| c.console(&line))
            .await?;
    }
    Ok(())
}

/// One decision: recover if needed, else roam or run a picked action.
async fn step(bot: &mut Bot) -> Result<()> {
    let v = bot.view();
    let rally = bot.sh.board.borrow().rally.clone();
    if v.dead {
        bot.intent("setup", "global.respawn", Value::Null, 0, 3000, |c| c.console("respawn")).await?;
        bot.resync()?;
        bot.wake().await?;
        // Vanilla respawns on a random beach.
        return match rally {
            Some(r) => bot.teleport(r.x + 2.0, r.y, r.z + 2.0).await.map(|_| ()),
            None => Ok(()),
        };
    }
    if v.sleeping() {
        bot.resync()?;
        return bot.wake().await;
    }
    let held = bot.sh.board.borrow().hold.get(&bot.idx).is_some_and(|t| *t > Instant::now());
    if held || v.wounded() {
        return bot.idle(500).await;
    }
    if let Some(r) = rally {
        let away = (v.pos.x - r.x).hypot(v.pos.z - r.z);
        if away > 2.0 * ROAM {
            bot.teleport(r.x + 2.0, r.y, r.z + 2.0).await?;
            return Ok(());
        }
        if away > ROAM || bot.rng.chance(0.12) {
            return roam(bot, &r).await;
        }
    }
    match Template::by_name(&bot.sh.cfg.scenario) {
        Some(t) => t.run(bot).await?,
        None => pick_and_run(bot).await?,
    }
    let pause = 200 + bot.rng.below(500) as u64;
    bot.idle(pause).await
}

async fn roam(bot: &mut Bot, r: &Vector3) -> Result<()> {
    let a = bot.rng.range_f32(0.0, std::f32::consts::TAU);
    let d = bot.rng.range_f32(2.0, ROAM * 0.8);
    let to = Vector3 { x: r.x + d * a.cos(), y: r.y, z: r.z + d * a.sin() };
    let seen = bot.client()?.corrections();
    let reached = bot.walk_to(&to, 0.5).await?;
    let corrections = (bot.client()?.corrections() - seen) as u32;
    let o = Outcome { corrections, error: (!reached).then(|| "stopped short".into()), ..Outcome::default() };
    bot.note("move", "walk", json!([to.x, to.z]), &o);
    // A corrected walk is a bad spot (a rock, a ledge); go back rather than retry into it.
    if corrections > 0 {
        bot.teleport(r.x, r.y, r.z).await?;
    }
    Ok(())
}

async fn pick_and_run(bot: &mut Bot) -> Result<()> {
    let v = bot.view();
    let cands = catalog::candidates(&bot.sh, &v, bot.idx);
    let Some(i) = catalog::pick(bot, &cands) else {
        return bot.idle(500).await;
    };
    match cands[i].choice.clone() {
        Choice::Rpc { entry, targets } => catalog::run_rpc(bot, entry, &targets).await,
        Choice::Console(c) => catalog::run_console(bot, c).await,
        Choice::Template(t) => {
            bot.note("template", t.name(), Value::Null, &Outcome::default());
            t.run(bot).await
        }
    }
}
