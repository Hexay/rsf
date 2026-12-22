//! What a hand invoker reports besides its return: vanilla's `out` params and statics that ours returns or sends
//! instead of keeping in the world. Compared as [`Observed::out`] and [`Observed::statics`].

use std::cell::RefCell;

use rsf_vectors::check::Observed;
use serde_json::{Map, Value};

use crate::probe::V;

#[derive(Default)]
struct Answers {
    out: Map<String, Value>,
    statics: Map<String, Value>,
}

thread_local! {
    static ANSWERS: RefCell<Answers> = RefCell::default();
}

/// The `out` param `name` after the call.
pub fn put_out(name: &str, v: V) {
    ANSWERS.with_borrow_mut(|a| _ = a.out.insert(name.to_owned(), v.json()));
}

/// The static at `path` after the call.
pub fn put_static(path: &str, v: Value) {
    ANSWERS.with_borrow_mut(|a| _ = a.statics.insert(path.to_owned(), v));
}

/// Drops what a call that failed left behind.
pub fn clear() {
    ANSWERS.take();
}

pub fn take_into(obs: &mut Observed) {
    let a = ANSWERS.take();
    obs.out = a.out;
    obs.statics.extend(a.statics);
}
