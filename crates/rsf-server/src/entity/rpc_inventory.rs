//! `PlayerInventory`'s client RPCs (all `FromOwner`, no CallsPerSecond in vanilla): MoveItem,
//! ItemCmd (SwapHotbar: `swap_hotbar`). Every check vanilla makes before touching an item is made here; the
//! ones whose subject M2 lacks (loot panels, restraints, transfers, wounded state, backpacks)
//! pass by construction and are named in each port line.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_net::{NetReader, NetResult};

use super::inventory::{PlayerInventory, server_update, update_active_item};
use super::NetIds;
use crate::building::errors::show_toast;
use crate::item::{Item, ItemContainer, item_flags};
use crate::item::gate::Gate;
use crate::item::moves::{BELT, Containers, MAIN, MoveOpts, Moving, WEAR};
use crate::loot::nested;
use crate::plugins::action_hooks::MoveArgs;
use crate::truth::ItemDefinitions;

pub use super::rpc_item_cmd::item_cmd;

pub const MOVE_ITEM: u32 = 3_041_092_525;
pub const ITEM_CMD: u32 = 3_482_449_460;
pub const SWAP_HOTBAR: u32 = 4_227_594_113;
/// `ItemMoveModifier.Alt`.
const MODIFIER_ALT: i32 = 2;
/// `PlayerInventoryErrors.InvalidItem` / `InvalidContainer`.
const INVALID_ITEM: (&str, &str) = ("error_invaliditem", "Invalid item");
pub const INVALID_CONTAINER:(&str, &str) = ("error_invalidcontainer", "Invalid container");

/// port: PlayerInventory.MoveItem — args `ItemID, ItemContainerID, Int8 slot, UInt32 amount,
/// Int32 modifier`. Checks in vanilla's order: slot ≥ -1, the item is one of ours, neither it
/// nor its container locked, the player unrestrained (which leaves CanMoveItemsFrom nothing to
/// refuse here), amount clamped to [1, MaxStackable], the active item holstered first, the target container ours, unlocked,
/// accepting player input; swap only between input-accepting containers. No loot containers or
/// backpack yet, so an invalid container id resolves via `GetIdealContainer`'s player branch.
#[crate::probe::hit]
pub fn move_item(world: &mut World, player: Entity, args: &[u8]) -> NetResult<()> {
    if super::flags_port::is_transferring(world, player) {
        return Ok(());
    }
    let mut r = NetReader::new(args);
    let (uid, container, slot) = (r.u64()?, r.u64()?, i32::from(r.i8()?));
    if slot < -1 {
        return Ok(());
    }
    let mut amount = r.u32()? as i32;
    let modifier = r.i32()?;
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return Ok(());
    };
    let cs = &inv.containers;
    let (Some(parent), Some(item)) = (nested::parent(cs, uid), nested::item(cs, uid).cloned()) else {
        tracing::debug!(target: "rsf_server::validate", "MoveItem: no item {uid}");
        show_toast(world, player, INVALID_ITEM, &[]);
        return Ok(());
    };
    let refused = item.has_flag(item_flags::IS_LOCKED) || parent.is_locked() || super::player_stall::is_restrained_or_surrendering(world, player);
    let (max_stack, active, from_uid) = (parent.max_stackable(&item), inv.active_item == uid, parent.uid);
    // None: inside one of the player's items
    let from = cs.container_of_uid(from_uid);
    let m = MoveArgs { uid, container, slot, amount, modifier };
    if crate::plugins::action_hooks::can_move_item(world, player, &m, None) || refused {
        return Ok(());
    }
    if amount <= 0 {
        amount = item.amount;
    }
    let max_stack = crate::plugins::stack_hooks::max_stackable(world, from_uid, &item, max_stack).unwrap_or(max_stack);
    amount = amount.mono_clamp(1, max_stack.max(1));
    if active {
        update_active_item(world, player, 0);
    }
    // An invalid container with a loot panel open goes to the loot source unless Alt is held;
    // a StorageContainer has no ideal container, so its containers take the whole item, and vanilla
    // returns without ServerUpdate (the next InventoryUpdate sends).
    if crate::deployable::car_lift::loot::move_to(world, player, container, uid, slot, modifier) {
        return Ok(());
    }
    if container == 0
        && modifier & MODIFIER_ALT == 0
        && let Some(src) = crate::loot::deposit::open_loot(world, player)
    {
        crate::loot::deposit::move_to_loot(world, player, src, 0, uid, -1, item.amount);
        return Ok(());
    }
    let to_uid = if container == 0 {
        match ideal_container(world, player, from, from_uid, &item) {
            Some(c) => c,
            None => return give_back(world, player, uid),
        }
    } else {
        container
    };
    let Some(inv) = world.get::<PlayerInventory>(player) else { return Ok(()) };
    if nested::find(&inv.containers, to_uid).is_none() {
        match crate::loot::deposit::looted_container(world, player, to_uid) {
            Some(src) => {
                let amount = crate::loot::deposit::clamped(world, player, src, to_uid, amount);
                crate::loot::deposit::move_to_loot(world, player, src, to_uid, uid, slot, amount);
                let gone = world.get::<PlayerInventory>(player).is_none_or(|i| nested::item(&i.containers, uid).is_none());
                // TODO(exact): a split refused by a locked loot container is flushed too.
                if gone || amount < item.amount {
                    flush(world, player);
                }
            }
            None => {
                tracing::debug!(target: "rsf_server::validate", "MoveItem: no container {to_uid}");
                show_toast(world, player, INVALID_CONTAINER, &[]);
            }
        }
        return Ok(());
    }
    let (Some(from), Some(to)) = (from, inv.containers.container_of_uid(to_uid)) else {
        let amount = nested::find(&inv.containers, to_uid).map_or(amount, |c| c.limit(amount));
        let m = super::nested_move::Move { uid, from: from_uid, to: to_uid, slot, amount };
        if super::nested_move::run(world, player, &m, &item) {
            flush(world, player);
        }
        return Ok(());
    };
    // SplitItem → CreateByItemID takes the next uid only when it splits.
    let split_uid = (item.amount > amount).then(|| world.resource_mut::<NetIds>().take().0);
    let parked = split_uid.is_some() && split_parks(world, player, &item, from, to, slot);
    let open = world.get::<PlayerInventory>(player).is_some_and(|i| !i.containers.0[to].is_locked() && !i.containers.0[to].input_blocked());
    let answer = split_uid.filter(|_| open).and_then(|_| crate::plugins::stack_hooks::item_split(world, player, &item, amount));
    let mut before = item_places(world, player);
    // the parked part swaps from `from`: with an item of that container too, only this shows the swap
    before.extend(split_uid.filter(|_| parked).map(|s| (s, from, i32::MIN)));
    let mut gate = crate::plugins::item_hooks::settle_accept(world, Some(player), |w, gate| {
        let Some(mut cs) = w.get::<PlayerInventory>(player).map(|i| i.containers.clone()) else { return };
        move_within(w.resource::<ItemDefinitions>(), &mut cs, uid, from, to, slot, amount, split_uid, answer.as_ref(), gate);
    });
    let done = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        world
            .get_mut::<PlayerInventory>(player)
            .is_some_and(|mut inv| move_within(&defs, &mut inv.containers, uid, from, to, slot, amount, split_uid, answer.as_ref(), &mut gate))
    });
    let after = item_places(world, player);
    let moved = reparented(&before, &after, split_uid.filter(|_| parked).unwrap_or(uid));
    let split = split_uid.and_then(|s| after.iter().find(|a| a.0 == s).copied());
    // A split parked in the source container first gets its held entity there, then swaps:
    // MoveToContainer's RemoveFromContainer + insert re-parent it once more.
    if let Some((s, _, _)) = split.filter(|_| parked) {
        super::held_parent::on_split_to_player(world, player, s);
    }
    super::held_parent::swapped_within_player(world, player, &moved);
    if let Some((s, _, _)) = split.filter(|_| !parked) {
        super::held_parent::on_split_to_player(world, player, s);
    }
    if done {
        flush(world, player);
    }
    Ok(())
}

