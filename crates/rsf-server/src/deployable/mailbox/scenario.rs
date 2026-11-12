//! `rsf.call` / `rsf.give` on mailboxes for `+rsf.scenario` (data/scenarios/mailbox.txt): the RPC
//! body and the loot hooks with a player tag, a give into the inventory or (`input`) the
//! InputContainer.

use bevy_ecs::prelude::*;
use rsf_deploy::mailbox;

use super::{model, on_item_added_or_removed, player_of, with_mailbox};
use crate::base::mailbox::MailboxInput;
use crate::entity::player::Player;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// `None`: not a mailbox method (or `e` is no mailbox). `first`: the first argument's tagged entity.
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String], first: Option<Entity>) -> Option<String> {
    model(world, e)?;
    let Some(p) = first.filter(|&p| world.get::<Player>(p).is_some()).map(|p| player_of(world, p)) else {
        return matches!(method, "RPC_Submit" | "PlayerStoppedLooting" | "CanOpenLootPanel" | "PlayerIsOwner" | "PlayerOpenLoot")
            .then(|| format!("rsf.call: {method} <player>"));
    };
    let panel = args.get(1).map_or("", String::as_str);
    match method {
        "RPC_Submit" => with_mailbox(world, e, |env, m| mailbox::rpc_submit(env, m, p)).map(|()| String::new()),
        "PlayerStoppedLooting" => with_mailbox(world, e, |env, m| mailbox::player_stopped_looting(env, m, p)).map(|()| String::new()),
        "CanOpenLootPanel" => with_mailbox(world, e, |env, m| mailbox::can_open_loot_panel(env, m, p, panel)).map(cap),
        "PlayerIsOwner" => with_mailbox(world, e, |env, m| mailbox::player_is_owner(env, m, p)).map(cap),
        "PlayerOpenLoot" => with_mailbox(world, e, |env, m| mailbox::player_open_loot(env, m, p, panel)).map(cap),
        _ => None,
    }
}

/// C#'s `bool.ToString()`.
fn cap(b: bool) -> String {
    if b { "True" } else { "False" }.into()
}

/// The tap's give: `ItemManager.Create` + `MoveToContainer(inventory | InputContainer)`, whose
/// `OnItemAddedOrRemoved` marks the box full; `None` when `e` is no mailbox.
pub fn give(world: &mut World, e: Entity, shortname: &str, amount: i32, to: &str) -> Option<bool> {
    model(world, e)?;
    let input = to == "input";
    let itemid = world.resource::<ItemDefinitions>().by_name(shortname).map(|d| d.itemid);
    let Some(item) = itemid.and_then(|id| crate::item_create::create(world, id, amount)) else { return Some(false) };
    let allowed = with_mailbox(world, e, |env, m| mailbox::item_filter(env, m, item.itemid, -1)).flatten().unwrap_or(true);
    if !allowed {
        return Some(false);
    }
    let ok = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let c = if input {
            world.get_mut::<MailboxInput>(e).map(|c| c.map_unchanged(|c| &mut c.0))
        } else {
            world.get_mut::<LootInventory>(e).map(|c| c.map_unchanged(|c| &mut c.0))
        };
        c.is_some_and(|mut c| {
            c.dirty = true;
            crate::deployable::display::vending_items::move_into(&mut c, &defs, item).is_ok()
        })
    });
    if ok {
        on_item_added_or_removed(world, e, true);
    }
    Some(ok)
}
