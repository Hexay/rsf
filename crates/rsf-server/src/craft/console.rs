//! `ConVar.Craft`: `craft.add`, `craft.cancel`, `craft.canceltask`, `craft.fasttracktask`
//! (`[ServerUserVar]`), with `ConsoleSystem.Arg`'s argument parsing and `ReplyWith` replies.

use bevy_ecs::prelude::*;
use rsf_net::ConsoleMessage;

use super::{crafter, workbench};
use crate::entity::player::{Player, life};
use crate::net::{ConnId, Outbox, SendInfo};
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::{Blueprint, Blueprints};

/// `ConsoleSystem.Arg.Args`: space-separated, double quotes group (and are stripped).
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for ch in s.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `Arg.GetInt` / `GetUInt64` / `GetBool` over the split arguments.
struct Args(Vec<String>);

impl Args {
    fn get(&self, i: usize) -> &str {
        self.0.get(i).map_or("", String::as_str)
    }

    fn int(&self, i: usize, def: i32) -> i32 {
        self.get(i).parse().unwrap_or(def)
    }

    fn uint64(&self, i: usize, def: u64) -> u64 {
        self.get(i).parse().unwrap_or(def)
    }

    fn bool(&self, i: usize) -> bool {
        let s = self.get(i);
        !(s.is_empty()
            || s == "0"
            || ["f", "false", "no", "none", "null"]
                .iter()
                .any(|f| s.eq_ignore_ascii_case(f)))
    }
}

/// Runs `craft.<sub>` for the connection's player; `ReplyWith` text goes back as ConsoleMessage.
/// Returns false for a command this module does not know.
pub fn run(world: &mut World, conn: ConnId, player: Entity, sub: &str, args: &str) -> bool {
    let args = Args(split_args(args));
    let alive = world
        .get::<Player>(player)
        .is_some_and(|p| p.lifestate == life::ALIVE);
    let reply = match sub {
        "add" if alive => add(world, player, &args),
        "canceltask" if alive => (!crafter::cancel_task(world, player, args.int(0, 0)))
            .then(|| "Couldn't cancel task!".to_owned()),
        "cancel" if alive => {
            crafter::cancel_blueprint(world, player, args.int(0, 0));
            None
        }
        "fasttracktask" if alive => (!crafter::fast_track_task(world, player, args.int(0, 0)))
            .then(|| "Couldn't fast track task!".to_owned()),
        "add" | "canceltask" | "cancel" | "fasttracktask" => None,
        _ => return false,
    };
    if let Some(text) = reply {
        world.resource_mut::<Outbox>().send_payload(
            conn,
            &ConsoleMessage(text),
            SendInfo::RELIABLE,
        );
    }
    true
}

/// port: ConVar.Craft.add — `itemid amount skin fallback attachment`; with `fallback` it tries
/// `min(amount, 5)` down to 1. The last `ReplyWith` wins, as vanilla's single reply string.
fn add(world: &mut World, player: Entity, args: &Args) -> Option<String> {
    let itemid = args.int(0, 0);
    let amount = args.int(1, 1);
    let mut skin = args.uint64(2, 0) as i32;
    let fallback = args.bool(3);
    let mut attachment = args.uint64(4, 0) as i32;
    if amount < 1 {
        return None;
    }
    if world.resource::<ItemDefinitions>().get(itemid).is_none() {
        return Some("Item not found".into());
    }
    let Some(bp) = world.resource::<Blueprints>().get(itemid).cloned() else {
        return Some("Blueprint not found".into());
    };
    if !bp.user_craftable {
        return Some("Item is not craftable".into());
    }
    let mut reply = None;
    if !player_can_craft(world, player, &bp, skin) {
        skin = 0;
        if !player_can_craft(world, player, &bp, skin) {
            return Some("You can't craft this item".into());
        }
        reply = Some("You don't have permission to use this skin, so crafting unskinned".into());
    }
    // No skin directory: every attachment is unowned (TODO AccessoryItem + Steam inventory).
    if attachment != 0 {
        reply = Some("You don't have permission to use that attachment, removing...".into());
        attachment = 0;
    }
    let (from, to) = if fallback {
        (amount.min(5), 1)
    } else {
        (amount, amount)
    };
    for n in (to..=from).rev() {
        if crafter::craft_item(world, player, &bp, n, skin, attachment) {
            return reply;
        }
    }
    Some("Couldn't craft!".into())
}

/// port: PlayerBlueprints.CanCraft — no Steam inventory (any skin fails `CheckSkinOwnership`),
/// the crafting level, then `HasUnlocked`.
fn player_can_craft(world: &mut World, player: Entity, bp: &Blueprint, skin: i32) -> bool {
    if skin != 0 {
        return false;
    }
    if workbench::current_craft_level(world, player) < bp.workbench_level() as f32 {
        return false;
    }
    has_unlocked(world, bp.itemid)
}

/// port: PlayerBlueprints.HasUnlocked — no tutorial, no Steam items or DLC licences, no
/// researched blueprints yet (`unlockedItems` is empty): the default blueprints.
fn has_unlocked(world: &World, itemid: i32) -> bool {
    let bps = world.resource::<Blueprints>();
    if let Some(bp) = bps.get(itemid) {
        if let Some(req) = bp.require_unlocked_item
            && req != itemid
            && !has_unlocked(world, req)
        {
            return false;
        }
        let dlc = world
            .resource::<ItemDefinitions>()
            .get(itemid)
            .is_some_and(|d| d.steam_dlc);
        if bp.needs_steam_item || dlc {
            return false;
        }
    }
    bps.is_default(itemid)
}