/// What `MoveItem` ends in after a split, or a move that succeeded: `DoRemoves`, `ServerUpdate(0)`.
pub(crate) fn flush(world: &mut World, player: Entity) {
    crate::item::removes::do_removes(world);
    server_update(world, player);
}

/// MoveItem's split into an occupied slot it cannot stack onto: the part goes into the source
/// container first (`move_within`).
fn split_parks(world: &World, player: Entity, item: &Item, from: usize, to: usize, slot: i32) -> bool {
    let (Some(inv), defs) = (world.get::<PlayerInventory>(player), world.resource::<ItemDefinitions>()) else {
        return false;
    };
    let cs = &inv.containers;
    cs.0[to]
        .slot(slot)
        .is_some_and(|s| !cs.can_stack(defs, item, Some(from), &cs.0[to].items[s], &mut Gate::open()))
}

/// The items of a move (each with its container and slot) that were re-parented: a move to another
/// container, and both items of a swap (even within one container); a plain reposition keeps its
/// parent. The displaced item goes first.
pub(super) fn reparented<C: PartialEq + Copy>(before: &[(u64, C, i32)], after: &[(u64, C, i32)], uid: u64) -> Vec<u64> {
    let changed: Vec<(u64, bool)> = before
        .iter()
        .filter_map(|&(i, c, s)| {
            let &(_, c2, s2) = after.iter().find(|a| a.0 == i)?;
            (c2 != c || s2 != s).then_some((i, c2 != c))
        })
        .collect();
    let swap = changed.len() >= 2;
    let mut moved: Vec<u64> = changed.into_iter().filter(|&(_, other)| other || swap).map(|(i, _)| i).collect();
    moved.sort_by_key(|&i| i == uid);
    moved
}

