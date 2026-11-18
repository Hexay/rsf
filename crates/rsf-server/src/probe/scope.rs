//! The `#[port]` path: a function without the world reaches [`Probes`] through a thread-local
//! the sim sets around each step ([`scope`]), timed at the step's sim time.

use std::cell::RefCell;

use bevy_ecs::prelude::World;

use super::{Call, Probes, Site, V};

/// A `#[port]` function's tag, or a hand-written `probe::call` site's submitted beside it;
/// [`ports`] lists them all (the `inventory` registry).
pub struct Port(pub &'static str);

inventory::collect!(Port);

pub fn ports() -> impl Iterator<Item = &'static str> {
    inventory::iter::<Port>.into_iter().map(|p| p.0)
}

thread_local! {
    static CTX: RefCell<Option<(Probes, f64)>> = const { RefCell::new(None) };
}

/// While alive, `#[port]` functions on this thread record into `world`'s [`Probes`] at the
/// current sim time; dropping it restores the previous scope.
pub struct Scope(Option<Option<(Probes, f64)>>);

pub fn scope(world: &World) -> Scope {
    let Some(p) = world.get_resource::<Probes>() else { return Scope(None) };
    let t = p.t(world);
    Scope(Some(CTX.with_borrow_mut(|c| c.replace((p.clone(), t)))))
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(prev) = self.0.take() {
            CTX.with_borrow_mut(|c| *c = prev);
        }
    }
}

/// Starts a record of the function tagged `tag` when probes are on in this scope and it is
/// configured; `site` fills what the call site knows only then.
pub fn enter(tag: &str, loose: bool, site: impl FnOnce(&mut Site)) -> Option<Call> {
    let (p, spec, t) = CTX.with_borrow(|c| {
        let (p, t) = c.as_ref()?;
        let spec = p.0.fns.get(tag)?;
        Some((p.clone(), spec.clone(), *t))
    })?;
    let mut s = Site::default();
    site(&mut s);
    Some(super::start(&p, &spec, t, s, loose))
}

/// Whether a call of `tag` here would record.
pub fn configured(tag: &str) -> bool {
    CTX.with_borrow(|c| c.as_ref().is_some_and(|(p, _)| p.0.fns.contains_key(tag)))
}

/// Ends `call` with its result, when the result converts.
pub fn exit(call: Option<Call>, r: impl FnOnce() -> Option<V>) {
    if let Some(mut c) = call
        && let Some(v) = r()
    {
        c.ret_value(v);
    }
}
