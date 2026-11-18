//! Plugin hooks fired inside the IO graph (rsf-io's [`HostHooks`]), lent to it while plugins
//! subscribe. A non-null return cancels the caller (UpdateFromInput returns, SetIsOnline skips
//! the toggle), so they fire inline, not after the pass. For a [`scope`] with hooks lent, the world
//! moves into one cell that the hooks and [`super::queues::ServerEnv`] each lock per call; an
//! overlapping lock panics (`lock`), it never aliases.

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};

use bevy_ecs::prelude::*;
use rsf_io::env::HostHooks;
use rsf_io::graph::Io;
use rsf_plugins::{Hook, subscribed};

use crate::entity::{NetId, NetIndex};

type Shared = Arc<Mutex<World>>;

/// The scope's world as the graph's env reaches it.
pub enum ScopeWorld<'w> {
    Own(&'w mut World),
    Lent(Shared),
}

impl ScopeWorld<'_> {
    pub fn get(&mut self) -> WorldGuard<'_> {
        match self {
            Self::Own(w) => WorldGuard::Own(w),
            Self::Lent(s) => WorldGuard::Lent(lock(s)),
        }
    }
}

pub enum WorldGuard<'a> {
    Own(&'a mut World),
    Lent(MutexGuard<'a, World>),
}

impl Deref for WorldGuard<'_> {
    type Target = World;
    fn deref(&self) -> &World {
        match self {
            Self::Own(w) => w,
            Self::Lent(g) => g,
        }
    }
}

impl DerefMut for WorldGuard<'_> {
    fn deref_mut(&mut self) -> &mut World {
        match self {
            Self::Own(w) => w,
            Self::Lent(g) => g,
        }
    }
}

fn lock(s: &Mutex<World>) -> MutexGuard<'_, World> {
    match s.try_lock() {
        Ok(g) => g,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => panic!("io scope world locked twice: a hook inside an env answer or the reverse"),
    }
}

struct Plugins(Shared);

impl std::fmt::Debug for Plugins {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Plugins")
    }
}

impl Plugins {
    fn fire(&self, id: u64, hook: impl FnOnce(&mut World, Entity) -> bool) -> bool {
        let mut w = lock(&self.0);
        let Some(&e) = w.resource::<NetIndex>().0.get(&NetId(id)) else { return false };
        hook(&mut w, e)
    }
}

impl HostHooks for Plugins {
    fn on_input_update(&mut self, id: u64, amount: i32, slot: i32) -> bool {
        self.fire(id, |w, e| crate::plugins::device_hooks::input_update(w, e, amount, slot))
    }

    fn on_turret_toggle(&mut self, id: u64) -> bool {
        self.fire(id, crate::plugins::device_hooks::turret_toggle)
    }
}

thread_local! {
    /// Empty worlds left in the caller's `&mut World` while its world is lent; reused.
    static SPARE: RefCell<Vec<World>> = const { RefCell::new(Vec::new()) };
}

/// Puts the lent world back into the caller's slot, also on unwind.
struct Restore<'w> {
    slot: &'w mut World,
    shared: Option<Shared>,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        let Some(shared) = self.shared.take() else { return };
        std::mem::swap(self.slot, &mut lock(&shared));
        if let Ok(m) = Arc::try_unwrap(shared) {
            let spare = m.into_inner().unwrap_or_else(|p| p.into_inner());
            SPARE.with_borrow_mut(|s| s.push(spare));
        }
    }
}

/// `f` over the graph, with the hooks on `io` when any has a subscriber (`f`'s world is then the
/// shared cell; else `world` itself).
pub fn scope<R>(world: &mut World, io: &mut Io, f: impl FnOnce(&mut Io, ScopeWorld<'_>) -> R) -> R {
    if !(subscribed(Hook::OnInputUpdate) || subscribed(Hook::OnTurretToggle)) {
        return f(io, ScopeWorld::Own(world));
    }
    lent(world, io, f)
}

fn lent<R>(world: &mut World, io: &mut Io, f: impl FnOnce(&mut Io, ScopeWorld<'_>) -> R) -> R {
    let spare = SPARE.with_borrow_mut(Vec::pop).unwrap_or_default();
    let shared = Arc::new(Mutex::new(std::mem::replace(world, spare)));
    let _restore = Restore { slot: world, shared: Some(shared.clone()) };
    io.hooks = Some(Box::new(Plugins(shared.clone())));
    let r = f(io, ScopeWorld::Lent(shared));
    io.hooks = None;
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource)]
    struct Mark(u32);

    fn world() -> World {
        let mut w = World::new();
        w.init_resource::<NetIndex>();
        w.insert_resource(Mark(7));
        w
    }

    #[test]
    fn lent_world_comes_back() {
        let mut w = world();
        let id = w.id();
        let mut io = Io::default();
        let fired = lent(&mut w, &mut io, |io, mut env| {
            assert_eq!(env.get().resource::<Mark>().0, 7);
            let fired = io.hooks.as_mut().expect("lent").on_input_update(1, 5, 0);
            env.get().resource_mut::<Mark>().0 = 8;
            fired
        });
        assert!(!fired && io.hooks.is_none());
        assert_eq!((w.id(), w.resource::<Mark>().0), (id, 8));
        let again = lent(&mut w, &mut io, |_, mut env| env.get().id());
        assert_eq!(again, id, "a reused spare never stands in for the world");
    }

    #[test]
    #[should_panic(expected = "locked twice")]
    fn hook_inside_env_borrow_panics() {
        let mut w = world();
        lent(&mut w, &mut Io::default(), |io, mut env| {
            let _held = env.get();
            io.hooks.as_mut().expect("lent").on_turret_toggle(1);
        });
    }
}
