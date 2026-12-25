//! The harness: a [`Port`] rebuilds a vector's `pre` state, calls its port of the fn and reports
//! what it holds after; [`run_dir`] compares that with `post` bit for bit.
//!
//! Rules: a field vanilla changed must be reported equal (a changed field the port does not model
//! fails unless [`Port::ignored`]); a field the port reports but vanilla left alone must still
//! equal its `pre` value; statics, pending invokes, the Random state and `ret` likewise; direct
//! probed callees compare in order (fn, ent, ret, the argument names both sides recorded).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde_json::{Map, Value};

use crate::format::{Call, Node, Vector, unrecorded};
use crate::paired::Proof;
use crate::proto::Schema;
pub use crate::run::{Counts, Report, load_dir, run_all, run_dir};

/// What the port holds after the call.
#[derive(Debug, Default)]
pub struct Observed {
    /// Node id → modelled fields (vanilla names and encodings).
    pub nodes: BTreeMap<u64, Map<String, Value>>,
    /// Node id → ours' disk save (encoded `ProtoBuf.Entity`), for nodes vanilla recorded a save of.
    pub saves: BTreeMap<u64, Vec<u8>>,
    /// Nodes the call killed on ours.
    pub destroyed: BTreeSet<u64>,
    /// Node id → pending invoke names, sorted; absent = not modelled.
    pub inv: BTreeMap<u64, Vec<String>>,
    pub statics: Map<String, Value>,
    pub rng: Option<[i64; 4]>,
    pub ret: Option<Value>,
    /// `out` params after the call, against [`Vector::out`]; one the port doesn't report isn't compared.
    pub out: Map<String, Value>,
    pub calls: Vec<Call>,
    /// The fn ran without a world: callees and node saves are unknown, so neither compared nor proof.
    pub unobserved: bool,
    /// `this` when it has no net id (a component such as `AIBrainSenses`): compared with the
    /// id-less node, as `nodes` are.
    pub this_node: Option<Map<String, Value>>,
    /// Located component nodes ([`Node::part`]) → modelled fields, compared as `nodes` are.
    pub parts: BTreeMap<(u64, String), Map<String, Value>>,
    /// A Save port's msg after the call (encoded `ProtoBuf.Entity`), against [`Vector::msg`].
    pub msg: Option<Vec<u8>>,
    /// `msg` is ours' whole Save chain for `this`, not just the port's part: see [`compare_msg`].
    pub msg_chain: bool,
    /// Pre fields ours doesn't model, so the call ran without them. A pass stands, since ours reads
    /// no such field. A fail is [`Outcome::FailUnmodelled`] only if vanilla reads one ([`Port::read_by_vanilla`]).
    pub unmodelled: Vec<String>,
    /// The port panicked on a run with `unmodelled` fields (caught there): a fail.
    pub panicked: bool,
}

pub trait Port {
    /// `None`: fn not ported. `Some(Err)`: ported, but this vector can't be built (skip reason).
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>>;
    /// Fields (or save leaf paths) vanilla writes that the port deliberately does not model.
    fn ignored(&self, _ty: &str, _field: &str) -> bool {
        false
    }
    /// The build's proto schema, for nodes carrying a `save`.
    fn schema(&self) -> Option<&Schema> {
        None
    }
    /// The fn's direct callees run in an order vanilla doesn't fix (a HashSet walk): compare as a multiset.
    fn unordered_calls(&self, _f: &str) -> bool {
        false
    }
    /// Vanilla's value of static `key` in the port's canonical form (a HashSet's members sorted);
    /// the port reports its own statics already in that form.
    fn normalize_static(&self, _key: &str, v: &Value) -> Value {
        v.clone()
    }
    /// Vanilla's value of class field `field` of `ty` in the port's canonical form (as statics).
    fn normalize_field(&self, _ty: &str, _field: &str, v: &Value) -> Value {
        v.clone()
    }
    /// Whether vanilla's `f` reads the pre field an [`Observed::unmodelled`] entry names. Only `Some(true)`
    /// lets that field excuse a fail; unknown is a real fail.
    fn read_by_vanilla(&self, _f: &str, _unmodelled: &str) -> Option<bool> {
        None
    }
    /// Ours' port of `f` does vanilla callee `callee` in its own body (`/// inlines:`, docs/net/replay/CALLDIFF.md
    /// § Inlined callees): its calls are neither compared nor proof, on either side.
    fn inlined(&self, _f: &str, _callee: &str) -> bool {
        false
    }
}

