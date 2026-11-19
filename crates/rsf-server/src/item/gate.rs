//! CanAcceptItem's, CanWearItem's and CanStackItem's plugin answers inside the pure container
//! moves. A move asks its `Gate` at each hook's injection point (CanWearItem: the wear container's
//! callback, before `ItemContainer::can_accept_item`'s checks; CanAcceptItem: once they pass;
//! CanStackItem: Item.CanStack's start, MoveToContainer's two stack tests); the plugin side
//! settles every question before the real move runs (`plugins::item_hooks::settle_accept`).

use super::container::Accept;
use super::{Item, ItemContainer};

/// (container uid, item uid, amount, target slot).
pub type Ask = (u64, u64, i32, i32);

/// `open()` accepts everything and notes nothing: no plugin listens.
#[derive(Debug, Default)]
pub struct Gate {
    listening: bool,
    answers: Vec<(Ask, bool)>,
    asked: Vec<(Ask, Item)>,
    wear_answers: Vec<(Ask, Option<bool>)>,
    wear_asked: Vec<(Ask, Item)>,
    stack_answers: Vec<(Ask, Option<bool>)>,
    stack_asked: Vec<(Ask, Item, Item)>,
    max_answers: Vec<(Ask, Option<i32>)>,
    max_asked: Vec<(Ask, Item)>,
    max_seen: Vec<(Ask, Item, u32)>,
    stack_seen: Vec<(Ask, Item, Item, u32)>,
}

fn ask_of(container: &ItemContainer, item: &Item, target: i32) -> Ask {
    (container.uid, item.uid, item.amount, target)
}

fn note(asked: &mut Vec<(Ask, Item)>, ask: Ask, item: &Item) {
    if !asked.iter().any(|(a, _)| *a == ask) {
        asked.push((ask, item.clone()));
    }
}

impl Gate {
    pub fn open() -> Self {
        Self::default()
    }

    pub fn listening() -> Self {
        Self { listening: true, ..Self::default() }
    }

    /// The answer for an item `container` itself accepts; an unanswered question accepts and
    /// is noted.
    pub fn accepts(&mut self, container: &ItemContainer, item: &Item, target: i32) -> bool {
        if !self.listening {
            return true;
        }
        let ask = ask_of(container, item, target);
        if let Some(&(_, ok)) = self.answers.iter().find(|(a, _)| *a == ask) {
            return ok;
        }
        note(&mut self.asked, ask, item);
        true
    }

    /// A wear or belt container's callback override (CanWearItem / CanEquipItem; `None` =
    /// vanilla's check); an unanswered question is noted.
    pub fn wear(&mut self, container: &ItemContainer, item: &Item, target: i32) -> Option<bool> {
        if !self.listening || !matches!(container.accept, Accept::Wear | Accept::Belt) {
            return None;
        }
        let ask = ask_of(container, item, target);
        if let Some(&(_, ok)) = self.wear_answers.iter().find(|(a, _)| *a == ask) {
            return ok;
        }
        note(&mut self.wear_asked, ask, item);
        None
    }

    /// CanStackItem's answer for stacking `b` onto `a` (`None` = Item.CanStack's own); an
    /// unanswered question is noted. Ask = (a uid, b uid, a amount, b amount).
    pub fn stacks(&mut self, a: &Item, b: &Item) -> Option<bool> {
        if !self.listening {
            return None;
        }
        let ask = (a.uid, b.uid, a.amount, b.amount);
        match self.stack_seen.iter_mut().find(|(k, ..)| *k == ask) {
            Some(seen) => seen.3 += 1,
            None => self.stack_seen.push((ask, a.clone(), b.clone(), 1)),
        }
        if let Some(&(_, ok)) = self.stack_answers.iter().find(|(k, _)| *k == ask) {
            return ok;
        }
        if !self.stack_asked.iter().any(|(k, ..)| *k == ask) {
            self.stack_asked.push((ask, a.clone(), b.clone()));
        }
        None
    }

    /// Item.MaxStackable of `item` in `c`: OnMaxStackable's `int`, else vanilla's (an unanswered
    /// question is noted). Ask = (container uid, item uid, item amount, vanilla's max).
    pub fn max_stack(&mut self, c: &ItemContainer, item: &Item) -> i32 {
        self.max_stack_of(c.uid, item, c.max_stackable(item))
    }

    /// [`Self::max_stack`] of an item no container holds (`parent == null`): container uid 0.
    pub fn max_stack_loose(&mut self, item: &Item) -> i32 {
        self.max_stack_of(0, item, item.stackable)
    }

    fn max_stack_of(&mut self, container: u64, item: &Item, native: i32) -> i32 {
        if !self.listening {
            return native;
        }
        let ask = (container, item.uid, item.amount, native);
        match self.max_seen.iter_mut().find(|(k, ..)| *k == ask) {
            Some(seen) => seen.2 += 1,
            None => self.max_seen.push((ask, item.clone(), 1)),
        }
        if let Some(&(_, n)) = self.max_answers.iter().find(|(k, _)| *k == ask) {
            return n.unwrap_or(native);
        }
        note(&mut self.max_asked, ask, item);
        native
    }

    pub fn take_max_asked(&mut self) -> Vec<(Ask, Item)> {
        std::mem::take(&mut self.max_asked)
    }

    /// Each question [`Self::max_stack`] was asked since the last call, with how many times.
    pub fn take_max_seen(&mut self) -> Vec<(Ask, Item, u32)> {
        std::mem::take(&mut self.max_seen)
    }

    pub fn answer_max(&mut self, ask: Ask, n: Option<i32>) {
        self.max_answers.push((ask, n));
    }

    /// Each question [`Self::stacks`] was asked since the last call, with how many times.
    pub fn take_stack_seen(&mut self) -> Vec<(Ask, Item, Item, u32)> {
        std::mem::take(&mut self.stack_seen)
    }

    pub fn take_stack_asked(&mut self) -> Vec<(Ask, Item, Item)> {
        std::mem::take(&mut self.stack_asked)
    }

    pub fn answer_stack(&mut self, ask: Ask, ok: Option<bool>) {
        self.stack_answers.push((ask, ok));
    }

    /// The questions noted since the last call, in the order asked.
    pub fn take_asked(&mut self) -> Vec<(Ask, Item)> {
        std::mem::take(&mut self.asked)
    }

    pub fn take_wear_asked(&mut self) -> Vec<(Ask, Item)> {
        std::mem::take(&mut self.wear_asked)
    }

    pub fn answer(&mut self, ask: Ask, ok: bool) {
        self.answers.push((ask, ok));
    }

    pub fn answer_wear(&mut self, ask: Ask, ok: Option<bool>) {
        self.wear_answers.push((ask, ok));
    }
}
