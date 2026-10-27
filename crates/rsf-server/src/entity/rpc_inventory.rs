//! `PlayerInventory`'s client RPCs (all `FromOwner`, no CallsPerSecond in vanilla): MoveItem,
//! ItemCmd, SwapHotbar. Every check vanilla makes before touching an item is made here; the
//! ones whose subject M2 lacks (loot panels, restraints, transfers, wounded state, backpacks)
//! pass by construction and are named in each port line.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};

use super::inventory::{PlayerInventory, server_update, update_active_item};
use super::player::{Player, flags};
use super::{NetIds, Transform, world_item};
use crate::item::container_flags::IS_LOCKED;
use crate::item::item_flags;
use crate::item::moves::{BELT, MAIN, MoveOpts, Moving, WEAR};
use crate::math::Vec3;
use crate::truth::ItemDefinitions;

pub const MOVE_ITEM: u32 = 3_041_092_525;
pub const ITEM_CMD: u32 = 3_482_449_460;
pub const SWAP_HOTBAR: u32 = 4_227_594_113;
/// `PlayerEyes.EyeOffset` (standing).
const EYE_HEIGHT: f32 = 1.5;

/// port: PlayerInventory.MoveItem — args `ItemID, ItemContainerID, Int8 slot, UInt32 amount,
/// Int32 modifier`. Checks in vanilla's order: slot ≥ -1, the item is one of ours, neither it
/// nor its container locked (restraint/CanMoveItemsFrom/transfer: none in M2), amount clamped
/// to [1, MaxStackable], the active item holstered first, the target container ours, unlocked,
/// accepting player input; swap only between input-accepting containers. No loot containers or
/// backpack yet, so an invalid container id resolves via `GetIdealContainer`'s player branch.
pub fn move_item(world: &mut World, player: Entity, args: &[u8]) -> NetResult<()> {
    let mut r = NetReader::new(args);
    let (uid, container, slot) = (r.u64()?, r.u64()?, i32::from(r.i8()?));
    if slot < -1 {
        return Ok(());
    }
    let mut amount = r.u32()? as i32;
    let _modifier = r.i32()?;
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return Ok(());
    };
    let cs = &inv.containers;
    let Some((from, i)) = cs.find(uid) else {
        return Ok(()); // TODO ShowToast(InvalidItem)
    };
    let item = cs.0[from].items[i].clone();
    if item.has_flag(item_flags::IS_LOCKED) || cs.0[from].is_locked() {
        return Ok(());
    }
    if amount <= 0 {
        amount = item.amount;
    }
    amount = amount.clamp(1, cs.0[from].max_stackable(&item).max(1));
    if inv.active_item == uid {
        update_active_item(world, player, 0);
    }
    let to = if container == 0 {
        match ideal_container(world, from, item.itemid) {
            Some(c) => c,
            None => return give_back(world, player, uid, from),
        }
    } else {
        let Some(to) = world
            .get::<PlayerInventory>(player)
            .and_then(|i| i.containers.container_of_uid(container))
        else {
            if let Some(src) = crate::loot::deposit::looted_container(world, player, container) {
                crate::loot::deposit::move_to_loot(world, player, src, uid, slot, amount);
                server_update(world, player);
            }
            return Ok(()); // TODO ShowToast(InvalidContainer)
        };
        to
    };
    // SplitItem → CreateByItemID takes the next uid only when it splits.
    let split_uid = (item.amount > amount).then(|| world.resource_mut::<NetIds>().take().0);
    let before = item_places(world, player);
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
            move_within(&defs, &mut inv, uid, from, to, slot, amount, split_uid);
        }
    });
    let after = item_places(world, player);
    // Re-parented: a move to another container, and both items of a swap (even within one
    // container); a plain reposition keeps its parent. The displaced item goes first.
    let changed: Vec<(u64, bool)> = before
        .iter()
        .filter_map(|&(i, c, s)| {
            let &(_, c2, s2) = after.iter().find(|a| a.0 == i)?;
            (c2 != c || s2 != s).then_some((i, c2 != c))
        })
        .collect();
    let swap = changed.len() >= 2;
    let mut moved: Vec<u64> = changed
        .into_iter()
        .filter(|&(_, other_container)| other_container || swap)
        .map(|(i, _)| i)
        .collect();
    moved.sort_by_key(|&i| i == uid);
    for item in moved {
        super::held_parent::moved_within_player(world, player, item);
    }
    if let Some(split) = split_uid.filter(|s| after.iter().any(|a| a.0 == *s)) {
        super::held_parent::on_split_to_player(world, player, split);
    }
    server_update(world, player);
    Ok(())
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