/// The callees of `calls` compared for `f`: all but those ours' port inlines ([`Port::inlined`]).
pub(crate) fn compared<'a>(port: &dyn Port, f: &str, calls: &'a [Call]) -> Vec<&'a Call> {
    calls.iter().filter(|c| !port.inlined(f, &c.f)).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Pass,
    Fail(String),
    Skip(String),
    /// A fail with a pre field ours doesn't model ([`Observed::unmodelled`]) that vanilla's fn reads:
    /// `<first such field>; <fail>`. Not a test failure (the cause may be the missing field), but it
    /// blocks the fn from counting as verified, as a fail does.
    FailUnmodelled(String),
}

/// Direct callees as vanilla sees them: only probed fns count and nest.
#[derive(Debug, Default)]
pub struct Trace {
    probed: HashSet<String>,
    depth: i32,
    stack: Vec<bool>,
    pub calls: Vec<Call>,
}

impl Trace {
    pub fn new(probed: &HashSet<String>) -> Self {
        Self { probed: probed.clone(), depth: -1, stack: Vec::new(), calls: Vec::new() }
    }

    /// A port function's entry; pair with [`Trace::exit`].
    pub fn enter(&mut self, f: &str, ent: Option<u64>, args: &[(&str, Value)]) {
        let tracked = self.probed.contains(f);
        self.stack.push(tracked);
        if !tracked {
            return;
        }
        self.depth += 1;
        if self.depth == 1 {
            let args = args.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
            self.calls.push(Call { f: f.to_string(), ent, args, ..Call::default() });
        }
    }

    pub fn exit(&mut self, ret: Option<Value>) {
        if self.stack.pop() != Some(true) {
            return;
        }
        if self.depth == 1
            && let Some(c) = self.calls.last_mut()
        {
            c.ret = ret;
        }
        self.depth -= 1;
    }
}

pub fn check(port: &dyn Port, v: &Vector, probed: &HashSet<String>) -> Outcome {
    check_paired(port, v, probed).0
}

/// [`check`], and on a pass the values it proved (`paired::count`; none otherwise).
pub fn check_paired(port: &dyn Port, v: &Vector, probed: &HashSet<String>) -> (Outcome, Proof) {
    let none = Proof::default();
    if let Some(why) = crate::killed::unpaired(v).or_else(|| crate::lost::blocked(v)) {
        return (Outcome::Skip(why), none);
    }
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| port.run(v, probed)));
    let Ok(run) = run else { return (Outcome::Fail("port panicked".into()), none) };
    let obs = match run {
        None => return (Outcome::Skip("not ported".into()), none),
        Some(Err(why)) => return (Outcome::Skip(why), none),
        Some(Ok(o)) => o,
    };
    let compared = if obs.panicked { Err("port panicked".into()) } else { compare(port, v, &obs) };
    let e = match compared {
        Ok(()) => return (Outcome::Pass, crate::paired::count(port, v, &obs)),
        Err(e) => e,
    };
    match (obs.unmodelled.iter().find(|u| port.read_by_vanilla(&v.f, u) == Some(true)), obs.unmodelled.first()) {
        (Some(u), _) => (Outcome::FailUnmodelled(format!("{u}; {e}")), none),
        // the field without its "not settable" (tools/vector-triage.py files that under bench)
        (None, Some(u)) => (Outcome::Fail(format!("{e}; unread unsettable {}", u.split(':').next().unwrap_or(u))), none),
        (None, None) => (Outcome::Fail(e), none),
    }
}

