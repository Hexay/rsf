//! A player's three containers and the item moves between them: `Item.MoveToContainer`,
//! `SplitItem`, `CanStack`, `CanMoveTo`, `PlayerInventory.GiveItem`.

use super::gate::Gate;
use super::{Item, ItemContainer};
use crate::truth::ItemDefinitions;
use crate::truth::items::def_flags;

pub const MAIN: usize = 0;
pub const BELT: usize = 1;
pub const WEAR: usize = 2;

/// `containerMain`, `containerBelt`, `containerWear`.
#[derive(Debug, Clone, PartialEq)]
pub struct Containers(pub [ItemContainer; 3]);

/// The item being moved: in one of the containers, or not in any yet (just created).
#[derive(Debug)]
pub enum Moving {
    In { container: usize, uid: u64 },
    Loose(Item),
}

/// `MoveToContainer`'s flags.
#[derive(Debug, Clone, Copy)]
pub struct MoveOpts {
    pub allow_stack: bool,
    pub allow_swap: bool,
    /// `newcontainer.playerOwner.IsDead()`.
    pub owner_dead: bool,
}

impl Default for MoveOpts {
    fn default() -> Self {
        Self {
            allow_stack: true,
            allow_swap: true,
            owner_dead: false,
        }
    }
}

impl Containers {
    /// port: PlayerInventory.FindItemByUID (main, belt, wear)
    #[crate::probe::hit]
    pub fn find(&self, uid: u64) -> Option<(usize, usize)> {
        self.0
            .iter()
            .enumerate()
            .find_map(|(c, cont)| cont.find(uid).map(|i| (c, i)))
    }

    pub fn item(&self, uid: u64) -> Option<&Item> {
        self.find(uid).map(|(c, i)| &self.0[c].items[i])
    }

    /// port: PlayerInventory.FindContainer
    #[crate::probe::hit]
    pub fn container_of_uid(&self, uid: u64) -> Option<usize> {
        self.0.iter().position(|c| c.uid == uid)
    }

    fn get<'a>(&'a self, m: &'a Moving) -> Option<&'a Item> {
        match m {
            Moving::In { uid, .. } => self.item(*uid),
            Moving::Loose(item) => Some(item),
        }
    }

    /// port: Item.CanStack — `a` is the stack, `b` the incoming item; `gate`: OnMaxStackable's.
    #[crate::probe::hit]
    pub fn can_stack(
        &self,
        defs: &ItemDefinitions,
        a: &Item,
        a_parent: Option<usize>,
        b: &Item,
        gate: &mut Gate,
    ) -> bool {
        if a.uid == b.uid {
            return false;
        }
        let max = a_parent.map_or(a.stackable, |c| gate.max_stack(&self.0[c], a));
        a.can_stack(defs, max, b)
    }

    /// port: Item.CanMoveTo — no item contents in M2, so never its own child container.
    #[crate::probe::hit]
    fn can_move_to(
        &self,
        defs: &ItemDefinitions,
        item: &Item,
        parent: Option<usize>,
        to: usize,
        target: i32,
        gate: &mut Gate,
    ) -> bool {
        let c = &self.0[to];
        let wear = gate.wear(c, item, target);
        c.can_accept_item_with(defs, item, target, wear)
            && gate.accepts(c, item, target)
            && target < c.capacity
            && !(parent == Some(to) && target == item.position)
    }

    /// port: BasePlayer.GetIdealSlot — clothing only. TODO the wearable-conflict slot.
    #[crate::probe::hit]
    fn ideal_slot(&self, defs: &ItemDefinitions, to: usize, item: &Item) -> i32 {
        let def = defs.get(item.itemid);
        if self.0[to].flags & super::container_flags::CLOTHING != 0
            && def.is_some_and(|d| d.has_flag(def_flags::BACKPACK))
        {
            return super::container::BACKPACK_SLOT;
        }
        -1
    }

    /// `move_to_container_gated` with no plugin answers.
    pub fn move_to_container(
        &mut self,
        defs: &ItemDefinitions,
        mv: Moving,
        to: usize,
        target: i32,
        opts: MoveOpts,
    ) -> Result<bool, Item> {
        self.move_to_container_gated(defs, mv, to, target, opts, &mut Gate::open())
    }

