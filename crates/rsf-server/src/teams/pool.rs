//! `Facepunch.Pool`'s free `ProtoBuf.PlayerTeam` messages, as far as a client sees them: a returned one keeps
//! `ResetToPool`'s empty `joinKey` (Rust.Data PlayerTeam.cs:615), a new one has none.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// How many are free. Atomic: `RelationshipManager.Save` takes and returns some under `&World`.
#[derive(Debug, Default)]
pub struct FreeMessages(AtomicUsize);

impl FreeMessages {
    /// `Pool.Get<PlayerTeam>()`: its `joinKey`.
    pub fn take(&self) -> Option<String> {
        self.0.fetch_update(Relaxed, Relaxed, |n| n.checked_sub(1)).is_ok().then(String::new)
    }

    /// `Dispose`.
    pub fn give_back(&self) {
        self.0.fetch_add(1, Relaxed);
    }

    /// `n` taken at once, then all given back.
    pub fn cycle(&self, n: usize) {
        self.0.fetch_max(n, Relaxed);
    }
}