fn compare(port: &dyn Port, v: &Vector, obs: &Observed) -> Result<(), String> {
    if let Some(m) = &obs.this_node
        && let Some(n) = v.pre.nodes.iter().find(|n| n.id.is_none())
    {
        // an id-less post node is recorded whole, not as a diff: keep only what the call changed
        let post = v.post.nodes.iter().find(|p| p.id.is_none() && !p.destroyed);
        let changed = post.map(|c| {
            c.v.iter().filter(|(k, x)| n.v.get(*k) != Some(*x)).map(|(k, x)| (k.clone(), x.clone())).collect::<Map<_, _>>()
        });
        // a Mono-oracle post holds only the fields it read back: one it lacks is unknown, not kept
        let read: Map<_, _>;
        let ours = if v.oracle {
            read = m.iter().filter(|(k, _)| post.is_some_and(|p| p.v.contains_key(*k))).map(|(k, x)| (k.clone(), x.clone())).collect();
            &read
        } else {
            m
        };
        compare_fields(port, &n.ty, "this", &n.v, changed.as_ref(), Some(ours))?;
    }
    for n in &v.pre.nodes {
        let Some((host, at)) = n.part() else { continue };
        let Some(ours) = obs.parts.get(&(host, at.to_owned())) else { continue };
        let changed = v.post.part(host, at);
        compare_fields(port, &n.ty, &format!("{host}.{at}"), &n.v, changed.map(|c| &c.v), Some(ours))?;
    }
    for n in &v.pre.nodes {
        let Some(id) = n.id else { continue };
        let changed = v.post.node(id);
        // one killed before the call stays: the port built it alive (its fn can't tell)
        let killed = changed.is_some_and(|c| c.destroyed) && !n.destroyed;
        if killed != obs.destroyed.contains(&id) {
            return Err(format!("{}#{id}: vanilla {} ours {}", n.ty, life(killed), life(!killed)));
        }
        if killed {
            continue;
        }
        // a Save's viewer is its input, not its output: its save moves with realtime between the snapshots
        if v.save_viewer() != Some(id) && !v.oracle && !obs.unobserved {
            compare_save(port, n, changed, obs)?;
        }
        let ours = obs.nodes.get(&id);
        compare_fields(port, &n.ty, &id.to_string(), &n.v, changed.map(|c| &c.v), ours)?;
        if let (Some(got), Some(old)) = (obs.inv.get(&id), &n.inv) {
            let want = changed.and_then(|c| c.inv.as_ref()).unwrap_or(old);
            if got != want {
                return Err(format!("{}#{id} invokes: vanilla {want:?} ours {got:?}", n.ty));
            }
        }
    }
    compare_msg(port, v, obs)?;
    for (k, got) in &obs.statics {
        let Some(want) = v.post.s.get(k).or_else(|| v.pre.s.get(k)) else { continue };
        let want = &port.normalize_static(k, want);
        if got != want {
            return Err(format!("static {k}: vanilla {want} ours {got}"));
        }
    }
    if let (Some(got), Some(want)) = (obs.rng, v.post.rng.or(v.pre.rng))
        && got != want
    {
        return Err(format!("Random.state: vanilla {want:?} ours {got:?}"));
    }
    if let Some(want) = &v.ret
        && obs.ret.as_ref() != Some(want)
    {
        return Err(format!("ret: vanilla {want} ours {}", obs.ret.as_ref().map(Value::to_string).unwrap_or("none".into())));
    }
    for (k, got) in &obs.out {
        if v.out.get(k) != Some(got) {
            return Err(format!("out {k}: vanilla {} ours {got}", v.out.get(k).map(Value::to_string).unwrap_or("not recorded".into())));
        }
    }
    if v.partial || obs.unobserved {
        return Ok(());
    }
    let (want, got) = (compared(port, &v.f, &v.calls), compared(port, &v.f, &obs.calls));
    if port.unordered_calls(&v.f) {
        // the other fields are not compared (format.rs)
        let key = |c: &&Call| serde_json::to_string(&Call { f: c.f.clone(), ent: c.ent, args: c.args.clone(), ret: c.ret.clone(), ..Call::default() }).unwrap_or_default();
        let mut want: Vec<String> = want.iter().map(key).collect();
        let mut got: Vec<String> = got.iter().map(key).collect();
        want.sort();
        got.sort();
        if want != got {
            return Err(format!("callees (any order): vanilla {want:?} ours {got:?}"));
        }
        return Ok(());
    }
    compare_calls(&want, &got)
}

