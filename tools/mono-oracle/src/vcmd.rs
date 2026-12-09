//! `vectors`: the oracle self-check (vanilla replayed from `pre` against its own recorded `post`
//! and `ret`), then the same vectors through rsf-io's ports, tallied per fn side by side.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rsf_io::vector::IoPort;
use rsf_io::vector::climate::ClimatePort;
use rsf_io::vector::powergrid::PowergridPort;
use rsf_vectors::check::{Observed, Outcome, Port};
use rsf_vectors::{Vector, format::load, run::run_all};
use serde_json::Value;

use crate::mono::Mono;
use crate::vport::MonoPort;

/// rsf-io's ports as its vector test composes them (crates/rsf-io/tests/vectors.rs).
pub struct IoPorts(ClimatePort, PowergridPort, IoPort);

impl IoPorts {
    /// Also silences rsf-io's "unported" panics (its port reports those as skips).
    pub fn new() -> Self {
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |p| {
            if !p.payload().downcast_ref::<String>().is_some_and(|s| s.starts_with(rsf_io::kind::UNPORTED)) {
                hook(p)
            }
        }));
        IoPorts(ClimatePort::load(), PowergridPort, IoPort)
    }
}

impl Port for IoPorts {
    fn run(&self, v: &Vector, probed: &std::collections::HashSet<String>) -> Option<Result<Observed, String>> {
        self.0.run(v, probed).or_else(|| self.1.run(v, probed)).or_else(|| self.2.run(v, probed))
    }
    fn ignored(&self, ty: &str, field: &str) -> bool {
        self.2.ignored(ty, field)
    }
    fn unordered_calls(&self, f: &str) -> bool {
        self.2.unordered_calls(f)
    }
    fn normalize_static(&self, key: &str, v: &Value) -> Value {
        self.2.normalize_static(key, v)
    }
    fn normalize_field(&self, ty: &str, field: &str, v: &Value) -> Value {
        self.2.normalize_field(ty, field, v)
    }
}

/// data/vectors and its io-* captures (rsf-io's vector set).
pub fn io_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![root.to_path_buf()];
    let mut subs: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("io-")))
        .collect();
    subs.sort();
    dirs.extend(subs);
    dirs
}

pub fn load_dir(dir: &Path) -> Result<Vec<Vector>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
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
    Ok(all)
}

/// A failure's subject (`Type#id.field`, `ret`, …) without the values, for tallying.
fn head(r: &str) -> String {
    let s = r.split(": ").next().unwrap_or(r);
    let s = s.split_once('#').map_or(s.to_string(), |(t, rest)| format!("{t}.{}", rest.split_once('.').map_or("", |x| x.1)));
    s.chars().take(90).collect()
}

/// `run_all`'s outcome key.
fn key(v: &Vector) -> String {
    format!("{} {}", v.f, v.src)
}

fn tag(o: Option<&Outcome>) -> &'static str {
    match o {
        Some(Outcome::Pass) => "pass",
        Some(Outcome::Fail(_)) => "fail",
        Some(Outcome::FailUnmodelled(_)) => "failu",
        Some(Outcome::Skip(_)) | None => "skip",
    }
}

/// `vector FN [N]`: the first N vectors of FN, each outcome in full (debugging the graph builder).
pub fn show(m: &Mono, root: &Path, f: &str, n: usize) -> Result<bool, String> {
    let oracle = MonoPort { m, only: vec![f.to_string()] };
    let mut shown = 0;
    for dir in io_dirs(root) {
        let all: Vec<Vector> = load_dir(&dir)?.into_iter().filter(|v| v.f == f).collect();
        let rep = run_all(&all, &oracle);
        for v in &all {
            if shown >= n {
                return Ok(true);
            }
            shown += 1;
            println!("{} [{}]: {:?}", v.f, v.src, rep.outcomes.get(&key(v)));
            if let Err(e) = oracle.observe(v) {
                println!("  {e}");
            }
        }
    }
    Ok(true)
}

/// Self-check plus the port cross-table. `only`: fn or type prefixes; empty = the fns rsf-io ports.
/// Ok(false) when the oracle fails a vector the port passes (the harness's own gap, listed).
pub fn run(m: &Mono, root: &Path, only: Vec<String>, verbose: bool) -> Result<bool, String> {
    let ours = IoPorts::new();
    let oracle = MonoPort { m, only };
    let mut cross: BTreeMap<String, BTreeMap<(&str, &str), usize>> = BTreeMap::new();
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    let (mut total, mut self_pass) = (0, 0);
    for dir in io_dirs(root) {
        let all = load_dir(&dir)?;
        let port_rep = run_all(&all, &ours);
        let unported = |v: &Vector| matches!(port_rep.outcomes.get(&key(v)), Some(Outcome::Skip(s)) if s == "not ported");
        let ported: Vec<Vector> = all.into_iter().filter(|v| oracle.wants(&v.f) && (!oracle.only.is_empty() || !unported(v))).collect();
        let rep = run_all(&ported, &oracle);
        if verbose {
            println!("== {}\n{}", dir.display(), rep.render());
        }
        for v in &ported {
            let (a, b) = (rep.outcomes.get(&key(v)), port_rep.outcomes.get(&key(v)));
            *cross.entry(v.f.clone()).or_default().entry((tag(a), tag(b))).or_default() += 1;
            total += 1;
            match a {
                Some(Outcome::Pass) => self_pass += 1,
                Some(Outcome::Skip(r)) => *reasons.entry(format!("skip: {r}")).or_default() += 1,
                Some(Outcome::Fail(r)) => *reasons.entry(format!("fail: {}", head(r))).or_default() += 1,
                Some(Outcome::FailUnmodelled(r)) => {
                    let (unmodelled, cause) = r.split_once("; ").unwrap_or((r, ""));
                    *reasons.entry(format!("fail: {} (unmodelled {})", head(cause), head(unmodelled))).or_default() += 1
                }
                None => {}
            }
        }
    }
    println!("fn: oracle/port → vectors");
    let mut gaps = 0;
    for (f, c) in &cross {
        let cells: Vec<String> = c.iter().map(|((a, b), n)| format!("{a}/{b} {n}")).collect();
        gaps += c.iter().filter(|((a, b), _)| *a != "pass" && *b == "pass").map(|(_, n)| n).sum::<usize>();
        println!("{f}: {}", cells.join(", "));
    }
    let mut rs: Vec<_> = reasons.into_iter().collect();
    rs.sort_by(|a, b| b.1.cmp(&a.1));
    for (r, n) in rs.iter().take(25) {
        println!("  ×{n} {r}");
    }
    println!("== oracle self-check: {self_pass}/{total} pass; {gaps} vectors the port passes and the oracle doesn't");
    Ok(gaps == 0)
}
