//! Coverage of the engine-free crates' traced port fns (rsf-deploy, rsf-farm, …) for the selective
//! gate and `porttags progress` (docs/net/replay/REGRESS.md § Selective gate): on when the process
//! runs with `RSF_COVERAGE` set; rsf-server's `probe::write_hits` lists [`hits`]. rsf-io keeps its
//! own (`rsf_io::cover`).

use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::{Mutex, OnceLock};

static ON: OnceLock<bool> = OnceLock::new();
static HITS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

thread_local! {
    /// Names already hit, direct-mapped by `f`'s address and checked by content: the hot repeat
    /// calls skip the lock.
    static SEEN: [Cell<Option<&'static str>>; 256] = const { [const { Cell::new(None) }; 256] };
}

/// Vanilla method `f` (`Type.Method`) was called.
#[inline]
pub fn hit(f: &str) {
    if !*ON.get_or_init(|| std::env::var_os("RSF_COVERAGE").is_some()) {
        return;
    }
    let slot = (f.as_ptr() as usize >> 3 ^ f.len()) & 255;
    if SEEN.with(|s| s[slot].get() == Some(f)) {
        return;
    }
    let mut hits = HITS.lock().unwrap_or_else(|e| e.into_inner());
    let name = match hits.get(f) {
        Some(n) => *n,
        None => {
            // bounded: one per distinct vanilla method name
            let n: &'static str = Box::leak(f.into());
            hits.insert(n);
            n
        }
    };
    SEEN.with(|s| s[slot].set(Some(name)));
}

/// The names called so far (empty when coverage is off).
pub fn hits() -> Vec<&'static str> {
    HITS.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().collect()
}
