//! A component `this` (`&mut PatrolHeli`, `&mut Gun`) carries no entity, yet vanilla records its
//! calls under the host's net id. Whoever lends a part to a port sets the host ([`host_scope`]);
//! a `#[hit]`/`#[port]` record with a [`ProbeHost`] parameter and no `ent` takes it. Same autoref
//! specialization as [`super::Arg`]: `(&HostOf(&x)).probe_host()`.

use std::cell::Cell;

/// A part of a host entity, lent to ports by value (vanilla: a component on the host's object).
pub trait ProbeHost {}

impl<T: ProbeHost + ?Sized> ProbeHost for &T {}

impl<T: ProbeHost + ?Sized> ProbeHost for &mut T {}

pub struct HostOf<'a, T: ?Sized>(pub &'a T);

pub trait RecHost {
    fn probe_host(&self) -> bool;
}

impl<T: ProbeHost + ?Sized> RecHost for HostOf<'_, T> {
    fn probe_host(&self) -> bool {
        true
    }
}

pub trait SkipHost {
    fn probe_host(&self) -> bool;
}

impl<T: ?Sized> SkipHost for &HostOf<'_, T> {
    fn probe_host(&self) -> bool {
        false
    }
}

thread_local! {
    static HOST: Cell<Option<u64>> = const { Cell::new(None) };
}

/// While alive, the host net id of the parts lent on this thread; dropping restores the previous.
pub struct HostScope(Option<u64>);

pub fn host_scope(id: Option<u64>) -> HostScope {
    HostScope(HOST.replace(id))
}

impl Drop for HostScope {
    fn drop(&mut self) {
        HOST.set(self.0);
    }
}

/// The current host's net id.
pub fn host() -> Option<u64> {
    HOST.get()
}
