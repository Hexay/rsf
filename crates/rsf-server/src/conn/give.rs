//! `ConVar.Inventory`'s admin item spawns (`[ServerVar]`, auth level ≥ 1): `inventory.give`,
//! `giveid`, `giveto`, `giveall`. Each creates the item with `ItemManager`, gives it with
//! `PlayerInventory.GiveItem` (or moves it into a named container), toasts `note.inv` and
//! announces it in chat. Replies (`ReplyWith`) are returned for the caller to send.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use super::chat::{broadcast_player_action, broadcast_player_action2, chat_add};
use super::connection;
use crate::blueprints::player as blueprints;
use crate::building::pay::remove_item;
use crate::console_args::Args;
use crate::entity::network::subscribers_in_order;
use crate::entity::player::{Player, flags};
use crate::entity::rpc::command;
use crate::gather::give::{create, place};
use crate::item::moves::{BELT, MAIN, MoveOpts, Moving, WEAR};
use crate::item::{Item, OWNERSHIP_SPAWNED};
use crate::truth::ItemDefinitions;

const INVALID_ITEM: &str = "Invalid Item!";
const INVENTORY_FULL: &str = "Couldn't give item (inventory full?)";

/// Runs `inventory.<sub>` if it is one of these; `None` for a command this module does not know.
pub fn run(world: &mut World, caller: Entity, sub: &str, args: &str) -> Option<Option<String>> {
    let mut args = Args::parse(args);
    Some(match sub {
        "give" => give(world, caller, &mut args),
        "giveid" => giveid(world, caller, &args),
        "giveto" => giveto(world, caller, &args),
        "giveall" => giveall(world, caller, &args),
        "givebp" => give_bp(world, caller, &args),
        "clearinventory" => super::clear_inventory::run(world, caller, &args),
        "resetbp" => learned(world, caller, &args, blueprints::reset),
        "unlockall" => learned(world, caller, &args, blueprints::unlock_all),
        _ => return None,
    })
}

/// `inventory.resetbp` / `unlockall`: the player `arg 0` names, else the caller.
fn learned(world: &mut World, caller: Entity, args: &Args, run: fn(&mut World, Entity)) -> Option<String> {
    let named = !args.get(0).is_empty();
    let player = if named { find_player(world, args.get(0)) } else { Some(caller) };
    let Some(player) = player else {
        return Some("Can't find player".into());
    };
    run(world, player);
    None
}

/// port: ItemManager.CreateByItemID(int,int,ulong,ulong) (itemid, amount, skin) — `None` for an unknown id or an
/// amount below 1 (ItemManager.Create) — then the commands' `OnVirginSpawn()` (no creator).
#[crate::probe::hit]
fn create_item(world: &mut World, itemid: i32, amount: i32, skin: u64) -> Option<Item> {
    if amount <= 0 {
        return None;
    }
    let mut item = create(world, itemid, amount)?;
    item.skin = skin;
    crate::item_create::virgin_spawn(world, &mut item, false);
    Some(item)
}

/// port: ItemManager.CreateByPartialName — then `item.amount` is set by the caller, as vanilla.
#[crate::probe::hit]
fn create_by_partial_name(world: &mut World, name: &str, skin: u64) -> Option<Item> {
    let itemid = world.resource::<ItemDefinitions>().by_partial_name(name)?.itemid;
    create_item(world, itemid, 1, skin)
}

/// `item.info.displayName.english`.
fn display_name(world: &World, itemid: i32) -> String {
    world
        .resource::<ItemDefinitions>()
        .get(itemid)
        .map(|d| d.display_name.clone())
        .unwrap_or_default()
}

/// `Item.SetItemOwnership(player, SpawnedPhrase)`.
fn spawned_by(world: &mut World, item: &mut Item, player: Entity) {
    crate::item_create::set_ownership_by(world, item, player, OWNERSHIP_SPAWNED);
}

