//! CanAcceptItem's and CanWearItem's plugin answers inside the pure container moves. A move asks
//! its `Gate` at each hook's injection point (CanWearItem: the wear container's callback, before
//! `ItemContainer::can_accept_item`'s checks; CanAcceptItem: once they pass); the plugin side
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

    /// A wear container's callback override (`None` = vanilla's check); an unanswered question
    /// is noted.
    pub fn wear(&mut self, container: &ItemContainer, item: &Item, target: i32) -> Option<bool> {
        if !self.listening || container.accept != Accept::Wear {
            return None;
        }
        let ask = ask_of(container, item, target);
        if let Some(&(_, ok)) = self.wear_answers.iter().find(|(a, _)| *a == ask) {
            return ok;
        }
        note(&mut self.wear_asked, ask, item);
        None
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
