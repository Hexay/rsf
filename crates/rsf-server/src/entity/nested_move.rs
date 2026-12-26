//! `PlayerInventory.MoveItem` where the item or the target container sits inside one of the player's
//! own items (a gun's mods, a worn backpack): both containers are lifted out, moved between as two
//! top ones ([`super::rpc_inventory`]'s move), and put back.
//! TODO(exact): a contents container's `maxStackSize` splits.

use bevy_ecs::prelude::*;

use super::inventory::PlayerInventory;
use super::rpc_inventory::{move_within, reparented};
use super::{NetId, NetIndex, NetIds};
use crate::item::container::Accept;
use crate::item::gate::Gate;
use crate::item::give::SplitAnswer;
use crate::item::moves::Containers;
use crate::item::{Item, ItemContainer};
use crate::loot::nested;
use crate::truth::ItemDefinitions;

pub struct Move {
    pub uid: u64,
    pub from: u64,
    pub to: u64,
    pub slot: i32,
    pub amount: i32,
}

/// Where a lifted container goes back: a top one, or the item it is the contents of.
enum Place {
    Top(usize),
    In(u64),
}

fn empty(like: &ItemContainer) -> ItemContainer {
    ItemContainer { uid: 0, items: Vec::new(), dirty: false, unsent: false, ..like.clone() }
}

fn lift(cs: &mut Containers, uid: u64) -> Option<(Place, ItemContainer)> {
    if let Some(i) = cs.container_of_uid(uid) {
        let hole = empty(&cs.0[i]);
        return Some((Place::Top(i), std::mem::replace(&mut cs.0[i], hole)));
    }
    let owner = nested::owner(cs, uid)?.uid;
    let c = nested::item_mut(cs, owner)?.contents.take()?;
    Some((Place::In(owner), *c))
}

/// False when the item it belongs in left the inventory's tree.
fn put(cs: &mut Containers, (place, c): (Place, ItemContainer)) -> bool {
    match place {
        Place::Top(i) => cs.0[i] = c,
        Place::In(owner) => match nested::item_mut(cs, owner) {
            Some(i) => i.contents = Some(Box::new(c)),
            None => return false,
        },
    }
    true
}

/// The move on `cs`; nothing changes when an item would end up inside itself (`Item.CanMoveTo`'s `IsChildContainer`).
pub(super) fn shift(defs: &ItemDefinitions, cs: &mut Containers, m: &Move, split: Option<u64>, answer: Option<&SplitAnswer>, gate: &mut Gate) -> bool {
    let into_itself = nested::item(cs, m.uid).and_then(|i| i.contents.as_deref()).is_some_and(|c| nested::container(c, m.to).is_some());
    if into_itself {
        return false;
    }
    let mut next = cs.clone();
    let from_is_inner = nested::find(cs, m.to).is_some_and(|t| nested::container(t, m.from).is_some());
    let mut lifted = Vec::new();
    let order = if from_is_inner { [m.from, m.to] } else { [m.to, m.from] };
    for uid in order.into_iter().take(if m.from == m.to { 1 } else { 2 }) {
        let Some(l) = lift(&mut next, uid) else { return false };
        lifted.push(l);
    }
    let hole = empty(&lifted[0].1);
    let mut view = Containers([hole.clone(), hole.clone(), hole.clone()]);
    for (i, l) in lifted.iter_mut().enumerate() {
        view.0[i] = std::mem::replace(&mut l.1, hole.clone());
    }
    let accepts = view.0.each_ref().map(|c| c.accept);
    for c in &mut view.0 {
        if cs.0.iter().any(|top| nested::closed_backpack(top, defs, c.uid)) {
            c.accept = Accept::Closed;
        }
    }
    let at = |uid: u64| view.container_of_uid(uid);
    let (Some(from), Some(to)) = (at(m.from), at(m.to)) else { return false };
    let done = move_within(defs, &mut view, m.uid, from, to, m.slot, m.amount, split, answer, gate);
    for (i, l) in lifted.iter_mut().enumerate() {
        std::mem::swap(&mut l.1, &mut view.0[i]);
        l.1.accept = accepts[i];
    }
    let whole = lifted.into_iter().rev().all(|l| put(&mut next, l));
    if whole {
        *cs = next;
    }
    done && whole
}

pub(super) fn places(cs: &Containers, m: &Move) -> Vec<(u64, u64, i32)> {
    let mut uids = vec![m.from, m.to];
    uids.dedup();
    let items = |uid| nested::find(cs, uid).into_iter().flat_map(move |c| c.items.iter().map(move |i| (i.uid, uid, i.position)));
    uids.into_iter().flat_map(items).collect()
}

/// Each `onItemAddedRemoved` of a gun's contents: `BaseProjectile.ModsChanged`.
pub(super) fn mods_changed(world: &mut World, player: Entity, container: u64, times: usize) {
    let gun = world
        .get::<PlayerInventory>(player)
        .and_then(|i| nested::owner(&i.containers, container))
        .and_then(|i| world.resource::<NetIndex>().0.get(&NetId(i.held_entity)).copied());
    if let Some(gun) = gun {
        (0..times).for_each(|_| crate::guns::mods_changed::mods_changed(world, gun));
    }
}

/// Item.RemoveConflictingSlots of the item that arrived in a gun's contents; how many it pushed out.
pub(super) fn push_out_conflicting(world: &mut World, player: Entity, m: &Move) -> usize {
    let out = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        let c = inv.containers.0.iter_mut().find_map(|c| nested::container_mut(c, m.to))?;
        Some(nested::take_conflicting(c, &defs, m.uid))
    });
    let out = out.unwrap_or_default();
    let n = out.len();
    nested::give_conflicting(world, player, out);
    n
}

/// MoveItem's split and move, then each re-parented item's `OnParentChanged`.
/// Whether MoveItem then flushes (`rpc_inventory::flush`).
pub(super) fn run(world: &mut World, player: Entity, m: &Move, item: &Item) -> bool {
    let split = (item.amount > m.amount).then(|| world.resource_mut::<NetIds>().take().0);
    let answer = split.and_then(|_| crate::plugins::stack_hooks::item_split(world, player, item, m.amount));
    let Some(before) = world.get::<PlayerInventory>(player).map(|i| places(&i.containers, m)) else { return false };
    let mut gate = crate::plugins::item_hooks::settle_accept(world, Some(player), |w, gate| {
        let Some(mut cs) = w.get::<PlayerInventory>(player).map(|i| i.containers.clone()) else { return };
        shift(w.resource::<ItemDefinitions>(), &mut cs, m, split, answer.as_ref(), gate);
    });
    let done = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        world.get_mut::<PlayerInventory>(player).is_some_and(|mut inv| shift(&defs, &mut inv.containers, m, split, answer.as_ref(), &mut gate))
    });
    let Some(after) = world.get::<PlayerInventory>(player).map(|i| places(&i.containers, m)) else { return false };
    let moved = reparented(&before, &after, m.uid);
    let pushed = if m.from != m.to && moved.contains(&m.uid) { push_out_conflicting(world, player, m) } else { 0 };
    super::held_parent::swapped_within_player(world, player, &moved);
    let part = split.filter(|s| after.iter().any(|a| a.0 == *s));
    if let Some(s) = part {
        super::held_parent::on_split_to_player(world, player, s);
    }
    if m.from != m.to {
        mods_changed(world, player, m.from, moved.len());
        mods_changed(world, player, m.to, moved.len() + pushed + usize::from(part.is_some()));
    }
    done
}
