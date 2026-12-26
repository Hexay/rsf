//! The `#[port]`/`#[hit]` path: a function without the world reaches [`Probes`] (and the
//! `+rsf.trace` ones) through a thread-local the sim sets around each step ([`scope`]), timed at
//! the step's sim time.

use std::cell::RefCell;

use bevy_ecs::prelude::World;

use super::when::At;
use super::{Call, Probes, Site, V, record::By, trace::Trace};

/// A `#[port]` function's tag, or a hand-written `probe::call` site's submitted beside it;
/// [`ports`] lists them all (the `inventory` registry).
pub struct Port(pub &'static str);

inventory::collect!(Port);

pub fn ports() -> impl Iterator<Item = &'static str> {
    inventory::iter::<Port>.into_iter().map(|p| p.0)
}

struct Ctx {
    probes: Option<Probes>,
    trace: Option<Probes>,
    at: At,
}

thread_local! {
    static CTX: RefCell<Option<Ctx>> = const { RefCell::new(None) };
}

/// While alive, `#[port]` functions on this thread record into `world`'s [`Probes`] (and armed
/// fns into its [`Trace`]) at the current sim time; dropping it restores the previous scope.
pub struct Scope(Option<Option<Ctx>>);

pub fn scope(world: &World) -> Scope {
    let probes = world.get_resource::<Probes>().cloned();
    let trace = world.get_resource::<Trace>().map(|t| t.0.clone());
    let Some(any) = probes.as_ref().or(trace.as_ref()) else { return Scope(None) };
    let at = At::now(world, any.0.epoch0);
    probes.iter().chain(&trace).for_each(|p| p.resolve(world));
    Scope(Some(CTX.with_borrow_mut(|c| c.replace(Ctx { probes, trace, at }))))
}

/// While alive, nothing on this thread records; dropping it restores the previous scope.
pub fn muted() -> Scope {
    Scope(Some(CTX.with_borrow_mut(Option::take)))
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
    open(tag, false, loose, || None, site)
}

/// `#[port]`/`#[hit]`'s entry: a record into the probes, or with `trace` into `+rsf.trace`'s.
/// `prefab` (of `this`) runs only for a `when.prefab` filter.
// Gotcha: keep these thin generic shims over the dyn `open_as`; every #[hit] fn instantiates them (research/speed/build-memory.md § Probe)
#[inline]
pub fn open(tag: &str, trace: bool, loose: bool, prefab: impl FnOnce() -> Option<u32>, site: impl FnOnce(&mut Site)) -> Option<Call> {
    let (mut prefab, mut site) = (Some(prefab), Some(site));
    open_as(tag, trace, loose, By::Fn, &mut || prefab.take().and_then(|f| f()), &mut |s: &mut Site| site.take().map_or((), |f| f(s)))
}

/// [`open`] for a fn that is a part of `tag`'s body (`/// port: T.M's …`).
#[inline]
pub fn open_part(tag: &str, trace: bool, loose: bool, prefab: impl FnOnce() -> Option<u32>, site: impl FnOnce(&mut Site)) -> Option<Call> {
    let (mut prefab, mut site) = (Some(prefab), Some(site));
    open_as(tag, trace, loose, By::Part, &mut || prefab.take().and_then(|f| f()), &mut |s: &mut Site| site.take().map_or((), |f| f(s)))
}

/// rsf_vehicle's `traced` on the server (`vehicle::engine::env`): a `+rsf.trace` record of `tag`,
/// as `#[hit]`'s but for a fn the port crate runs.
#[inline]
pub fn open_bridged(tag: &str, site: impl FnOnce(&mut Site)) -> Option<Call> {
    let mut site = Some(site);
    open_as(tag, true, true, By::Bridge, &mut || None, &mut |s: &mut Site| site.take().map_or((), |f| f(s)))
}

fn open_as(tag: &str, trace: bool, loose: bool, by: By, prefab: &mut dyn FnMut() -> Option<u32>, site: &mut dyn FnMut(&mut Site)) -> Option<Call> {
    let (p, spec, at) = CTX.with_borrow(|c| {
        let c = c.as_ref()?;
        let p = if trace { c.trace.as_ref() } else { c.probes.as_ref() }?;
        let spec = p.0.fns.get(tag)?;
        Some((p.clone(), spec.clone(), c.at))
    })?;
    let mut s = Site::default();
    site(&mut s);
    super::start(&p, &spec, at, s, loose, by, prefab)
}

/// The `this.<field>` watch paths `tag`'s spec reads here (none when it would not record).
pub fn this_watches(tag: &str) -> Vec<String> {
    CTX.with_borrow(|c| {
        let spec = c.as_ref()?.probes.as_ref()?.0.fns.get(tag)?;
        Some(spec.watch.iter().filter(|w| w.starts_with("this.")).cloned().collect())
    })
    .unwrap_or_default()
}

/// Whether a call of `tag` here would record, into the probes or `+rsf.trace`'s.
pub fn configured(tag: &str) -> bool {
    CTX.with_borrow(|c| c.as_ref().is_some_and(|c| c.probes.iter().chain(&c.trace).any(|p| p.0.fns.contains_key(tag))))
}

/// Ends `call` with its result, when the result converts.
pub fn exit(call: Option<Call>, r: impl FnOnce() -> Option<V>) {
    if let Some(mut c) = call
        && let Some(v) = r()
    {
        c.ret_value(v);
    }
}
