//! `Rust.Ai.Gen2.LockState`: target locks (a set of pooled handles; locked while any is held).

/// A `LockState.LockHandle` (pooled objects told apart by identity: ours by id).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockHandle(u32);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LockState {
    locks: Vec<u32>,
    next: u32,
}

impl LockState {
    /// port: Rust.Ai.Gen2.LockState.IsLocked
    pub fn is_locked(&self) -> bool {
        !self.locks.is_empty()
    }

    /// port: Rust.Ai.Gen2.LockState.AddLock
    pub fn add_lock(&mut self) -> LockHandle {
        self.next += 1;
        self.locks.push(self.next);
        LockHandle(self.next)
    }

    /// port: Rust.Ai.Gen2.LockState.RemoveLock
    /// Frees (clears) `handle` when it was held; `Assert.IsTrue` on an unknown one is a no-op in release.
    pub fn remove_lock(&mut self, handle: &mut Option<LockHandle>) -> bool {
        let Some(h) = *handle else { return false };
        let Some(i) = self.locks.iter().position(|&l| l == h.0) else { return false };
        self.locks.swap_remove(i);
        *handle = None;
        true
    }
}
