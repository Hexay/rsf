//! One record: started at a call ([`call`], `scope::open`), written when the [`Call`] drops.

use std::io::Write;

use bevy_ecs::prelude::{Entity, World};
use serde_json::{Map, Value};

use super::{At, Probes, Site, Spec, V, frames};

/// A probed call in progress; its record is written when it drops (`ret` adds the result).
pub struct Call {
    p: Probes,
    ret: bool,
    head: Map<String, Value>,
    v: Map<String, Value>,
    /// Trace only: `Entity` params and result, resolved at the step's end (`trace::flush`).
    ents: Vec<(String, Entity)>,
    /// Trace only: pushed on [`OPEN`].
    open: bool,
}

/// What opened a record.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum By {
    /// A fn that ports the vanilla method, or an overload of it.
    Fn,
    /// A fn that ports a part of its body (`scope::open_part`).
    Part,
    /// rsf_vehicle's `traced` (`scope::open_bridged`).
    Bridge,
}

thread_local! {
    /// The trace records in flight, innermost last: their fn and what opened it.
    static OPEN: std::cell::RefCell<Vec<(String, By)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Gotcha: one vanilla call, several of our fns directly inside each other: a server `#[hit]` fn and
/// rsf_vehicle's `traced` of the same fn (a wrapper around the port, or the port around its engine
/// leaf), or a part inside the whole. The inner one is the same call and records nothing; an
/// overload or a recursion is a call of its own.
fn same_call(f: &str, by: By) -> bool {
    OPEN.with_borrow(|o| o.last().is_some_and(|(g, b)| g == f && (by == By::Part || (*b == By::Bridge) != (by == By::Bridge))))
}

/// Starts a record of `f` when it is configured; `site` runs only then.
pub fn call(world: &World, f: &'static str, site: impl FnOnce(&World) -> Site) -> Option<Call> {
    let probes = world.get_resource::<Probes>()?;
    let spec = probes.0.fns.get(f)?;
    probes.resolve(world);
    let s = site(world);
    let ent = s.ent;
    let mut of_ent = move || prefab(world, *world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(ent?))?);
    start(probes, spec, At::now(world, probes.0.epoch0), s, false, By::Fn, &mut of_ent)
}

/// The prefab id of `e`.
pub fn prefab(world: &World, e: Entity) -> Option<u32> {
    world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id)
}

/// `loose`: the site could not tell `ent`/`user` (docs/net/PROBES.md § Comparing). `None` when
/// the spec's `when` turns the call down, or (trace) it is [`same_call`]'s inner one.
pub(super) fn start(p: &Probes, spec: &Spec, at: At, s: Site, loose: bool, by: By, prefab: &mut dyn FnMut() -> Option<u32>) -> Option<Call> {
    if spec.within.as_deref().is_some_and(|p| !frames::in_flight(p))
        || spec.when.as_ref().is_some_and(|w| !w.admits(at, s.ent, s.user, prefab, &s.v))
        || (p.0.trace && same_call(&spec.f, by))
    {
        return None;
    }
    if p.0.trace {
        OPEN.with_borrow_mut(|o| o.push((spec.f.clone(), by)));
    }
    let (seq, depth) = {
        let mut o = p.out();
        o.seq += 1;
        o.depth += 1;
        (o.seq - 1, o.depth - 1)
    };
    let mut head = Map::new();
    head.insert("t".into(), at.t.into());
    head.insert("seq".into(), seq.into());
    head.insert("fn".into(), spec.f.clone().into());
    head.insert("depth".into(), depth.into());
    head.insert("ent".into(), s.ent.into());
    head.insert("user".into(), s.user.into());
    if loose {
        head.insert("loose".into(), true.into());
    }
    if spec.stack > 0 {
        head.insert("stack".into(), frames::callers(&|t| t == spec.f || spec.tags.iter().any(|x| x == t), spec.stack));
    }
    let (ents, given): (Vec<_>, Vec<_>) = s.v.into_iter().partition(|(_, v)| matches!(v, V::Ent(_)));
    let ents = if p.0.trace {
        head.insert("pt".into(), at.pt.into());
        head.insert("f".into(), at.frame.into());
        head.insert("vt".into(), at.vt.map(f32::to_bits).into());
        ents.into_iter().filter_map(|(n, v)| if let V::Ent(e) = v { Some((n.to_owned(), e)) } else { None }).collect()
    } else {
        Vec::new()
    };
    let v = select(spec, given);
    Some(Call { p: p.clone(), ret: spec.ret, head, v, ents, open: p.0.trace })
}

/// The fields `spec` asks for, from what the site provides; asked-for and not provided → null,
/// as vanilla records a missing parameter.
fn select(spec: &Spec, given: Vec<(&'static str, V)>) -> Map<String, Value> {
    let get = |k: &str| given.iter().find(|(n, _)| *n == k).map_or(Value::Null, |(_, v)| v.json());
    let mut v = Map::new();
    match &spec.args {
        Some(args) => args.iter().for_each(|a| _ = v.insert(a.clone(), get(a))),
        None => given.iter().filter(|(n, _)| !n.contains('.')).for_each(|(n, x)| _ = v.insert((*n).into(), x.json())),
    }
    for w in &spec.watch {
        v.insert(w.clone(), get(w));
    }
    v
}

impl Call {
    pub(super) fn ret_value(&mut self, r: V) {
        match r {
            V::Ent(e) if self.p.0.trace && self.ret => self.ents.push(("ret".into(), e)),
            V::Ent(_) => {}
            r if self.ret => _ = self.v.insert("ret".into(), r.json()),
            _ => {}
        }
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        if self.open {
            OPEN.with_borrow_mut(|o| _ = o.pop());
        }
        let mut rec = std::mem::take(&mut self.head);
        rec.insert("v".into(), Value::Object(std::mem::take(&mut self.v)));
        let mut o = self.p.out();
        o.depth = o.depth.saturating_sub(1);
        if self.p.0.trace {
            o.pending.push(super::trace::Pending { rec, ents: std::mem::take(&mut self.ents) });
            return;
        }
        let line = Value::Object(rec).to_string();
        _ = writeln!(o.w, "{line}");
    }
}

/// `r`, recorded as `call`'s result.
pub fn ret<T: Clone + Into<V>>(call: Option<Call>, r: T) -> T {
    if let Some(mut c) = call {
        c.ret_value(r.clone().into());
    }
    r
}