/// Each of the player's items with its container and slot.
fn item_places(world: &World, player: Entity) -> Vec<(u64, usize, i32)> {
    world.get::<PlayerInventory>(player).map_or_else(Vec::new, |inv| {
        inv.containers
            .0
            .iter()
            .enumerate()
            .flat_map(|(c, cont)| cont.items.iter().map(move |i| (i.uid, c, i.position)))
            .collect()
    })
}

/// The split/move tail of MoveItem on one inventory; whether MoveItem then flushes.
#[allow(clippy::too_many_arguments)]
pub(super) fn move_within(
    defs: &ItemDefinitions,
    cs: &mut Containers,
    uid: u64,
    from: usize,
    to: usize,
    slot: i32,
    amount: i32,
    split_uid: Option<u64>,
    answer: Option<&crate::item::give::SplitAnswer>,
    gate: &mut Gate,
) -> bool {
    let target = &cs.0[to];
    if target.is_locked() || target.input_blocked() {
        return false;
    }
    let allow_swap = !target.input_blocked() && !cs.0[from].input_blocked();
    let Some(item) = cs.item(uid).cloned() else {
        return false;
    };
    let opts = MoveOpts {
        allow_swap,
        ..MoveOpts::default()
    };
    if let Some(new_uid) = split_uid {
        let Some(part) = cs.split_with(defs, uid, amount, new_uid, answer) else {
            return false;
        };
        let part_uid = part.uid;
        let occupied = cs.0[to].slot(slot).map(|s| cs.0[to].items[s].clone());
        let mut part = Moving::Loose(part);
        if let Some(o) = occupied
            && !cs.can_stack(defs, &item, Some(from), &o, &mut Gate::open())
        {
            let back = MoveOpts {
                allow_stack: false,
                allow_swap: false,
                ..opts
            };
            match cs.move_to_container_gated(defs, part, from, -1, back, gate) {
                Ok(true) => {
                    part = Moving::In {
                        container: from,
                        uid: part_uid,
                    }
                }
                Ok(false) => return true,
                Err(p) => {
                    merge_back(cs, uid, from, p.amount);
                    return true;
                }
            }
        }
        let moved = cs.move_to_container_gated(defs, part, to, slot, opts, gate);
        match moved {
            Ok(true) => {}
            Ok(false) => {
                if let Some((c, _)) = cs.find(part_uid)
                    && let Some(p) = cs.0[c].remove(part_uid)
                {
                    merge_back(cs, uid, from, p.amount);
                }
            }
            Err(p) => merge_back(cs, uid, from, p.amount),
        }
        return true;
    }
    matches!(cs.move_to_container_gated(defs, Moving::In { container: from, uid }, to, slot, opts, gate), Ok(true))
}

/// `item.amount += item2.amount; item2.Remove()` after a failed split move.
fn merge_back(cs: &mut Containers, uid: u64, from: usize, n: i32) {
    if let Some(i) = cs.0[from].find(uid) {
        cs.0[from].items[i].amount += n;
        cs.0[from].dirty = true;
    }
}

/// port: BasePlayer.GetIdealContainer — the player's own branch: the active item's contents where
/// they accept it (a mod into the gun in hand), wearables with `equipOnRightClick` to wear (TODO: the
/// flag is not in the truth dump; every wearable is treated so), main → belt, wear and belt → main,
/// none from inside an item. TODO(exact): `ItemMoveModifier.BackpackOpen`.
#[crate::probe::hit]
fn ideal_container(world: &World, player: Entity, from: Option<usize>, from_uid: u64, item: &Item) -> Option<u64> {
    let (inv, defs) = (world.get::<PlayerInventory>(player)?, world.resource::<ItemDefinitions>());
    let cs = &inv.containers;
    let held = cs.item(inv.active_item).and_then(|i| i.contents.as_deref());
    let closed = |c: &ItemContainer| cs.0.iter().any(|top| nested::closed_backpack(top, defs, c.uid));
    if let Some(c) = held.filter(|c| c.uid != from_uid && c.capacity > 0 && !closed(c) && c.can_accept_item(defs, item, -1)) {
        return Some(c.uid);
    }
    let in_worn_backpack = || nested::owner(cs, from_uid).is_some_and(|b| cs.0[WEAR].find(b.uid).is_some());
    if defs.get(item.itemid).is_some_and(|d| d.wearable) && from != Some(WEAR) && (from.is_some() || !in_worn_backpack()) {
        return Some(cs.0[WEAR].uid);
    }
    match from {
        Some(MAIN) => Some(cs.0[BELT].uid),
        Some(WEAR | BELT) => Some(cs.0[MAIN].uid),
        _ => None,
    }
}

/// `GiveItem(item, modifier)` when no ideal container exists.
fn give_back(world: &mut World, player: Entity, uid: u64) -> NetResult<()> {
    let given = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        let mut next = inv.containers.clone();
        let item = next.0.iter_mut().find_map(|c| nested::holder_mut(c, uid))?.remove(uid)?;
        next.give(&defs, item, None).ok()?;
        inv.containers = next;
        Some(())
    });
    if given.is_some() {
        super::held_parent::moved_within_player(world, player, uid);
    }
    Ok(())
}
