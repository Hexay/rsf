//! Running a set of vectors against a [`Port`]: per-fn counts, the first failure of each fn.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::check::{Outcome, Port, check_paired};
use crate::format::{Vector, load};
use crate::paired::Proof;

/// Skip reasons meaning the port has no body for the fn (check.rs, rsf-server's ServerPort::run; reason.rs).
pub const UNPORTED: &[&str] = &["not ported", "no invoker", "no-invoker: "];

/// A status entry's key for the passes that returned a value: this and the value's json.
pub const RET: &str = "ret=";

#[derive(Debug, Default)]
pub struct Counts {
    pub pass: usize,
    pub fail: usize,
    pub skip: usize,
    /// [`Outcome::FailUnmodelled`]s: not in `fail`, but they keep the fn from counting as verified.
    pub fail_unmodelled: usize,
    /// Passes that paired a value ([`crate::paired::count`] > 0): a stub can't pass those.
    pub proving: usize,
    /// The same under the rules before 2026-12-13 ([`crate::paired::Proof::paired_old`]).
    pub proving_old: usize,
    /// Passes with only a save change nobody has traced to the fn ([`crate::paired::Proof::save_unlisted`]).
    pub save_unlisted: usize,
    /// Proving passes with nothing but a constant fn's default return ([`crate::paired::Proof::constant`]).
    pub constant: usize,
    /// Fails on a record in doubt ([`crate::evidence::untrusted`]), counted in `fail` too.
    pub untrusted_fail: usize,
    /// Passes per recorded return, of the fns [`crate::evidence::judged`] names.
    pub rets: BTreeMap<String, usize>,
    pub first_fail: Option<(String, String)>,
    pub first_fail_unmodelled: Option<(String, String)>,
    pub skip_reasons: BTreeMap<String, usize>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub per_fn: BTreeMap<String, Counts>,
    /// `src` → outcome, for comparing two runs (`--shuffle`).
    pub outcomes: BTreeMap<String, Outcome>,
    /// Passing vectors' proving values ([`crate::paired::count`]), keyed as `outcomes`; absent = 0.
    pub paired: BTreeMap<String, usize>,
    /// Vanilla's recorded returns, keyed as `outcomes`; absent = void, null or not recorded.
    pub rets: BTreeMap<String, serde_json::Value>,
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
            let fu = if c.fail_unmodelled > 0 { format!(" fail-unmodelled {}", c.fail_unmodelled) } else { String::new() };
            // tools/vector-status.py parses this line
            let old = if (c.proving_old, c.save_unlisted) == (c.proving, 0) { String::new() } else { format!(" proving-old {} save-unlisted {}", c.proving_old, c.save_unlisted) };
            let told: Vec<String> = c.rets.iter().map(|(r, n)| format!("{r}:{n}")).collect();
            let old = format!("{old} constant {} rets {}", c.constant, if told.is_empty() { "-".to_owned() } else { told.join("|") });
            s.push_str(&format!("{f}: pass {} fail {}{fu} skip {} proving {}{old}{}\n",c.pass, c.fail, c.skip, c.proving, if why.is_empty() { String::new() } else { format!(" ({})", why.join(", ")) }));
        }
        for (f, c) in &self.per_fn {
            if let Some((src, e)) = &c.first_fail {
                s.push_str(&format!("FAIL {f} [{src}]: {e}\n"));
            }
            if let Some((src, e)) = &c.first_fail_unmodelled {
                s.push_str(&format!("FAIL-UNMODELLED {f} [{src}]: {e}\n"));
            }
        }
        let (p, f, k) = self.totals();
        let fu: usize = self.per_fn.values().map(|c| c.fail_unmodelled).sum();
        s.push_str(&format!("== vectors: pass {p} fail {f} fail-unmodelled {fu} skip {k}\n"));
        s
    }

    /// `{fn: {pass, fail, skip[, fail_unmodelled]}}`: what `porttags select --vectors` reads
    /// (docs/net/replay/REGRESS.md § Selective gate).
    pub fn status_json(&self) -> serde_json::Value {
        let m = self.per_fn.iter().map(|(f, c)| {
            let mut o = serde_json::json!({ "pass": c.pass, "fail": c.fail, "skip": c.skip, "proving": c.proving, "proving_old": c.proving_old, "constant": c.constant });
            for (r, n) in &c.rets {
                o[format!("{RET}{r}")] = (*n).into();
            }
            if c.untrusted_fail > 0 {
                o["untrusted_fail"] = c.untrusted_fail.into();
            }
            if c.save_unlisted > 0 {
                o["save_unlisted"] = c.save_unlisted.into();
            }
            if c.fail_unmodelled > 0 {
                o["fail_unmodelled"] = c.fail_unmodelled.into();
            }
            // skips because this port has no body for the fn: another body runs it (porttags passing.rs)
            let unported: usize = c.skip_reasons.iter().filter(|(r, _)| UNPORTED.iter().any(|u| r.starts_with(u))).map(|(_, n)| n).sum();
            if unported > 0 {
                o["unported"] = unported.into();
            }
            (f.clone(), o)
        });
        serde_json::Value::Object(m.collect())
    }

    /// Writes [`Self::status_json`] to the file `var` names, merged with `extra` (another run's status) by summing.
    pub fn status_to_env(&self, var: &str, extra: Option<&serde_json::Value>) {
        let Some(path) = std::env::var_os(var) else { return };
        let mut s = self.status_json();
        if let Some(e) = extra {
            add_status(&mut s, e);
        }
        std::fs::write(&path, s.to_string()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }

    /// Appends [`Self::outcomes_jsonl`] to `RSF_VECTORS_OUTCOMES` when it is set (every crate's vector test calls this).
    pub fn outcomes_to_env(&self) {
        let Some(path) = std::env::var_os("RSF_VECTORS_OUTCOMES") else { return };
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        std::io::Write::write_all(&mut f, self.outcomes_jsonl().as_bytes()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }

    /// One `{fn, src, outcome, why, paired, ret}` line per vector: what `tools/oracle/batch.py` reads (`RSF_VECTORS_OUTCOMES`).
    pub fn outcomes_jsonl(&self) -> String {
        let mut s = String::new();
        for (k, o) in &self.outcomes {
            let (f, src) = k.split_once(' ').unwrap_or((k, ""));
            let (tag, why) = match o {
                Outcome::Pass => ("pass", ""),
                Outcome::Fail(w) => ("fail", w.as_str()),
                Outcome::FailUnmodelled(w) => ("failu", w.as_str()),
                Outcome::Skip(w) => ("skip", w.as_str()),
            };
            let paired = self.paired.get(k).copied().unwrap_or(0);
            s.push_str(&serde_json::json!({ "fn": f, "src": src, "outcome": tag, "why": why, "paired": paired, "ret": self.rets.get(k) }).to_string());
            s.push('\n');
        }
        s
    }
}

/// `acc += s` for two [`Report::status_json`]s: per fn, per count.
pub fn add_status(acc: &mut serde_json::Value, s: &serde_json::Value) {
    let (Some(acc), Some(s)) = (acc.as_object_mut(), s.as_object()) else { return };
    for (f, c) in s {
        let a = acc.entry(f.clone()).or_insert_with(|| serde_json::json!({}));
        for (k, n) in c.as_object().into_iter().flatten() {
            a[k.as_str()] = (a.get(k).and_then(serde_json::Value::as_u64).unwrap_or(0) + n.as_u64().unwrap_or(0)).into();
        }
    }
}

/// Every vector of every `<fn>.jsonl` under `dir` (recursively), files in name order.
pub fn load_dir(dir: &Path) -> Result<Vec<Vector>, String> {
    let mut all = Vec::new();
    for p in &jsonl_files(dir)? {
        all.extend(load(p)?);
    }
    Ok(all)
}

/// Every `.jsonl` under `dir` (recursively), in name order.
pub fn jsonl_files(dir: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?.filter_map(Result::ok) {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "jsonl") {
                files.push(p);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// A vector's capture: its directory and its `src` before `#` (dirs reuse run names: r1, r2, …).
fn run_of(v: &Vector) -> (&Path, &str) {
    (&v.dir, v.src.split_once('#').map_or(v.src.as_str(), |(r, _)| r))
}

/// `vectors` in the given order. `probed` = every fn named by a vector or a recorded callee of the
/// same capture (vanilla's probe set there: another capture's fns were invisible to it).
pub fn run_all(vectors: &[Vector], port: &dyn Port) -> Report {
    let mut probed: HashMap<(&Path, &str), HashSet<String>> = HashMap::new();
    for v in vectors {
        let set = probed.entry(run_of(v)).or_default();
        set.insert(v.f.clone());
        set.extend(v.calls.iter().map(|c| c.f.clone()));
    }
    let mut rep = Report::default();
    let tamper = std::env::var("RSF_VECTORS_TAMPER").ok();
    for v in vectors {
        let mut proof = Proof::default();
        // around logs the bare Outcome: stepdiff parses it
        let out = crate::step::around(v, || {
            let (o, p) = check_paired(port, v, &probed[&run_of(v)]);
            proof = p;
            o
        });
        if proof.paired > 0 {
            rep.paired.insert(format!("{} {}", v.f, v.src), proof.paired);
        }
        if let Some(ret) = v.ret.as_ref().filter(|r| !r.is_null()) {
            rep.rets.insert(format!("{} {}", v.f, v.src), ret.clone());
        }
        if out == Outcome::Pass && tamper.as_ref().is_some_and(|t| t.split(',').any(|t| v.f.contains(t))) {
            let w = crate::tamper::witnesses(port, v, &probed[&run_of(v)]);
            let dir = v.dir.file_name().unwrap_or_default().display();
            println!("TAMPER {} {dir}/{} paired {}: {}", v.f, v.src, proof.paired, if w.is_empty() { "CANNOT FAIL".into() } else { w.join(", ") });
        }
        let c = rep.per_fn.entry(v.f.clone()).or_default();
        c.proving += usize::from(proof.paired > 0);
        c.proving_old += usize::from(proof.paired_old > 0);
        c.save_unlisted += usize::from(proof.save_unlisted);
        c.constant += usize::from(proof.constant && proof.paired > 0);
        c.untrusted_fail += usize::from(matches!(out, Outcome::Fail(_) | Outcome::FailUnmodelled(_)) && crate::evidence::untrusted(v));
        match &out {
            Outcome::Pass => {
                c.pass += 1;
                if let Some(r) = v.ret.as_ref().filter(|r| crate::evidence::judged(&v.f, Some(r)) && !crate::evidence::untrusted(v)) {
                    *c.rets.entry(r.to_string()).or_default() += 1;
                }
            }
            Outcome::Fail(e) => {
                c.fail += 1;
                c.first_fail.get_or_insert((v.src.clone(), e.clone()));
            }
            Outcome::Skip(r) => {
                c.skip += 1;
                *c.skip_reasons.entry(r.clone()).or_default() += 1;
            }
            Outcome::FailUnmodelled(e) => {
                c.fail_unmodelled += 1;
                c.first_fail_unmodelled.get_or_insert((v.src.clone(), e.clone()));
            }
        }
        rep.outcomes.insert(format!("{} {}", v.f, v.src), out);
    }
    rep
}

/// Every `<fn>.jsonl` directly under `dir`.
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
    Ok(run_all(&all, port))
}
