//! `move <itemid> <main|belt|wear|worn|loot|itemid> [loot]` (docs/net/REPRO.md § Scripts): one MoveItem of
//! the whole stack, with whatever loot is open; `worn`: into the contents of what we wear (a backpack).

use rsf_proto::generated::protobuf::{Item, ItemContainer};
use serde_json::json;

use super::agent::Bot;
use super::script_ent::missing;
use crate::action::Action;
use crate::error::Result;
use crate::inventory::WEAR;

/// The first `itemid` in `cs` or in the contents of their items, outer items first.
fn find<'a>(cs: &[&'a ItemContainer], itemid: i32) -> Option<&'a Item> {
    if cs.is_empty() {
        return None;
    }
    let items = || cs.iter().flat_map(|c| &c.contents);
    let inner: Vec<_> = items().filter_map(|i| i.contents.as_deref()).collect();
    items().find(|i| i.itemid == itemid).or_else(|| find(&inner, itemid))
}

pub async fn run(bot: &mut Bot, itemid: i32, to: &str, from_loot: bool) -> Result<()> {
    let v = bot.view();
    let (item, container) = {
        let s = &bot.client()?.state;
        let own: Vec<_> = s.inventory.containers.iter().flatten().collect();
        let loot: Vec<_> = if v.loot_entity == 0 { Vec::new() } else { s.loot.containers.iter().collect() };
        let anywhere = |id| find(&own, id).or_else(|| find(&loot, id));
        let item = if from_loot { find(&loot, itemid) } else { anywhere(itemid) };
        let container = match to {
            "main" => Some(v.main_uid),
            "belt" => Some(v.belt_uid),
            "loot" => v.loot_containers.first().copied(),
            "wear" => s.inventory.container_uid(WEAR),
            "worn" => s.inventory.containers[WEAR].iter().flat_map(|c| &c.contents).find_map(|i| i.contents.as_ref()).map(|c| c.uid.0),
            id => id.parse().ok().and_then(anywhere).and_then(|i| i.contents.as_ref()).map(|c| c.uid.0),
        };
        (item.map(|i| i.uid.0), container)
    };
    let Some(item) = item else { return missing(bot, "move", "the item") };
    let Some(container) = container else { return missing(bot, "move", "the target") };
    bot.intent("rpc", "PlayerInventory.MoveItem", json!([itemid, item, to, container]), v.own_id, 900, |c| {
        c.act(Action::MoveItem { item, container, slot: -1, amount: 0 })
    })
    .await
    .map(drop)
}
