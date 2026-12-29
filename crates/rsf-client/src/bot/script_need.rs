//! Preconditions a script checks itself (docs/net/REPRO.md § Scripts). After `strict` the first step that lacks its
//! target, item or effect ends the script: `need`, `give`, `hurt`, and every step that reports [`missing`].

use serde_json::json;

use super::agent::Bot;
use super::observe::Outcome;
use super::script_ent::{missing, nearest, swing};
use super::script_ride::nearest_sent;
use super::templates::Aim;
use crate::error::Result;

const ANIMALS: [&str; 2] = ["BaseNpc", "BaseNPC2"];
const NEED_TRIES: u32 = 10;
const NEED_GAP: u64 = 200;
const MEET_TRIES: u32 = 200;

/// `need <prefab> [within]`: one stands within `within` m of us, given 2 s to appear.
pub async fn need(bot: &mut Bot, short: &str, within: f32) -> Result<()> {
    for _ in 0..NEED_TRIES {
        if nearest_sent(bot, short).is_some_and(|n| n.dist <= within) {
            return Ok(());
        }
        bot.idle(NEED_GAP).await?;
    }
    missing(bot, "need", short)
}

/// `flag <prefab> <mask> <0|1>`: the nearest one's flags as the server sent them, given 2 s.
pub async fn flag(bot: &mut Bot, short: &str, mask: i32, set: bool) -> Result<()> {
    for _ in 0..NEED_TRIES {
        let id = nearest(bot, short).map(|n| n.id);
        let flags = id.and_then(|id| bot.client().ok()?.cache.get(id).map(|e| e.flags));
        if flags.is_some_and(|f| (f & mask == mask) == set) {
            return Ok(());
        }
        bot.idle(NEED_GAP).await?;
    }
    missing(bot, "flag", &format!("{short} with {mask} {set}"))
}

/// `meet <n> [bots]`: barrier `n` opens when `bots` of them (all, by default) have reached it. After [`MEET_TRIES`] the
/// bot goes on alone.
pub async fn meet(bot: &mut Bot, n: usize, bots: Option<usize>) -> Result<()> {
    let want = bots.unwrap_or(bot.sh.cfg.total());
    *bot.sh.met.borrow_mut().entry(n).or_default() += 1;
    for _ in 0..MEET_TRIES {
        if bot.sh.met.borrow().get(&n).is_some_and(|&here| here >= want) {
            return Ok(());
        }
        bot.idle(NEED_GAP).await?;
    }
    missing(bot, "meet", "another bot")
}

fn amount(bot: &mut Bot, item: i32) -> Result<i32> {
    let own = bot.client()?.state.inventory.containers.iter().flatten();
    Ok(own.flat_map(|c| &c.contents).filter(|i| i.itemid == item).map(|i| i.amount).sum())
}

/// `give <itemid> <amount>`, then until the container update shows it: `note.inv` comes first, and a step that uses the
/// item before the update finds none.
pub async fn give(bot: &mut Bot, item: i32, n: i32) -> Result<()> {
    let before = amount(bot, item)?;
    let line = format!("inventory.giveid {item} {n}");
    bot.intent("setup", "inventory.giveid", json!([item, n]), 0, 700, |c| c.console(&line)).await?;
    for _ in 0..NEED_TRIES {
        if amount(bot, item)? >= before + n {
            return Ok(());
        }
        bot.idle(NEED_GAP).await?;
    }
    missing(bot, "give", &format!("item {item}"))
}

/// `lacks <itemid>`: the containers as the server sent them hold none, given 2 s for the update.
pub async fn lacks(bot: &mut Bot, item: i32) -> Result<()> {
    let mut left = amount(bot, item)?;
    for _ in 0..NEED_TRIES {
        if left == 0 {
            break;
        }
        bot.idle(NEED_GAP).await?;
        left = amount(bot, item)?;
    }
    bot.note("script", "lacks", json!([item, left]), &Outcome::default());
    if left == 0 {
        return Ok(());
    }
    missing(bot, "lacks", &format!("{left} of item {item} left"))
}

fn health(bot: &mut Bot, id: u64) -> Option<f32> {
    bot.client().ok()?.cache.get(id)?.health
}

/// `hurt <itemid> <prefab> [n] [swing's options]`: `swing`, then its health as the server sent it must be lower. Gotcha:
/// the default aim is on the bounds; a wall's collider is thinner ("Entity hit too far from collider"), so give `at=`.
pub async fn hurt(bot: &mut Bot, item: i32, short: &str, n: u32, how: &Aim) -> Result<()> {
    let Some(t) = nearest(bot, short) else { return missing(bot, "hurt", short) };
    let before = health(bot, t.id);
    swing(bot, item, short, n, how).await?;
    bot.idle(NEED_GAP).await?;
    let after = health(bot, t.id);
    bot.note("script", "hurt", json!([before, after]), &Outcome::default());
    if before.zip(after).is_some_and(|(b, a)| a < b) {
        return Ok(());
    }
    missing(bot, "hurt", "a health loss")
}

/// `animals <radius>`: `entid kill` of every animal in view within `radius` m, nothing else.
pub async fn kill_animals(bot: &mut Bot, radius: f32) -> Result<()> {
    let t = &bot.sh.truth;
    let ids: Vec<u64> = bot.view().near.iter().filter(|n| n.dist < radius && ANIMALS.iter().any(|c| t.is(n.prefab, c))).map(|n| n.id).collect();
    bot.note("script", "animals", json!(ids.len()), &Outcome::default());
    for id in ids {
        let line = format!("entid kill {id}");
        bot.intent("console", "entid", json!(line), 0, 300, |c| c.console(&line)).await?;
    }
    Ok(())
}
