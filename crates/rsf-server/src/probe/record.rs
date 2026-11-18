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
}

/// Starts a record of `f` when it is configured; `site` runs only then.
pub fn call(world: &World, f: &'static str, site: impl FnOnce(&World) -> Site) -> Option<Call> {
    let probes = world.get_resource::<Probes>()?;
    let spec = probes.0.fns.get(f)?;
    probes.resolve(world);
    let s = site(world);
    let ent = s.ent;
    let of_ent = move || prefab(world, *world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(ent?))?);
    start(probes, spec, At::now(world, probes.0.epoch0), s, false, of_ent)
}

/// The prefab id of `e`.
pub fn prefab(world: &World, e: Entity) -> Option<u32> {
    world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id)
}

/// `loose`: the site could not tell `ent`/`user` (docs/net/PROBES.md § Comparing). `None` when
/// the spec's `when` turns the call down.
pub(super) fn start(p: &Probes, spec: &Spec, at: At, s: Site, loose: bool, prefab: impl FnOnce() -> Option<u32>) -> Option<Call> {
    if spec.within.as_deref().is_some_and(|p| !frames::in_flight(p))
        || spec.when.as_ref().is_some_and(|w| !w.admits(at, s.ent, s.user, prefab, &s.v))
    {
        return None;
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
        head.insert("stack".into(), frames::callers(|t| t == spec.f || spec.tags.iter().any(|x| x == t), spec.stack));
    }
    let v = select(spec, s.v);
    Some(Call { p: p.clone(), ret: spec.ret, head, v })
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
        if self.ret {
            self.v.insert("ret".into(), r.json());
        }
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        let mut rec = std::mem::take(&mut self.head);
        rec.insert("v".into(), Value::Object(std::mem::take(&mut self.v)));
        let mut o = self.p.out();
        o.depth = o.depth.saturating_sub(1);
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
