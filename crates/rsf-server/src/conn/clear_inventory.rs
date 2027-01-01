//! `inventory.clearinventory [player] [--main] [--belt] [--wear] [--backpack]`.

use bevy_ecs::prelude::*;

use crate::console_args::Args;
use crate::entity::ext_port::arg_player_or_sleeper;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::item::ItemContainer;
use crate::item::container::BACKPACK_SLOT;
use crate::item::moves::{BELT, Containers, MAIN, WEAR};

const PARTS: [(&str, &str); 4] = [("--main", "main inventory"), ("--belt", "belt"), ("--wear", "clothings"), ("--backpack", "backpack")];

/// port: ConVar.Inventory.clearInventory — the reply. TODO(exact): a bot's name (`GetPlayerOrSleeperOrBot`), the
/// arguments a key bind appends (`TryRemoveKeyBindEventArgs`).
#[crate::probe::hit]
pub fn run(world: &mut World, caller: Entity, args: &Args) -> Option<String> {
    let first = args.get(0).to_lowercase();
    let named = if first.is_empty() { None } else { arg_player_or_sleeper(world, args, 0) };
    if named.is_none() && !first.is_empty() && PARTS.iter().all(|p| p.0 != first) {
        return Some(format!("Could not find player '{}'", args.get(0)));
    }
    let target = named.unwrap_or(caller);
    let name = world.get::<Player>(target)?.name.clone();
    let given: Vec<String> = (usize::from(named.is_some())..).map(|i| args.get(i).to_lowercase()).take_while(|a| !a.is_empty()).collect();
    let mut reply = String::new();
    if given.is_empty() {
        // The backpack goes with the worn items, so its contents need no clear of their own.
        for i in [MAIN, BELT] {
            clear(world, target, |c| Some(&mut c.0[i]));
        }
        clear_worn(world, target);
        reply = format!("{name}'s whole inventory cleared\n");
    }
    for (i, (flag, label)) in PARTS.iter().enumerate().filter(|(_, p)| given.iter().any(|g| g == p.0)) {
        let cleared = match i {
            0 => clear(world, target, |c| Some(&mut c.0[MAIN])),
            1 => clear(world, target, |c| Some(&mut c.0[BELT])),
            2 => clear_worn(world, target),
            _ => clear(world, target, backpack_contents),
        };
        if cleared {
            reply.push_str(&format!("Cleared {name}'s {label}\n"));
        } else {
            tracing::debug!("clearinventory: no container for {flag}");
        }
    }
    crate::entity::player_clothing::sv_clothing_changed(world, target);
    crate::item::removes::do_removes(world);
    Some(reply)
}

fn backpack_contents(c: &mut Containers) -> Option<&mut ItemContainer> {
    let i = c.0[WEAR].slot(BACKPACK_SLOT)?;
    c.0[WEAR].items[i].contents.as_deref_mut()
}

fn clear_worn(world: &mut World, player: Entity) -> bool {
    if world.get::<PlayerInventory>(player).is_some_and(|i| !i.containers.0[WEAR].items.is_empty()) {
        crate::entity::player_inv_events::on_clothing_changed(world, player);
    }
    clear(world, player, |c| Some(&mut c.0[WEAR]))
}

/// `ItemContainer.Clear` of one of `player`'s containers; `false`: there is none.
fn clear(world: &mut World, player: Entity, which: impl Fn(&mut Containers) -> Option<&mut ItemContainer>) -> bool {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return false };
    let Some(c) = which(&mut inv.containers) else { return false };
    let items = std::mem::take(&mut c.items);
    // Clear returns before its MarkDirty when there is nothing.
    c.dirty |= !items.is_empty();
    for item in &items {
        crate::building::pay::remove_item(world, item);
    }
    true
}