/// port: PlayerInventory.GiveItem(Item,ItemContainer,GiveItemOptions) — `Err` after `item.Remove()` when nothing takes it.
#[crate::probe::hit]
fn give_item(world: &mut World, player: Entity, item: Item) -> Result<(), ()> {
    place(world, player, item, |c, defs, item| c.give(defs, item, None)).map_err(|item| remove_item(world, &item))
}

fn note_inv(world: &mut World, player: Entity, itemid: i32, amount: i32) {
    command(world, player, "note.inv", &[itemid.to_string(), amount.to_string()]);
}

/// Developers get a private chat line, everyone else's gift is broadcast.
fn announce(world: &mut World, player: Entity, n: i32, name: &str, silent: bool) {
    let dev = world.get::<Player>(player).is_some_and(|p| p.has(flags::IS_DEVELOPER));
    if !dev {
        broadcast_player_action(world, Some(player), &format!("gave themselves {n} x {name}"));
    } else if !silent {
        chat_add(world, player, format!("you silently gave yourself {n} x {name}"));
    }
}

/// port: ConVar.Inventory.give — `{item} {amount} {condition} {skin} {container} {slot}`, with
/// `--silent`. TODO a slot into a nested container (vanilla redirects into the slot item's
/// contents).
#[crate::probe::hit]
fn give(world: &mut World, player: Entity, args: &mut Args) -> Option<String> {
    let silent = args.has_arg("--silent", true);
    let Some(mut item) = create_by_partial_name(world, args.get(0), args.uint64(3, 0)) else {
        return Some(INVALID_ITEM.into());
    };
    let n = args.int(1, 1);
    item.amount = n;
    let condition = args.float(2, 1.0);
    if let Some((c, max)) = item.condition.as_mut() {
        *c = (condition * *max).mono_clamp(0.0, *max);
    }
    spawned_by(world, &mut item, player);
    let container = match args.get(4) {
        "0" | "main" => Some(MAIN),
        "1" | "belt" => Some(BELT),
        "2" | "wear" => Some(WEAR),
        _ => None,
    };
    let itemid = item.itemid;
    let placed = match container {
        None => give_item(world, player, item),
        Some(to) => {
            let slot = args.int(5, -1);
            let moved = |c: &mut crate::item::moves::Containers, defs: &ItemDefinitions, item: Item| {
                match c.move_to_container(defs, Moving::Loose(item), to, slot, MoveOpts::default()) {
                    Ok(_) => Ok(()),
                    Err(item) => Err(item),
                }
            };
            place(world, player, item, moved).map_err(|item| remove_item(world, &item))
        }
    };
    if placed.is_err() {
        return Some(INVENTORY_FULL.into());
    }
    if !silent {
        note_inv(world, player, itemid, n);
    }
    let name = display_name(world, itemid);
    announce(world, player, n, &name, silent);
    None
}

/// port: ConVar.Inventory.giveid — `{itemid} {amount}`.
#[crate::probe::hit]
fn giveid(world: &mut World, player: Entity, args: &Args) -> Option<String> {
    let created = create_item(world, args.int(0, 0), 1, 0);
    if let Some(userid) = world.get::<Player>(player).map(|p| p.userid) {
        crate::entity::player_pins::given(world, userid, args.int(0, 0), created.as_ref().map(|i| i.uid));
    }
    let Some(mut item) = created else {
        return Some(INVALID_ITEM.into());
    };
    let n = args.int(1, 1);
    item.amount = n;
    spawned_by(world, &mut item, player);
    let itemid = item.itemid;
    if give_item(world, player, item).is_err() {
        return Some(INVENTORY_FULL.into());
    }
    note_inv(world, player, itemid, n);
    let name = display_name(world, itemid);
    announce(world, player, n, &name, false);
    None
}

