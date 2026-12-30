//! `move <itemid> <main|belt|wear|worn|loot|itemid>[:<slot>[:<amount>]] [loot]` (docs/net/REPRO.md § Scripts): one MoveItem
//! of the whole stack or `amount` of it, with whatever loot is open; `worn`: into the contents of what we wear (a backpack).

use rsf_proto::generated::protobuf::{Item, ItemContainer};
use serde_json::json;

use super::agent::Bot;
use super::script_ent::missing;
use crate::action::Action;
use crate::error::Result;
use crate::inventory::WEAR;

/// The first `itemid` in `cs` or in the contents of their items, outer items first.
pub(super) fn find<'a>(cs: &[&'a ItemContainer], itemid: i32) -> Option<&'a Item> {
    if cs.is_empty() {
        return None;
    }
    let items = || cs.iter().flat_map(|c| &c.contents);
    let inner: Vec<_> = items().filter_map(|i| i.contents.as_deref()).collect();
    items().find(|i| i.itemid == itemid).or_else(|| find(&inner, itemid))
}

/// `itemcmd <itemid> <command>`: ItemCmd of the first `itemid`, ours before the open loot's; "drop" takes all of it.
pub async fn item_cmd(bot: &mut Bot, itemid: i32, command: &str) -> Result<()> {
    let v = bot.view();
    let item = {
        let s = &bot.client()?.state;
        let own: Vec<_> = s.inventory.containers.iter().flatten().collect();
        let loot: Vec<_> = if v.loot_entity == 0 { Vec::new() } else { s.loot.containers.iter().collect() };
        find(&own, itemid).or_else(|| find(&loot, itemid)).map(|i| i.uid.0)
    };
    let Some(item) = item else { return missing(bot, command, "the item") };
    let args = json!([itemid, item, command]);
    bot.intent("rpc", "PlayerInventory.ItemCmd", args, v.own_id, 900, |c| c.act(Action::ItemCmd(item, command.to_owned()))).await.map(drop)
}

/// `loot`: the first container of the open loot, `loot1` the second (a car lift's modules), …
fn nth_loot(to: &str) -> Option<usize> {
    match to.strip_prefix("loot")? {
        "" => Some(0),
        n => n.parse().ok(),
    }
}

pub async fn run(bot: &mut Bot, itemid: i32, to: &str, from_loot: bool) -> Result<()> {
    let v = bot.view();
    let (to, slot) = to.split_once(':').unwrap_or((to, "-1"));
    let (slot, amount) = slot.split_once(':').unwrap_or((slot, "0"));
    let (Ok(slot), Ok(amount)) = (slot.parse::<i8>(), amount.parse()) else { return missing(bot, "move", "a slot number or amount") };
    let (item, container) = {
        let s = &bot.client()?.state;
        let own: Vec<_> = s.inventory.containers.iter().flatten().collect();
        let loot: Vec<_> = if v.loot_entity == 0 { Vec::new() } else { s.loot.containers.iter().collect() };
        let anywhere = |id| find(&own, id).or_else(|| find(&loot, id));
        let item = if from_loot { find(&loot, itemid) } else { anywhere(itemid) };
        let container = match to {
            "main" => Some(v.main_uid),
            "belt" => Some(v.belt_uid),
            to if to.starts_with("loot") => nth_loot(to).and_then(|n| v.loot_containers.get(n).copied()),
            "wear" => s.inventory.container_uid(WEAR),
            "worn" => s.inventory.containers[WEAR].iter().flat_map(|c| &c.contents).find_map(|i| i.contents.as_ref()).map(|c| c.uid.0),
            id => id.parse().ok().and_then(anywhere).and_then(|i| i.contents.as_ref()).map(|c| c.uid.0),
        };
        (item.map(|i| i.uid.0), container)
    };
    let Some(item) = item else { return missing(bot, "move", "the item") };
    let Some(container) = container else { return missing(bot, "move", "the target") };
    bot.intent("rpc", "PlayerInventory.MoveItem", json!([itemid, item, to, container, slot]), v.own_id, 900, |c| {
        c.act(Action::MoveItem { item, container, slot, amount })
    })
    .await
    .map(drop)
}