    /// port: Item.MoveToContainer — true when the item moved, stacked or swapped. A loose
    /// item that does not move comes back in `Err`. Player containers have no `maxStackSize`,
    /// so the container-limit splits never apply. `gate`: CanAcceptItem's answers.
    #[crate::probe::hit]
    pub fn move_to_container_gated(
        &mut self,
        defs: &ItemDefinitions,
        mv: Moving,
        to: usize,
        target: i32,
        opts: MoveOpts,
        gate: &mut Gate,
    ) -> Result<bool, Item> {
        let parent = match &mv {
            Moving::In { container, .. } => Some(*container),
            Moving::Loose(_) => None,
        };
        let fail = |mv: Moving| match mv {
            Moving::Loose(i) => Err(i),
            Moving::In { .. } => Ok(false),
        };
        let Some(item) = self.get(&mv).cloned() else {
            return fail(mv);
        };
        if opts.owner_dead && parent.is_some() {
            return fail(mv);
        }
        let auto = target == -1;
        let mut target = target;
        if target == -1 {
            if opts.allow_stack && item.stackable > 1 {
                for s in self.0[to].items.iter().filter(|s| s.itemid == item.itemid) {
                    if s.position > target
                        && gate.stacks(s, &item).unwrap_or_else(|| self.can_stack(defs, s, Some(to), &item, gate))
                        && s.amount < gate.max_stack(&self.0[to], s)
                    {
                        target = s.position;
                    }
                }
            }
            if target == -1 {
                target = self.ideal_slot(defs, to, &item);
            }
            if target == -1 {
                if parent == Some(to) {
                    return fail(mv);
                }
                target = (0..self.0[to].capacity)
                    .find(|&i| match self.0[to].slot(i) {
                        Some(s) => self.0[to].slots_conflict(defs, &self.0[to].items[s], &item),
                        None => self.can_move_to(defs, &item, parent, to, i, gate),
                    })
                    .unwrap_or(-1);
            }
        }
        if target == -1 || !self.can_move_to(defs, &item, parent, to, target, gate) {
            return fail(mv);
        }
        if let Some(si) = self.0[to].slot(target) {
            let slot = self.0[to].items[si].clone();
            if slot.uid == item.uid {
                return fail(mv);
            }
            let max = if opts.allow_stack { gate.max_stack(&self.0[to], &slot) } else { 0 };
            if opts.allow_stack && gate.stacks(&slot, &item).unwrap_or_else(|| self.can_stack(defs, &slot, Some(to), &item, gate)) {
                if slot.amount >= max {
                    return fail(mv);
                }
                let n = (max - slot.amount).min(item.amount);
                return self.stack_into(mv, to, si, n, auto, defs, opts, gate);
            }
            if let (Some(from), true) = (parent, opts.allow_swap) {
                return Ok(self.swap(defs, from, &item, to, &slot, gate));
            }
            return fail(mv);
        }
        if parent == Some(to) {
            let c = &mut self.0[to];
            return Ok(match c.find(item.uid) {
                Some(i) if target >= 0 && target != item.position => {
                    c.items[i].position = target;
                    c.dirty = true;
                    true
                }
                _ => false,
            });
        }
        if self.0[to].is_full() {
            return fail(mv);
        }
        let mut moving = match mv {
            Moving::Loose(i) => i,
            Moving::In { container, uid } => match self.0[container].remove(uid) {
                Some(i) => i,
                None => return Ok(false),
            },
        };
        moving.position = target;
        Ok(self.0[to].insert(moving).is_ok())
    }

    /// The stacking branch: `n` moves onto the stack at `to[si]`; an emptied source is removed,
    /// an auto-placed remainder tries again, an explicit one stays put (vanilla returns false).
    #[allow(clippy::too_many_arguments)]
    fn stack_into(
        &mut self,
        mv: Moving,
        to: usize,
        si: usize,
        n: i32,
        auto: bool,
        defs: &ItemDefinitions,
        opts: MoveOpts,
        gate: &mut Gate,
    ) -> Result<bool, Item> {
        let mut src = match &mv {
            Moving::Loose(i) => i.clone(),
            Moving::In { uid, .. } => match self.item(*uid) {
                Some(i) => i.clone(),
                None => return Ok(false),
            },
        };
        let mut stack = self.0[to].items[si].clone();
        stack.amount += n;
        stack.keep_shorter_times(defs, &src);
        src.amount -= n;
        src.migrate_ownership(&mut stack, n);
        self.0[to].items[si] = stack;
        self.0[to].dirty = true;
        let next = match mv {
            Moving::In { container, uid } => {
                if src.amount <= 0 {
                    self.0[container].remove(uid);
                    return Ok(true);
                }
                if let Some(i) = self.0[container].find(uid) {
                    self.0[container].items[i] = src;
                    self.0[container].dirty = true;
                }
                Moving::In { container, uid }
            }
            Moving::Loose(_) if src.amount <= 0 => return Ok(true),
            Moving::Loose(_) => Moving::Loose(src),
        };
        match (auto, next) {
            (true, next) => self.move_to_container_gated(defs, next, to, -1, opts, gate),
            (false, Moving::Loose(rest)) => Err(rest),
            (false, Moving::In { .. }) => Ok(false),
        }
    }

    /// The swap branch: the occupant goes to the mover's old slot, the mover to the target — in
    /// that order, so both land at the end of `itemList` with the mover last.
    fn swap(
        &mut self,
        defs: &ItemDefinitions,
        from: usize,
        item: &Item,
        to: usize,
        slot: &Item,
        gate: &mut Gate,
    ) -> bool {
        if !self.can_move_to(defs, slot, Some(to), from, item.position, gate) {
            return false;
        }
        let (Some(mut a), Some(mut b)) =
            (self.0[from].remove(item.uid), self.0[to].remove(slot.uid))
        else {
            return false;
        };
        a.position = slot.position;
        b.position = item.position;
        let rb = self.0[from].insert(b);
        let ra = self.0[to].insert(a);
        ra.is_ok() && rb.is_ok()
    }
}