/// One node: every field vanilla wrote equals ours (or is ignored), none it kept did we change.
pub(crate) fn compare_fields(
    port: &dyn Port,
    ty: &str,
    id: &str,
    pre: &Map<String, Value>,
    changed: Option<&Map<String, Value>>,
    ours: Option<&Map<String, Value>>,
) -> Result<(), String> {
    if let Some(ch) = changed {
        for (k, want) in ch {
            let want = &port.normalize_field(ty, k, want);
            match ours.and_then(|m| m.get(k)) {
                None if unrecorded(want) => {}
                Some(got) if unrecorded(want) && !got.is_null() => {}
                Some(got) if got == want => {}
                Some(got) => return Err(format!("{ty}#{id}.{k}: vanilla {want} ours {got}")),
                None if port.ignored(ty, k) => {}
                None => return Err(format!("{ty}#{id}.{k}: vanilla wrote {want}, not modelled")),
            }
        }
    }
    for (k, got) in ours.into_iter().flatten() {
        if changed.is_some_and(|c| c.contains_key(k)) {
            continue;
        }
        if let Some(old) = pre.get(k).map(|o| port.normalize_field(ty, k, o))
            && &old != got
        {
            return Err(format!("{ty}#{id}.{k}: vanilla kept {old} ours {got}"));
        }
    }
    Ok(())
}

fn compare_calls(want: &[&Call], got: &[&Call]) -> Result<(), String> {
    for (i, w) in want.iter().enumerate() {
        let Some(g) = got.get(i) else { return Err(format!("call {i}: vanilla {} ours none", w.f)) };
        if g.f != w.f || g.ent != w.ent {
            return Err(format!("call {i}: vanilla {}#{:?} ours {}#{:?}", w.f, w.ent, g.f, g.ent));
        }
        for (k, wv) in &w.args {
            // vanilla names an Item or ItemDefinition arg `{"item": uid}` / `{"itemid": id}`, ours passes the number
            let id = wv.get("item").or_else(|| wv.get("itemid"));
            if let Some(gv) = g.args.get(k)
                && gv != wv
                && Some(gv) != id
                && !unrecorded(wv)
            {
                return Err(format!("call {i} {}.{k}: vanilla {wv} ours {gv}", w.f));
            }
        }
        if let (Some(wr), Some(gr)) = (&w.ret, &g.ret)
            && wr != gr
            && !unrecorded(wr)
        {
            return Err(format!("call {i} {} ret: vanilla {wr} ours {gr}", w.f));
        }
    }
    if got.len() > want.len() {
        return Err(format!("call {}: vanilla none ours {}", want.len(), got[want.len()].f));
    }
    Ok(())
}

fn life(killed: bool) -> &'static str {
    if killed { "killed it" } else { "kept it" }
}

/// A Save's msg after the call equals vanilla's, leaf by leaf. A port that doesn't report it
/// passes only a disk save, which the node saves already cover.
/// Vanilla's msg holds the probed override's whole `base.Save` chain. A chain msg
/// ([`Observed::msg_chain`]) skips top-level groups vanilla's lacks: a subclass of the override
/// writes them after the probed call returns.
fn compare_msg(port: &dyn Port, v: &Vector, obs: &Observed) -> Result<(), String> {
    let Some(want) = &v.msg else { return Ok(()) };
    let ty = v.this().map_or("this", |n| n.ty.as_str());
    let Some(ours) = &obs.msg else {
        let disk = v.save_info().and_then(|i| i.get("forDisk")).and_then(Value::as_bool).unwrap_or(true);
        return if disk { Ok(()) } else { Err(format!("{ty} info.msg: vanilla wrote a network save, ours reported no msg")) };
    };
    let schema = port.schema().ok_or("info.msg, no proto schema")?;
    let groups: BTreeSet<String> =
        if obs.msg_chain { crate::save::decode(schema, want)?.keys().map(|k| top_group(k).to_owned()).collect() } else { BTreeSet::new() };
    let later = |p: &str| obs.msg_chain && !groups.contains(top_group(p));
    crate::save::compare_leaves(schema, &format!("{ty} info.msg"), want, ours, &|p| later(p) || port.ignored(ty, p))
}

/// A leaf path's top-level field: `baseEntity.pos.x` → `baseEntity`.
fn top_group(path: &str) -> &str {
    path.split(['.', '[']).next().unwrap_or(path)
}

/// A node with a vanilla save: ours' save after the call equals vanilla's post save.
fn compare_save(port: &dyn Port, n: &Node, post: Option<&Node>, obs: &Observed) -> Result<(), String> {
    let (Some(id), Some(_)) = (n.id, &n.save) else { return Ok(()) };
    let schema = port.schema().ok_or("saved node, no proto schema")?;
    let ours = obs.saves.get(&id).ok_or_else(|| format!("{}#{id}: vanilla saved it, ours reported no save", n.ty))?;
    crate::save::compare(schema, n, post, ours, &|p| port.ignored(&n.ty, p))
}
