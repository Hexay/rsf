//! Two-bot templates: a duel to wounded then a revive, and a sleeper left behind and looted.

use std::time::{Duration, Instant};

use rsf_net::Vector3;
use serde_json::{Value, json};

use super::fight::swing_at;
use crate::bot::agent::Bot;
use crate::bot::observe::Outcome;
use crate::bot::shared::Sleeper;
use crate::bot::steps::item;
use crate::bot::view::{Near, WOUNDED};
use crate::error::Result;

const RPC_ASSIST: u32 = 970_468_557;
const USE_OTHER: u32 = 789_049_461;
const RPC_LOOT_PLAYER: u32 = 3_692_395_068;
const SLEEPING: i32 = 0x10;

fn find_player(bot: &Bot, userid: u64) -> Option<Near> {
    bot.view().other_players().find(|p| p.player.is_some_and(|(u, _)| u == userid)).cloned()
}

fn flags(p: &Near) -> i32 {
    p.player.map_or(0, |(_, f)| f)
}

fn skipped(bot: &Bot, template: &str, why: &str) {
    bot.note("template", template, json!(why), &Outcome::failed(why));
}

pub async fn duel_revive(bot: &mut Bot) -> Result<()> {
    let v = bot.view();
    let board_ids = bot.sh.board.borrow().userids.clone();
    let victims: Vec<(usize, Near)> = v
        .other_players()
        .filter(|p| flags(p) & (SLEEPING | WOUNDED) == 0)
        .filter_map(|p| {
            let uid = p.player?.0;
            board_ids.iter().find(|(_, u)| **u == uid).map(|(i, _)| (*i, p.clone()))
        })
        .collect();
    let Some((vi, victim)) = bot.rng.pick(&victims).cloned() else {
        return Ok(skipped(bot, "duel_revive", "no bot to duel"));
    };
    let userid = victim.player.map_or(0, |p| p.0);
    bot.sh.board.borrow_mut().hold.insert(vi, Instant::now() + Duration::from_secs(120));
    let result = duel(bot, userid).await;
    bot.sh.board.borrow_mut().hold.remove(&vi);
    result
}

async fn duel(bot: &mut Bot, userid: u64) -> Result<()> {
    let Some(spear) = bot.wield(item::SPEAR, 1).await? else {
        return Ok(skipped(bot, "duel_revive", "no spear"));
    };
    let mut wounded = None;
    for _ in 0..30 {
        let Some(p) = find_player(bot, userid) else { break };
        if flags(&p) & WOUNDED != 0 {
            wounded = Some(p);
            break;
        }
        if p.dist > 2.2 {
            bot.walk_to(&p.pos, 1.6).await?;
        }
        swing_at(bot, spear.entity, &p).await?;
    }
    let Some(p) = wounded else {
        return Ok(skipped(bot, "duel_revive", "victim never wounded"));
    };
    bot.walk_to(&p.pos, 1.4).await?;
    bot.face(&Vector3 { y: p.pos.y + 0.3, ..p.pos.clone() })?;
    bot.rpc_named("BasePlayer", "RPC_Assist", RPC_ASSIST, p.id, Vec::new(), Value::Null, 1000)
        .await?;
    if find_player(bot, userid).is_some_and(|p| flags(&p) & WOUNDED != 0) {
        let Some(syringe) = bot.wield(item::SYRINGE, 2).await? else {
            return Ok(());
        };
        bot.rpc_named("MedicalTool", "UseOther", USE_OTHER, syringe.entity, p.id.to_le_bytes().to_vec(), json!([p.id]), 1500)
            .await?;
    }
    bot.holster().await
}

pub async fn sleep(bot: &mut Bot) -> Result<()> {
    let v = bot.view();
    bot.sh.board.borrow_mut().sleepers.push(Sleeper { bot: bot.idx, userid: bot.userid, pos: v.pos.clone() });
    let away = 25.0 + bot.rng.range_f32(0.0, 20.0);
    bot.note("template", "sleep", json!({"away_s": away}), &Outcome::default());
    bot.disconnect().await?;
    tokio::time::sleep(Duration::from_secs_f32(away)).await;
    bot.sh.board.borrow_mut().sleepers.retain(|s| s.bot != bot.idx);
    let o = match bot.connect().await {
        Ok(()) => Outcome::default(),
        Err(e) => Outcome::failed(e.to_string()),
    };
    bot.note("setup", "reconnect", Value::Null, &o);
    Ok(())
}

pub async fn loot_sleeper(bot: &mut Bot) -> Result<()> {
    let sleepers: Vec<Sleeper> = bot.sh.board.borrow().sleepers.iter().filter(|s| s.bot != bot.idx).cloned().collect();
    let Some(s) = bot.rng.pick(&sleepers).cloned() else {
        return Ok(skipped(bot, "loot_sleeper", "no sleeper"));
    };
    bot.walk_to(&s.pos, 1.4).await?;
    let Some(p) = find_player(bot, s.userid) else {
        return Ok(skipped(bot, "loot_sleeper", "sleeper not in view"));
    };
    bot.face(&Vector3 { y: p.pos.y + 0.2, ..p.pos.clone() })?;
    bot.rpc_named("BasePlayer", "RPC_LootPlayer", RPC_LOOT_PLAYER, p.id, Vec::new(), Value::Null, 1000)
        .await?;
    let v = bot.view();
    if let Some(&(uid, _)) = bot.rng.pick(&v.loot_items) {
        bot.move_item(uid, v.main_uid).await?;
    }
    if bot.view().loot_entity != 0 {
        bot.end_loot().await?;
    }
    Ok(())
}
