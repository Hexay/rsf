//! Creating stacks and placing new items: `Item.SplitItem`, `PlayerInventory.GiveItem`.

use super::Item;
use super::moves::{BELT, Containers, MAIN, MoveOpts, Moving};
use crate::truth::ItemDefinitions;
use crate::truth::items::def_flags;

impl Containers {
    /// [`split_item`] on item `uid`, no plugin answer.
    pub fn split(&mut self, defs: &ItemDefinitions, uid: u64, n: i32, new_uid: u64) -> Option<Item> {
        self.split_with(defs, uid, n, new_uid, None)
    }

    /// [`split_item`] on item `uid`.
    pub fn split_with(&mut self, defs: &ItemDefinitions, uid: u64, n: i32, new_uid: u64, answer: Option<&SplitAnswer>) -> Option<Item> {
        let (c, i) = self.find(uid)?;
        let out = split_item(defs, &mut self.0[c].items[i], n, new_uid, answer)?;
        self.0[c].dirty = true;
        Some(out)
    }
}

/// A plugin's OnItemSplit answer: the source's amount after the call and the item it returned.
#[derive(Clone, Debug)]
pub struct SplitAnswer {
    pub source_amount: i32,
    pub itemid: i32,
    pub amount: i32,
    pub skin: u64,
    pub condition: Option<(f32, f32)>,
}

impl SplitAnswer {
    /// The returned item under `uid`.
    pub fn part(&self, defs: &ItemDefinitions, uid: u64) -> Option<Item> {
        let mut out = Item::new(uid, defs.get(self.itemid)?, self.amount, self.skin);
        out.condition = self.condition.or(out.condition);
        Some(out)
    }

    /// A loot move's source after its part was placed with `rest` left over (vanilla puts that
    /// back on the source): `kept` + `rest`, `kept` = this answer's or vanilla's `amount - take`.
    pub fn source_after(answer: Option<&Self>, amount: i32, take: i32, rest: i32) -> i32 {
        answer.map_or(amount - take, |a| a.source_amount) + rest
    }
}

/// port: Item.SplitItem on `src` — `n` off the stack as a new item (`new_uid`), ownership
/// migrated; `answer` (OnItemSplit past the amount checks) replaces the split.
#[crate::probe::hit]
pub fn split_item(defs: &ItemDefinitions, src: &mut Item, n: i32, new_uid: u64, answer: Option<&SplitAnswer>) -> Option<Item> {
    if n <= 0 || n >= src.amount {
        return None;
    }
    if let Some(a) = answer {
        src.amount = a.source_amount;
        return a.part(defs, new_uid);
    }
    let def = defs.get(src.itemid)?;
    src.amount -= n;
    let mut out = Item::new(new_uid, def, n, src.skin);
    src.migrate_ownership(&mut out, n);
    Some(out)
}

impl Containers {

    /// port: PlayerInventory.GiveItem(Item,ItemMoveModifier,ItemContainer,GiveItemOptions) — the
    /// given container, then main, then the belt (no backpack in M2).
    #[crate::probe::hit]
    pub fn give(
        &mut self,
        defs: &ItemDefinitions,
        item: Item,
        container: Option<usize>,
    ) -> Result<(), Item> {
        self.give_gated(defs, item, container, &mut super::gate::Gate::open())
    }

    /// [`Self::give`] asking `gate` (CanAcceptItem) at each container.
    pub fn give_gated(&mut self, defs: &ItemDefinitions, item: Item, container: Option<usize>, gate: &mut super::gate::Gate) -> Result<(), Item> {
        let container = container.or_else(|| self.ideal_pickup_container(defs, &item, gate));
        let mut item = item;
        for to in container.into_iter().chain([MAIN, BELT]) {
            match self.move_to_container_gated(defs, Moving::Loose(item), to, -1, MoveOpts::default(), gate) {
                Ok(_) => return Ok(()),
                Err(back) => item = back,
            }
        }
        Err(item)
    }

    /// port: PlayerInventory.GetIdealPickupContainer — existing stacks, then the belt for
    /// usable items. TODO wear-on-pickup clothing.
    #[crate::probe::hit]
    fn ideal_pickup_container(&self, defs: &ItemDefinitions, item: &Item, gate: &mut super::gate::Gate) -> Option<usize> {
        if gate.max_stack_loose(item) > 1 {
            for c in [BELT, MAIN] {
                if self.0[c].items.iter().any(|i| i.itemid == item.itemid) {
                    return Some(c);
                }
            }
        }
        let def = defs.get(item.itemid)?;
        let usable = def.usable || def.has_flag(def_flags::PRIORITIZE_BELT);
        (usable && !def.has_flag(def_flags::NOT_STRAIGHT_TO_BELT)).then_some(BELT)
    }
}
