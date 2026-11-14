//! CanAcceptItem's plugin answers inside the pure container moves. A move asks its `Gate` once
//! `ItemContainer::can_accept_item` passes (the hook's injection point); the plugin side settles
//! every question before the real move runs (`plugins::item_hooks::settle_accept`).

use super::{Item, ItemContainer};

/// (container uid, item uid, amount, target slot).
pub type Ask = (u64, u64, i32, i32);

/// `open()` accepts everything and notes nothing: no plugin listens.
#[derive(Debug, Default)]
pub struct Gate {
    listening: bool,
    answers: Vec<(Ask, bool)>,
    asked: Vec<(Ask, Item)>,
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
        let ask = (container.uid, item.uid, item.amount, target);
        if let Some(&(_, ok)) = self.answers.iter().find(|(a, _)| *a == ask) {
            return ok;
        }
        if !self.asked.iter().any(|(a, _)| *a == ask) {
            self.asked.push((ask, item.clone()));
        }
        true
    }

    /// The questions noted since the last call, in the order asked.
    pub fn take_asked(&mut self) -> Vec<(Ask, Item)> {
        std::mem::take(&mut self.asked)
    }

    pub fn answer(&mut self, ask: Ask, ok: bool) {
        self.answers.push((ask, ok));
    }
}
