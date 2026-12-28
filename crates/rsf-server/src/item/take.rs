//! Consuming items, the one port crafting (`ItemCrafter`) and building (`Planner`, the hammer)
//! share: `ItemContainer.GetAmount` / `GetOkConditionAmount` / `Take`, `PlayerInventory.GetAmount`
//! / `Take`, `Item.UseItem` (with `ReduceItemOwnership`).

use super::give::{SplitAnswer, split_item};
use super::moves::{BELT, Containers, MAIN, WEAR};
use super::{Item, ItemContainer};
use crate::truth::ItemDefinitions;

/// `Item.SplitItem` as `Take` calls it: `n` off a stack as the returned piece.
pub type Split<'a> = dyn FnMut(&ItemDefinitions, &mut Item, i32) -> Option<Item> + 'a;

/// The usual [`Split`]: [`split_item`] under `new_uid`, with `answer` (OnItemSplit's, keyed by the
/// source's uid) on that stack.
pub fn splitter<'a>(
    mut new_uid: impl FnMut() -> u64 + 'a,
    answer: Option<&'a (u64, SplitAnswer)>,
) -> impl FnMut(&ItemDefinitions, &mut Item, i32) -> Option<Item> + 'a {
    move |defs, src, n| {
        let a = answer.filter(|(u, _)| *u == src.uid).map(|(_, a)| a);
        split_item(defs, src, n, new_uid(), a)
    }
}

/// The stack a take would split and by how much: `run` on a copy of `c`. Exact, as vanilla's
/// Take splits mid-scan before it removes anything.
pub fn split_point(c: &Containers, run: impl FnOnce(&mut Containers, &mut Split)) -> Option<(Item, i32)> {
    let mut at = None;
    run(&mut c.clone(), &mut |_, src: &mut Item, n| {
        at = Some((src.clone(), n));
        None
    });
    at
}

/// What one `Take` wants: `itemid` × `amount`, broken items included or not, redirects or not.
#[derive(Debug, Clone, Copy)]
pub struct Want {
    pub itemid: i32,
    pub amount: i32,
    pub take_broken: bool,
    pub redirect: bool,
}

impl Want {
    /// `ItemContainer.Take(collect, itemid, amount)`'s defaults (broken taken, no redirects).
    pub fn exact(itemid: i32, amount: i32) -> Self {
        Self {
            itemid,
            amount,
            take_broken: true,
            redirect: false,
        }
    }
}

/// port: ItemContainer.GetAmount(int,bool,bool) (`onlyUsableAmounts` reads nothing in this build)
#[crate::probe::hit]
pub fn amount(c: &ItemContainer, defs: &ItemDefinitions, itemid: i32, redirect: bool) -> i32 {
    count(c, defs, itemid, redirect, |_| true)
}

/// port: ItemContainer.GetOkConditionAmount
#[crate::probe::hit]
pub fn ok_condition_amount(
    c: &ItemContainer,
    defs: &ItemDefinitions,
    itemid: i32,
    redirect: bool,
) -> i32 {
    count(c, defs, itemid, redirect, |i| !i.is_broken())
}

fn count(
    c: &ItemContainer,
    defs: &ItemDefinitions,
    itemid: i32,
    redirect: bool,
    ok: impl Fn(&Item) -> bool,
) -> i32 {
    c.items
        .iter()
        .filter(|i| defs.matches_item_id(i.itemid, itemid, redirect) && ok(i))
        .map(|i| i.amount)
        .sum()
}

/// port: PlayerInventory.GetAmount(Int32,Boolean,Boolean) — main + belt + wear, then the
/// backpack's contents when `include_backpack` (no 26139947 caller passes either flag).
#[crate::probe::hit]
pub fn player_amount(c: &Containers, defs: &ItemDefinitions, itemid: i32, include_backpack: bool, redirect: bool) -> i32 {
    if itemid == 0 {
        return 0;
    }
    let worn: i32 = [MAIN, BELT, WEAR].iter().map(|&k| amount(&c.0[k], defs, itemid, redirect)).sum();
    let pack = include_backpack.then(|| backpack_with_inventory(c)).flatten().and_then(|b| b.contents.as_deref());
    worn + pack.map_or(0, |p| amount(p, defs, itemid, redirect))
}

/// port: PlayerInventory.GetAnyBackpack — the wear container's slot 7.
#[crate::probe::hit]
pub fn any_backpack(c: &Containers) -> Option<&Item> {
    let wear = &c.0[WEAR];
    wear.slot(super::container::BACKPACK_SLOT).map(|i| &wear.items[i])
}

