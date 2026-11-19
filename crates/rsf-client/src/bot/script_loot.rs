//! `take <prefab> [count]` (docs/net/REPRO.md § Scripts): opens the nearest `prefab`'s loot
//! (`RPC_OpenLoot`), moves `count` of its items (all when 0, whole stacks) into our main
//! inventory, ends the loot.

use serde_json::{Value, json};

use super::agent::Bot;
use super::script_ent::{RPC_OPEN_LOOT, approach, missing, nearest};
use crate::error::Result;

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
