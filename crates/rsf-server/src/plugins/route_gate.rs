//! Gate routes (docs/server/PLUGINS-HARMONY.md § Harmony routing): the caller's body closure is
//! the patched method's original. It runs inside the managed call, after the prefixes and before
//! the postfixes, with the slots the prefixes left; the host is lent to the hooks it fires.

use std::cell::RefCell;

use bevy_ecs::prelude::*;
use rsf_plugins::{Route, Site, patched};

type Body = dyn FnMut(&mut World, &Route);

thread_local! {
    /// The gates in flight, innermost last.
    static BODIES: RefCell<Vec<(Site, *mut Body)>> = const { RefCell::new(Vec::new()) };
}

/// Runs `body` as `site`'s original: inside the patched method when it is patched and the host
/// routes it, else at once with `args`. false = a prefix skipped it.
pub(crate) fn gate(world: &mut World, site: Site, e: Option<Entity>, mut args: Route, body: impl FnOnce(&mut World, &Route)) -> bool {
    let mut body = Some(body);
    if patched(site) {
        let routed = {
            let mut run = |w: &mut World, r: &Route| {
                if let Some(b) = body.take() {
                    b(w, r);
                }
            };
            let ptr: *mut (dyn FnMut(&mut World, &Route) + '_) = &mut run;
            // SAFETY: only the lifetime is erased; `Pop` removes the entry before `run` drops.
            let ptr: *mut Body = unsafe { std::mem::transmute(ptr) };
            BODIES.with(|b| b.borrow_mut().push((site, ptr)));
            let _pop = Pop;
            super::route::call_mut(world, site, e, &mut args)
        };
        // Routed: the body ran inside, or a prefix skipped it. Not routed (no proxy, or the managed
        // call threw before the body): it runs here.
        if routed.is_some() || body.is_none() {
            return body.is_none();
        }
    }
    if let Some(b) = body.take() {
        b(world, &args);
    }
    true
}

struct Pop;

impl Drop for Pop {
    fn drop(&mut self) {
        BODIES.with(|b| b.borrow_mut().pop());
    }
}

/// The innermost gate's body, reached by its own routed call (`WorldView::own_body`).
pub(super) fn run_own(world: &mut World, site: Site, call: &Route) {
    let Some(ptr) = BODIES.with(|b| b.borrow().last().filter(|(s, _)| *s == site).map(|&(_, p)| p)) else { return };
    // SAFETY: pushed by `gate` further up this thread's stack and live until it returns; that
    // frame does not touch the closure while the managed call runs.
    unsafe { (*ptr)(world, call) };
}
