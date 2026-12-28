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
    static ADDED: RefCell<Vec<Added>> = const { RefCell::new(Vec::new()) };
}

/// An Insert for `missions::acquire`, plugin or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Added {
    pub container: u64,
    pub itemid: i32,
    pub amount: i32,
}

pub fn take_added() -> Vec<Added> {
    ADDED.with_borrow_mut(std::mem::take)
}

/// `f` moves copies of containers: its inserts are no mission event.
pub fn dry<T>(f: impl FnOnce() -> T) -> T {
    let n = ADDED.with_borrow(Vec::len);
    let out = f();
    ADDED.with_borrow_mut(|v| v.truncate(n));
    out
}

pub fn note(container: u64, item: &Item, added: bool) {
    if added {
        ADDED.with_borrow_mut(|v| v.push(Added { container, itemid: item.itemid, amount: item.amount }));
    }
    let hook = if added { Hook::OnItemAddedToContainer } else { Hook::OnItemRemovedFromContainer };
    if subscribed(hook) {
        let m = Moved { container, item: item.clone(), added };
        MOVED.with_borrow_mut(|v| v.push(m));
    }
}

pub fn take() -> Vec<Moved> {
    MOVED.with_borrow_mut(std::mem::take)
}
