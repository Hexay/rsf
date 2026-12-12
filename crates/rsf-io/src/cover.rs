//! Coverage of the `traced` port fns, for the server's selective gate (docs/net/replay/REGRESS.md
//! § Selective gate): on when the process runs with `RSF_COVERAGE` set, a bit per name in
//! [`crate::trace::names`], set on its first call.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

struct Table {
    names: Vec<&'static str>,
    bits: Vec<AtomicBool>,
}

static TABLE: OnceLock<Option<Table>> = OnceLock::new();

fn table() -> Option<&'static Table> {
    TABLE
        .get_or_init(|| {
            std::env::var_os("RSF_COVERAGE")?;
            let mut names: Vec<&'static str> = crate::trace::names().collect();
            names.sort_unstable();
            names.dedup();
            let bits = names.iter().map(|_| AtomicBool::new(false)).collect();
            Some(Table { names, bits })
        })
        .as_ref()
}

thread_local! {
    /// Names already hit, direct-mapped by `f`'s address (a slot is checked by content, so any
    /// `&str` is safe): spares the table's binary search on the hot repeat calls.
    static SEEN: [Cell<Option<&'static str>>; 256] = const { [const { Cell::new(None) }; 256] };
}

/// `f` was called (a name outside the table, e.g. a splash target's, is not tracked).
#[inline]
pub fn hit(f: &str) {
    let Some(t) = table() else { return };
    let slot = (f.as_ptr() as usize >> 3 ^ f.len()) & 255;
    if SEEN.with(|s| s[slot].get() == Some(f)) {
        return;
    }
    if let Ok(i) = t.names.binary_search(&f) {
        if !t.bits[i].load(Ordering::Relaxed) {
            t.bits[i].store(true, Ordering::Relaxed);
        }
        SEEN.with(|s| s[slot].set(Some(t.names[i])));
    }
}

/// The tracked names (empty when coverage is off), and those called so far.
pub fn hits() -> (usize, Vec<&'static str>) {
    table().map_or((0, Vec::new()), |t| {
        (t.names.len(), t.names.iter().zip(&t.bits).filter(|(_, b)| b.load(Ordering::Relaxed)).map(|(n, _)| *n).collect())
    })
}
