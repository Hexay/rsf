//! Ingredient access over the crafter's containers (`ItemCrafter.containers`: main, then belt):
//! `ItemContainer.Take`, `GetAmount`, `GetOkConditionAmount`, `Item.UseItem`.

use crate::item::Item;
use crate::item::moves::{BELT, Containers, MAIN};
use crate::truth::ItemDefinitions;

/// `PlayerInventory.Initialize`: `crafting.AddContainer(containerMain)`, then the belt.
pub const CRAFT_CONTAINERS: [usize; 2] = [MAIN, BELT];

/// port: ItemCrafter.DoesHaveUsableItem → ItemContainer.GetAmount (redirects allowed;
/// `onlyUsableAmounts` reads nothing in this build).
pub fn usable_amount(c: &Containers, defs: &ItemDefinitions, itemid: i32) -> i32 {
    count(c, defs, itemid, |_| true)
}

/// port: ItemCrafter.DoesHaveOKConditionItem → ItemContainer.GetOkConditionAmount
pub fn ok_condition_amount(c: &Containers, defs: &ItemDefinitions, itemid: i32) -> i32 {
    count(c, defs, itemid, |i| {
        !i.condition.is_some_and(|(c, _)| c <= 0.0)
    })
}

fn count(c: &Containers, defs: &ItemDefinitions, itemid: i32, ok: impl Fn(&Item) -> bool) -> i32 {
    CRAFT_CONTAINERS
        .iter()
        .flat_map(|&k| c.0[k].items.iter())
        .filter(|i| defs.matches_item_id(i.itemid, itemid, true) && ok(i))
        .map(|i| i.amount)
        .sum()
}

/// An item `Take` collects: a whole stack (removed after the scan, as vanilla) or a split piece.
enum Taken {
    Whole(u64),
    Piece(Item),
}

/// What one ingredient needs: `itemid` × `amount`, broken items included or not.
#[derive(Debug, Clone, Copy)]
pub struct Want {
    pub itemid: i32,
    pub amount: i32,
    pub take_broken: bool,
}

/// port: ItemCrafter.CollectIngredient — main, then belt, until the amount is met.
pub fn collect_ingredient(
    c: &mut Containers,
    defs: &ItemDefinitions,
    mut want: Want,
    collect: &mut Vec<Item>,
    new_uid: &mut dyn FnMut() -> u64,
) {
    for k in CRAFT_CONTAINERS {
        want.amount -= take(c, k, defs, want, collect, new_uid);
        if want.amount <= 0 {
            break;
        }
    }
}

/// port: ItemContainer.Take(List,int,int,bool,bool) with `redirectAllowed` — exact matches
/// first, then items that redirect to the item; a stack larger than what is still needed is split
/// (`SplitItem`, the piece's uid from `new_uid`). Returns the amount taken.
pub fn take(
    c: &mut Containers,
    k: usize,
    defs: &ItemDefinitions,
    want: Want,
    collect: &mut Vec<Item>,
    new_uid: &mut dyn FnMut() -> u64,
) -> i32 {
    let Want {
        itemid,
        amount,
        take_broken,
    } = want;
    let mut num = 0;
    if amount == 0 {
        return 0;
    }
    let mut taken = Vec::new();
    for pass in 0..2 {
        if num >= amount {
            break;
        }
        let redirected = pass == 1;
        let scan: Vec<(u64, i32, i32, bool)> = c.0[k]
            .items
            .iter()
            .map(|i| (i.uid, i.itemid, i.amount, i.is_broken()))
            .collect();
        for (uid, id, n, broken) in scan {
            if !defs.matches_item_id(id, itemid, true)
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
                if let Some(piece) = c.split(defs, uid, need, new_uid()) {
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

/// port: Item.UseItem — a non-positive amount is a no-op; at zero the item is gone (`Remove`).
pub fn use_item(item: &mut Item, n: i32) {
    if n > 0 {
        item.amount = (item.amount - n).max(0);
    }
}