/// port: ConVar.Inventory.giveBp — `{item}` (partial name): one `blueprintbase` targeting it, no
/// ownership.
#[crate::probe::hit]
fn give_bp(world: &mut World, player: Entity, args: &Args) -> Option<String> {
    let defs = world.resource::<ItemDefinitions>();
    let Some((target, short)) = defs.by_partial_name(args.get(0)).map(|d| (d.itemid, d.shortname.clone())) else {
        return Some(format!("Could not find item: {}", args.get(0)));
    };
    let base = defs.by_name("blueprintbase").map(|d| d.itemid)?;
    if world.resource::<crate::truth::blueprints::Blueprints>().get(target).is_none() {
        return Some(format!("{short} has no blueprint!"));
    }
    let mut item = create(world, base, 1)?;
    item.instance_data.get_or_insert_with(Default::default).blueprint_target = target;
    crate::item_create::virgin_spawn(world, &mut item, false);
    if give_item(world, player, item).is_err() {
        return Some(INVENTORY_FULL.into());
    }
    note_inv(world, player, base, 1);
    announce(world, player, 1, &format!("{short} blueprint"), false);
    None
}

/// port: ConVar.Inventory.giveto — `{player} {item} {amount} {skin}`.
#[crate::probe::hit]
fn giveto(world: &mut World, caller: Entity, args: &Args) -> Option<String> {
    let Some(target) = find_player(world, args.get(0)) else {
        return Some("Couldn't find player!".into());
    };
    let Some(mut item) = create_by_partial_name(world, args.get(1), args.uint64(3, 0)) else {
        return Some(INVALID_ITEM.into());
    };
    let n = args.int(2, 1);
    item.amount = n;
    spawned_by(world, &mut item, target);
    let itemid = item.itemid;
    if give_item(world, target, item).is_err() {
        return Some(INVENTORY_FULL.into());
    }
    note_inv(world, target, itemid, n);
    let suffix = format!(" {n} x {}", display_name(world, itemid));
    broadcast_player_action2(world, Some(caller), " gave ", Some(target), &suffix);
    None
}

/// port: ConVar.Inventory.giveall — `{item} {amount}` to every active player, ownership in the
/// caller's name. The last `ReplyWith` wins, as vanilla's single reply string.
#[crate::probe::hit]
fn giveall(world: &mut World, caller: Entity, args: &Args) -> Option<String> {
    let username = world
        .get::<Player>(caller)
        .map_or_else(|| "SERVER".to_owned(), |p| p.name.clone());
    let (mut reply, mut last) = (None, None);
    for player in subscribers_in_order(world) {
        let Some(mut item) = create_by_partial_name(world, args.get(0), 0) else {
            return Some(INVALID_ITEM.into());
        };
        let n = args.int(1, 1);
        item.amount = n;
        item.set_ownership(&username, OWNERSHIP_SPAWNED);
        let itemid = item.itemid;
        last = Some((itemid, n));
        if give_item(world, player, item).is_err() {
            reply = Some(INVENTORY_FULL.to_owned());
            continue;
        }
        note_inv(world, player, itemid, n);
    }
    if let Some((itemid, n)) = last {
        let action = format!("gave everyone {n} x {}", display_name(world, itemid));
        broadcast_player_action(world, Some(caller), &action);
    }
    reply
}

/// port: BasePlayer.Find(string) — an active player by SteamID, else the first whose name starts
/// with `s` (ignoring case), else by `ip:port`.
#[crate::probe::hit]
fn find_player(world: &World, s: &str) -> Option<Entity> {
    let active = subscribers_in_order(world);
    let player = |e: &Entity| world.get::<Player>(*e);
    if let Ok(id) = s.parse::<u64>()
        && let Some(e) = active.iter().find(|e| player(e).is_some_and(|p| p.userid == id))
    {
        return Some(*e);
    }
    let lower = s.to_lowercase();
    active
        .iter()
        .find(|e| player(e).is_some_and(|p| p.name.to_lowercase().starts_with(&lower)))
        .or_else(|| {
            active.iter().find(|e| {
                player(e)
                    .and_then(|p| p.owner)
                    .and_then(|c| connection(world, c))
                    .is_some_and(|c| c.addr.to_string() == s)
            })
        })
        .copied()
}