/// The split/move tail of MoveItem on one inventory.
#[allow(clippy::too_many_arguments)]
fn move_within(
    defs: &ItemDefinitions,
    inv: &mut PlayerInventory,
    uid: u64,
    from: usize,
    to: usize,
    slot: i32,
    amount: i32,
    split_uid: Option<u64>,
) {
    let cs = &mut inv.containers;
    let target = &cs.0[to];
    if target.is_locked() || target.input_blocked() {
        return;
    }
    let allow_swap = !target.input_blocked() && !cs.0[from].input_blocked();
    let Some(item) = cs.item(uid).cloned() else {
        return;
    };
    let opts = MoveOpts {
        allow_swap,
        ..MoveOpts::default()
    };
    if let Some(new_uid) = split_uid {
        let Some(part) = cs.split(defs, uid, amount, new_uid) else {
            return;
        };
        let part_uid = part.uid;
        let occupied = cs.0[to].slot(slot).map(|s| cs.0[to].items[s].clone());
        let mut part = Moving::Loose(part);
        if let Some(o) = occupied
            && !cs.can_stack(defs, &item, Some(from), &o)
        {
            let back = MoveOpts {
                allow_stack: false,
                allow_swap: false,
                ..opts
            };
            match cs.move_to_container(defs, part, from, -1, back) {
                Ok(true) => {
                    part = Moving::In {
                        container: from,
                        uid: part_uid,
                    }
                }
                Ok(false) => return,
                Err(p) => return merge_back(cs, uid, from, p.amount),
            }
        }
        let moved = cs.move_to_container(defs, part, to, slot, opts);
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
        return;
    }
    _ = cs.move_to_container(
        defs,
        Moving::In {
            container: from,
            uid,
        },
        to,
        slot,
        opts,
    );
}

/// `item.amount += item2.amount; item2.Remove()` after a failed split move.
fn merge_back(cs: &mut crate::item::moves::Containers, uid: u64, from: usize, n: i32) {
    if let Some(i) = cs.0[from].find(uid) {
        cs.0[from].items[i].amount += n;
        cs.0[from].dirty = true;
    }
}

/// port: BasePlayer.GetIdealContainer — the player's own branch: wearables with
/// `equipOnRightClick` to wear (TODO: the flag is not in the truth dump; every wearable is
/// treated so), main → belt, wear and belt → main.
fn ideal_container(world: &World, from: usize, itemid: i32) -> Option<usize> {
    let wearable = world
        .resource::<ItemDefinitions>()
        .get(itemid)
        .is_some_and(|d| d.wearable);
    if wearable && from != WEAR {
        return Some(WEAR);
    }
    match from {
        MAIN => Some(BELT),
        WEAR | BELT => Some(MAIN),
        _ => None,
    }
}

/// `GiveItem(item, modifier)` when no ideal container exists.
fn give_back(world: &mut World, player: Entity, uid: u64, from: usize) -> NetResult<()> {
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
            && let Some(item) = inv.containers.0[from].remove(uid)
            && let Err(item) = inv.containers.give(&defs, item.clone(), None)
        {
            _ = inv.containers.0[from].insert(item);
        }
    });
    server_update(world, player);
    Ok(())
}

/// port: PlayerInventory.ItemCmd — args `ItemID, String command`, for "drop" an optional
/// `Int32 amount` and `Float` angle (`GetDropVelocity`). Locked items refuse; drop splits a
/// partial amount, then the `drop_item` gesture. Any other command comes back as
/// `(item uid, command)`: the caller runs `Item.ServerCommand`, then `ServerUpdate`. TODO: the
/// body→eyes line-of-sight check needs rsf-physics (W3).
pub fn item_cmd(world: &mut World, player: Entity, args: &[u8]) -> NetResult<Option<(u64, String)>> {
    let mut r = NetReader::new(args);
    let uid = r.u64()?;
    let cmd = r.string()?;
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return Ok(None);
    };
    let Some((from, i)) = inv.containers.find(uid) else {
        return Ok(None);
    };
    let item = inv.containers.0[from].items[i].clone();
    if item.has_flag(item_flags::IS_LOCKED) || inv.containers.0[from].flags & IS_LOCKED != 0 {
        return Ok(None);
    }
    if cmd != "drop" {
        return Ok(Some((uid, cmd)));
    }
    let amount = if r.remaining() >= 4 {
        r.i32()?
    } else {
        item.amount
    };
    let angle = if r.remaining() >= 4 { r.f32()? } else { 0.0 };
    let velocity = crate::item_physics::velocity::item_cmd_drop(world, player, angle);
    let eyes = world.get::<Transform>(player).map_or(Vec3::ZERO, |t| {
        Vec3::new(t.position.x, t.position.y + EYE_HEIGHT, t.position.z)
    });
    if inv.active_item == uid {
        update_active_item(world, player, 0);
    }
    let split_uid = (amount < item.amount).then(|| world.resource_mut::<NetIds>().take().0);
    let dropped = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        if let Some(new_uid) = split_uid {
            inv.containers.split(&defs, uid, amount.max(1), new_uid)
        } else {
            inv.containers.0[from].remove(uid)
        }
    });
    if let Some(mut d) = dropped {
        super::held_parent::on_left_player(world, &mut d);
        world_item::drop_moving(world, d, eyes, velocity);
    }
    super::rpc::signal_broadcast(world, player, super::rpc::SIGNAL_GESTURE, "drop_item", 0);
    server_update(world, player);
    Ok(None)
}

/// port: PlayerInventory.SwapHotbar — admin/developer only; SwapHotbarWithMainRow not ported
/// (TODO), so it only gates.
pub fn swap_hotbar(world: &World, player: Entity) {
    let admin = world
        .get::<Player>(player)
        .is_some_and(|p| p.has(flags::IS_ADMIN) || p.has(flags::IS_DEVELOPER));
    if admin {
        tracing::info!("SwapHotbar from an admin: SwapHotbarWithMainRow not ported");
    }
}
