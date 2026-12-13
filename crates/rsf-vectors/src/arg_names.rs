//! Ours' parameter names against vanilla's: a vector's args are keyed by vanilla's names, so a port
//! param no arg names takes the next arg of vanilla's signature that none of ours' names claims, in
//! vanilla's parameter order. A param that can be `this` claims it first (`Cx::claim_this`).
//! The table is generated: tools/port-params.py from `rsre xref <build> param-names` and the ledger.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::{Map, Value};

include!("generated/port_params.rs");

fn overloads(tag: &str) -> &'static [&'static [&'static str]] {
    static MAP: OnceLock<HashMap<&'static str, &'static [&'static [&'static str]]>> = OnceLock::new();
    MAP.get_or_init(|| PARAMS.iter().copied().collect()).get(tag).copied().unwrap_or(&[])
}

/// Vanilla's parameter names, in order, of the overload that has every recorded arg.
pub fn signature(tag: &str, args: &Map<String, Value>) -> Option<&'static [&'static str]> {
    overloads(tag).iter().copied().find(|s| args.keys().filter(|k| !k.contains('.')).all(|k| s.contains(&k.as_str())))
}

/// How many of the vector's args ours' params take by position (none claim them by name); None
/// when an arg is neither ours' nor in vanilla's signature (another overload's).
pub fn unclaimed(tag: &str, ours: &[&str], args: &Map<String, Value>) -> Option<usize> {
    if args.keys().all(|k| ours.contains(&k.as_str())) {
        return Some(0);
    }
    let left = signature(tag, args)?.iter().filter(|n| args.contains_key(**n) && !ours.contains(n)).count();
    let missing = ours.iter().filter(|n| !args.contains_key(**n)).count();
    args.keys().all(|k| !k.contains('.')).then_some(left.min(missing))
}

pub struct Names {
    /// Vanilla's args none of ours' names claims, in vanilla's order.
    left: Vec<&'static str>,
    next: Cell<usize>,
    given: RefCell<Vec<(String, &'static str)>>,
    sig: &'static [&'static str],
    /// Every arg of vanilla's signature is recorded.
    complete: bool,
}

impl Names {
    /// None when no overload of `tag` has every recorded arg (dotted watch paths aside).
    pub fn new(tag: &str, ours: &[&str], args: &Map<String, Value>) -> Option<Self> {
        let sig = signature(tag, args)?;
        let left = sig.iter().copied().filter(|n| args.contains_key(*n) && !ours.contains(n)).collect();
        let complete = sig.iter().all(|n| args.contains_key(*n));
        Some(Self { left, next: Cell::new(0), given: RefCell::new(Vec::new()), sig, complete })
    }

    /// Ours' `name` has no vanilla arg: every one is recorded and taken by another of ours' params.
    pub fn ours_only(&self, name: &str) -> bool {
        self.complete && !self.sig.contains(&name) && self.alias(name).is_none()
    }

    /// The vanilla arg ours' `name` stands for; the same one on every ask.
    pub fn alias(&self, name: &str) -> Option<&'static str> {
        if let Some(&(_, a)) = self.given.borrow().iter().find(|(n, _)| n == name) {
            return Some(a);
        }
        let a = *self.left.get(self.next.get())?;
        self.next.set(self.next.get() + 1);
        self.given.borrow_mut().push((name.to_owned(), a));
        Some(a)
    }
}
