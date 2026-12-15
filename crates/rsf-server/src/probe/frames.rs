//! `stack = N`: the caller chain at port-tag granularity. Every `#[hit]`/`#[port]` fn pushes its
//! tag on a thread-local stack while some armed spec asks for stacks ([`on`]); off, entering a fn
//! costs one relaxed load.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use super::Hit;

static STACKS: AtomicBool = AtomicBool::new(false);

thread_local! {
    static CHAIN: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// Keeps a fn's tag on the chain until it returns (or unwinds).
pub struct Frame(bool);

impl Hit {
    /// Sets the coverage bit; pushes the tag while stacks are on.
    #[inline]
    pub fn enter(&'static self) -> Frame {
        self.set();
        if !STACKS.load(Ordering::Relaxed) {
            return Frame(false);
        }
        CHAIN.with_borrow_mut(|c| c.push(self.tag));
        Frame(true)
    }
}

impl Drop for Frame {
    #[inline]
    fn drop(&mut self) {
        if self.0 {
            CHAIN.with_borrow_mut(|c| _ = c.pop());
        }
    }
}

pub fn on() {
    STACKS.store(true, Ordering::Relaxed);
}

/// Whether a call of `tag` is in flight on this thread.
pub fn in_flight(tag: &str) -> bool {
    CHAIN.with_borrow(|c| c.contains(&tag))
}

/// The `n` innermost fns in flight, innermost first, past the recorded fn's own frame on top.
pub fn callers(own: &dyn Fn(&str) -> bool, n: usize) -> Value {
    CHAIN.with_borrow(|c| {
        let skip = usize::from(c.last().is_some_and(|t| own(t)));
        c.iter().rev().skip(skip).take(n).map(|t| Value::from(*t)).collect()
    })
}
