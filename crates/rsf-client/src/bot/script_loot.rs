//! `take <prefab> [count]` (docs/net/REPRO.md § Scripts): opens the nearest `prefab`'s loot
//! (`RPC_OpenLoot`), moves `count` of its items (all when 0, whole stacks) into our main
//! inventory, ends the loot. `open`: the nearest storage container's loot, opened and ended.

use serde_json::{Value, json};

use super::agent::Bot;
use super::observe::Outcome;
use super::script_ent::{RPC_OPEN_LOOT, approach, missing, nearest};
use super::view::NEARBY;
use crate::error::Result;

pub async fn open_nearest(bot: &mut Bot) -> Result<()> {
    let v = bot.view();
    let Some(b) = v.near_of(&bot.sh.truth, "StorageContainer").find(|n| n.dist < NEARBY).cloned() else {
        bot.note("script", "open", Value::Null, &Outcome::failed("no storage container near"));
        return Ok(());
    };
    bot.go_to(&b.pos, 1.5).await?;
    bot.face(&rsf_net::Vector3 { y: b.pos.y + 0.4, ..b.pos.clone() })?;
    bot.rpc_named(("StorageContainer", "RPC_OpenLoot", RPC_OPEN_LOOT), b.id, Vec::new(), Value::Null, 900).await?;
    bot.end_loot().await.map(drop)
}

pub async fn take(bot: &mut Bot, short: &str, count: u32) -> Result<()> {
    let Some(n) = nearest(bot, short) else { return missing(bot, "take", short) };
    approach(bot, &n).await?;
    bot.rpc_named(("DroppedItemContainer", "RPC_OpenLoot", RPC_OPEN_LOOT), n.id, Vec::new(), Value::Null, 900).await?;
    let (items, main, own) = {
        let v = bot.view();
        (v.loot_items.clone(), v.main_uid, v.own_id)
    };
    let n = if count == 0 { items.len() } else { (count as usize).min(items.len()) };
    for &(uid, _) in &items[..n] {
        bot.intent("rpc", "PlayerInventory.MoveItem", json!([uid, main, -1, 0]), own, 600, |cl| {
            cl.act(crate::action::Action::MoveItem { item: uid, container: main, slot: -1, amount: 0 })
        })
        .await?;
    }
    bot.end_loot().await.map(drop)
}
