//! ItemContainer.Insert / Remove noted for Oxide's OnItemAddedToContainer /
//! OnItemRemovedFromContainer while a plugin listens: a container has no world to call the host
//! with, so `plugins::item_hooks` fires them after the handler.

use std::cell::RefCell;

use rsf_plugins::{Hook, subscribed};

use super::Item;

pub struct Moved {
    pub container: u64,
    pub item: Item,
    pub added: bool,
}

thread_local! {
    static MOVED: RefCell<Vec<Moved>> = const { RefCell::new(Vec::new()) };
}

pub fn note(container: u64, item: &Item, added: bool) {
    let hook = if added { Hook::OnItemAddedToContainer } else { Hook::OnItemRemovedFromContainer };
    if subscribed(hook) {
        let m = Moved { container, item: item.clone(), added };
        MOVED.with_borrow_mut(|v| v.push(m));
    }
}

pub fn take() -> Vec<Moved> {
    MOVED.with_borrow_mut(std::mem::take)
}
