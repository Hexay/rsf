//! Creating stacks and placing new items: `Item.SplitItem`, `PlayerInventory.GiveItem`.

use super::Item;
use super::moves::{BELT, Containers, MAIN, MoveOpts, Moving};
use crate::truth::ItemDefinitions;
use crate::truth::items::def_flags;

impl Containers {
    /// port: Item.SplitItem — `n` off the stack as a new item (`uid`), ownership migrated.
    #[crate::probe::hit]
    pub fn split(
        &mut self,
        defs: &ItemDefinitions,
        uid: u64,
        n: i32,
        new_uid: u64,
    ) -> Option<Item> {
        let (c, i) = self.find(uid)?;
        let src = &mut self.0[c].items[i];
        if n <= 0 || n >= src.amount {
            return None;
        }
        let def = defs.get(src.itemid)?;
        src.amount -= n;
        let mut out = Item::new(new_uid, def, n, src.skin);
        src.migrate_ownership(&mut out, n);
        self.0[c].dirty = true;
        Some(out)
    }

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
        let container = container.or_else(|| self.ideal_pickup_container(defs, &item));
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
    fn ideal_pickup_container(&self, defs: &ItemDefinitions, item: &Item) -> Option<usize> {
        if item.stackable > 1 {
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
