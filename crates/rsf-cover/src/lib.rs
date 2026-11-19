//! Coverage bits of `#[rsf_port::track]` fns in any crate the replay links: one per fn, set on
//! its first call; [`hits`] lists the tags this process reached (`coverage.json`, docs/net/REPLAY.md
//! § Selective gate). rsf-server's port fns keep their own (`rsf_server::probe::Hit`).

use std::sync::atomic::{AtomicBool, Ordering};

pub use inventory;

pub struct Bit {
    tag: &'static str,
    on: AtomicBool,
}

impl Bit {
    pub const fn new(tag: &'static str) -> Self {
        Self { tag, on: AtomicBool::new(false) }
    }

    #[inline]
    pub fn set(&self) {
        // load first: hot fns would otherwise keep writing a shared cache line
        if !self.on.load(Ordering::Relaxed) {
            self.on.store(true, Ordering::Relaxed);
        }
    }
}

pub struct BitRef(pub &'static Bit);

inventory::collect!(BitRef);

/// The tags of every tracked fn (porttags tells "not reached" from "not tracked yet" by them),
/// and of those called so far.
pub fn hits() -> (Vec<&'static str>, Vec<&'static str>) {
    let all: Vec<&Bit> = inventory::iter::<BitRef>.into_iter().map(|b| b.0).collect();
    (all.iter().map(|b| b.tag).collect(), all.iter().filter(|b| b.on.load(Ordering::Relaxed)).map(|b| b.tag).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_set_bit_is_listed() {
        static B: super::Bit = super::Bit::new("rsf_cover::tests::b");
        inventory::submit! { super::BitRef(&B) }
        assert!(!super::hits().1.contains(&"rsf_cover::tests::b"));
        B.set();
        let (all, hit) = super::hits();
        assert!(all.contains(&"rsf_cover::tests::b") && hit.contains(&"rsf_cover::tests::b"));
    }
}