/// port: PlayerInventory.GetBackpackWithInventory
#[crate::probe::hit]
pub fn backpack_with_inventory(c: &Containers) -> Option<&Item> {
    any_backpack(c).filter(|b| b.contents.is_some())
}

/// An item `Take` collects: a whole stack (removed after the scan, as vanilla) or a split piece.
enum Taken {
    Whole(u64),
    Piece(Item),
}

/// port: ItemContainer.Take(List,int,int,bool,bool) — exact matches first, then (with
/// `redirect`) items that redirect to the item; a stack larger than what is still needed is split
/// (`SplitItem` through `split`). Returns the amount taken into `collect`.
#[crate::probe::hit(vector = skip("split: a dyn FnMut callback"))]
pub fn take(
    c: &mut Containers,
    k: usize,
    defs: &ItemDefinitions,
    want: Want,
    collect: &mut Vec<Item>,
    split: &mut Split,
) -> i32 {
    let Want {
        itemid,
        amount,
        take_broken,
        redirect,
    } = want;
    let mut num = 0;
    if amount == 0 {
        return 0;
    }
    let mut taken = Vec::new();
    for pass in 0..if redirect { 2 } else { 1 } {
        if num >= amount {
            break;
        }
        let redirected = pass == 1;
        let scan: Vec<(u64, i32, i32, bool)> = c.0[k]
            .items
            .iter()
            .filter(|i| i.is_valid())
            .map(|i| (i.uid, i.itemid, i.amount, i.is_broken()))
            .collect();
        for (uid, id, n, broken) in scan {
            if !defs.matches_item_id(id, itemid, redirect)
                || (id != itemid) != redirected
                || (!take_broken && broken)
            {
                continue;
            }
            let need = amount - num;
            if need <= 0 {
                continue;
            }
            if n > need {
                num += need;
                let cont = &mut c.0[k];
                let piece = cont.find(uid).and_then(|i| split(defs, &mut cont.items[i], need));
                if let Some(piece) = piece {
                    cont.dirty = true;
                    taken.push(Taken::Piece(piece));
                }
                break;
            }
            num += n;
            taken.push(Taken::Whole(uid));
            if num == amount {
                break;
            }
        }
    }
    for t in taken {
        match t {
            Taken::Piece(i) => collect.push(i),
            Taken::Whole(uid) => collect.extend(c.0[k].remove(uid)),
        }
    }
    num
}

/// port: PlayerInventory.Take(List,Int32,Int32) — main, then belt, then wear.
#[crate::probe::hit(vector = skip("split: a dyn FnMut callback"))]
pub fn player_take(
    c: &mut Containers,
    defs: &ItemDefinitions,
    itemid: i32,
    mut amount: i32,
    collect: &mut Vec<Item>,
    split: &mut Split,
) -> i32 {
    let mut num = 0;
    for k in [MAIN, BELT, WEAR] {
        let n = take(c, k, defs, Want::exact(itemid, amount), collect, split);
        num += n;
        amount -= n;
        if amount <= 0 {
            break;
        }
    }
    num
}

/// port: Item.UseItem — a non-positive amount is a no-op; `true` when the item is used up (the
/// caller then `Remove`s it).
#[crate::probe::hit]
pub fn use_item(item: &mut Item, n: i32) -> bool {
    if n <= 0 {
        return false;
    }
    item.amount -= n;
    reduce_ownership(item, n);
    if item.amount <= 0 {
        item.amount = 0;
        return true;
    }
    false
}

/// Whether [`reduce_ownership`] by `n` reaches the oldest share: only then does `TransferOwnership`
/// get to its `MarkDirty`.
pub fn ownership_marks_dirty(item: &Item, n: i32) -> bool {
    item.ownership.as_ref().is_some_and(|s| s.is_empty() || s.iter().skip(1).map(|x| x.amount).sum::<i32>() < n)
}

/// port: Item.ReduceItemOwnership → TransferOwnership(null, amount): the newest shares first. Its
/// `MarkDirty` is the caller's ([`ownership_marks_dirty`]).
#[crate::probe::hit]
pub(crate) fn reduce_ownership(item: &mut Item, mut n: i32) {
    let Some(shares) = item.ownership.as_mut() else {
        return;
    };
    for i in (0..shares.len()).rev() {
        if n <= 0 {
            return;
        }
        let m = shares[i].amount.min(n);
        n -= m;
        shares[i].amount -= m;
        if shares[i].amount == 0 {
            shares.remove(i);
        }
    }
}
