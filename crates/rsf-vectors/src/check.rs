//! The harness: a [`Port`] rebuilds a vector's `pre` state, calls its port of the fn and reports
//! what it holds after; [`run_dir`] compares that with `post` bit for bit.
//!
//! Rules: a field vanilla changed must be reported equal (a changed field the port does not model
//! fails unless [`Port::ignored`]); a field the port reports but vanilla left alone must still
//! equal its `pre` value; statics, pending invokes, the Random state and `ret` likewise; direct
//! probed callees compare in order (fn, ent, ret, the argument names both sides recorded).

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde_json::{Map, Value};

use crate::format::{Call, Vector, load};

/// What the port holds after the call.
#[derive(Debug, Default)]
pub struct Observed {
    /// Node id → modelled fields (vanilla names and encodings).
    pub nodes: BTreeMap<u64, Map<String, Value>>,
    /// Node id → pending invoke names, sorted; absent = not modelled.
    pub inv: BTreeMap<u64, Vec<String>>,
    pub statics: Map<String, Value>,
    pub rng: Option<[i64; 4]>,
    pub ret: Option<Value>,
    pub calls: Vec<Call>,
    /// `this` when it has no net id (a component such as `AIBrainSenses`): compared with the
    /// id-less node, as `nodes` are.
    pub this_node: Option<Map<String, Value>>,
}

pub trait Port {
    /// `None`: fn not ported. `Some(Err)`: ported, but this vector can't be built (skip reason).
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>>;
    /// Fields vanilla writes that the port deliberately does not model (client-only, cosmetic).
    fn ignored(&self, _ty: &str, _field: &str) -> bool {
        false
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
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Pass,
    Fail(String),
    Skip(String),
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
            self.calls.push(Call { f: f.to_string(), ent, args, ret: None, rng: None });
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
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| port.run(v, probed)));
    let Ok(run) = run else { return Outcome::Fail("port panicked".into()) };
    let obs = match run {
        None => return Outcome::Skip("not ported".into()),
        Some(Err(why)) => return Outcome::Skip(why),
        Some(Ok(o)) => o,
    };
    match compare(port, v, &obs) {
        Ok(()) => Outcome::Pass,
        Err(e) => Outcome::Fail(e),
    }
}

fn compare(port: &dyn Port, v: &Vector, obs: &Observed) -> Result<(), String> {
    if let Some(m) = &obs.this_node
        && let Some(n) = v.pre.nodes.iter().find(|n| n.id.is_none())
    {
        let changed = v.post.nodes.iter().find(|p| p.id.is_none());
        compare_fields(port, &n.ty, "this", &n.v, changed.map(|c| &c.v), Some(m))?;
    }
    for n in &v.pre.nodes {
        let Some(id) = n.id else { continue };
        let changed = v.post.node(id);
        let ours = obs.nodes.get(&id);
        compare_fields(port, &n.ty, &id.to_string(), &n.v, changed.map(|c| &c.v), ours)?;
        if let (Some(got), Some(old)) = (obs.inv.get(&id), &n.inv) {
            let want = changed.and_then(|c| c.inv.as_ref()).unwrap_or(old);
            if got != want {
                return Err(format!("{}#{id} invokes: vanilla {want:?} ours {got:?}", n.ty));
            }
        }
    }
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
    if v.partial {
        return Ok(());
    }
    if port.unordered_calls(&v.f) {
        let key = |c: &Call| serde_json::to_string(c).unwrap_or_default();
        let mut want: Vec<String> = v.calls.iter().map(key).collect();
        let mut got: Vec<String> = obs.calls.iter().map(key).collect();
        want.sort();
        got.sort();
        if want != got {
            return Err(format!("callees (any order): vanilla {want:?} ours {got:?}"));
        }
        return Ok(());
    }
    compare_calls(&v.calls, &obs.calls)
}

/// One node: every field vanilla wrote equals ours (or is ignored), none it kept did we change.
fn compare_fields(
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

fn compare_calls(want: &[Call], got: &[Call]) -> Result<(), String> {
    for (i, w) in want.iter().enumerate() {
        let Some(g) = got.get(i) else { return Err(format!("call {i}: vanilla {} ours none", w.f)) };
        if g.f != w.f || g.ent != w.ent {
            return Err(format!("call {i}: vanilla {}#{:?} ours {}#{:?}", w.f, w.ent, g.f, g.ent));
        }
        for (k, wv) in &w.args {
            if let Some(gv) = g.args.get(k)
                && gv != wv
            {
                return Err(format!("call {i} {}.{k}: vanilla {wv} ours {gv}", w.f));
            }
        }
        if let (Some(wr), Some(gr)) = (&w.ret, &g.ret)
            && wr != gr
        {
            return Err(format!("call {i} {} ret: vanilla {wr} ours {gr}", w.f));
        }
    }
    if got.len() > want.len() {
        return Err(format!("call {}: vanilla none ours {}", want.len(), got[want.len()].f));
    }
    Ok(())
}

#[derive(Debug, Default)]
pub struct Counts {
    pub pass: usize,
    pub fail: usize,
    pub skip: usize,
    pub first_fail: Option<(String, String)>,
    pub skip_reasons: BTreeMap<String, usize>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub per_fn: BTreeMap<String, Counts>,
}

impl Report {
    pub fn totals(&self) -> (usize, usize, usize) {
        self.per_fn.values().fold((0, 0, 0), |a, c| (a.0 + c.pass, a.1 + c.fail, a.2 + c.skip))
    }

    /// One line per fn, then the first failure of each failing fn.
    pub fn render(&self) -> String {
        let mut s = String::new();
        for (f, c) in &self.per_fn {
            let why: Vec<String> = c.skip_reasons.iter().map(|(r, n)| format!("{r} ×{n}")).collect();
            s.push_str(&format!("{f}: pass {} fail {} skip {}{}\n", c.pass, c.fail, c.skip, if why.is_empty() { String::new() } else { format!(" ({})", why.join(", ")) }));
        }
        for (f, c) in &self.per_fn {
            if let Some((src, e)) = &c.first_fail {
                s.push_str(&format!("FAIL {f} [{src}]: {e}\n"));
            }
        }
        let (p, f, k) = self.totals();
        s.push_str(&format!("== vectors: pass {p} fail {f} skip {k}\n"));
        s
    }
}

/// Every `<fn>.jsonl` under `dir`. `probed` = every fn named by a file or a recorded callee.
pub fn run_dir(dir: &Path, port: &dyn Port) -> Result<Report, String> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    files.sort();
    let mut all = Vec::new();
    for p in &files {
        all.extend(load(p)?);
    }
    let mut probed: HashSet<String> = all.iter().map(|v| v.f.clone()).collect();
    probed.extend(all.iter().flat_map(|v| v.calls.iter().map(|c| c.f.clone())));
    let mut rep = Report::default();
    for v in &all {
        let c = rep.per_fn.entry(v.f.clone()).or_default();
        match check(port, v, &probed) {
            Outcome::Pass => c.pass += 1,
            Outcome::Fail(e) => {
                c.fail += 1;
                c.first_fail.get_or_insert((v.src.clone(), e));
            }
            Outcome::Skip(r) => {
                c.skip += 1;
                *c.skip_reasons.entry(r).or_default() += 1;
            }
        }
    }
    Ok(rep)
}
