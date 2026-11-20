//! `porttags select`: the regress entries a branch's diff can move (docs/net/REPLAY.md § Selective
//! gate). A changed line inside an instrumented fn of a workspace crate the replay links selects
//! the entries whose `out/regress/<e>/coverage.json` reached its tag; one in another fn selects by
//! the instrumented fns it reaches (`graph.rs`); one outside fns by all of the file's tags. data/
//! files and Cargo.lock select everything when the replay reads them (`inputs.rs`); anything else
//! the replay binary is built from (tools/replay, rsf-port, manifests) selects everything. Always
//! added: `rng_canary` entries, entries without coverage, entries whose toml changed.
//! With `--vectors <status>`: `VECTORS` (no regress) when every changed tag passes its vectors
//! (`vectors.rs`) and no entry toml changed.

use std::collections::{BTreeMap, BTreeSet};

use crate::deps::Closure;
use crate::fns::FnItem;
use crate::diff::{self, Ranges};
use crate::{cover, graph, inputs, io};

const ENTRIES: &str = "data/regress";
const STORE: &str = "out/regress";
const ROOT_ALL: &[&str] = &["Cargo.toml", "rust-toolchain.toml"];
const TOOLS_ONLY: &[&str] = &[crate::pins::MAP, "data/systems.toml"];
/// Library code of linked crates that regress replays never run (guard: tests::bot_driver_unreached).
pub const UNREACHED: &[&str] = &["crates/rsf-client/src/bot/"];
/// Crates whose change re-expands every instrumented fn.
const EXPANDS_ALL: &[&str] = &["crates/rsf-port/"];
const DRIVER: &str = "tools/replay/src/";

struct Sel {
    all: Vec<String>,
    tags: BTreeSet<String>,
    entries: BTreeSet<String>,
    why: Vec<String>,
    head: Option<String>,
    graph: Option<graph::Graph>,
    closure: Closure,
    roots: Vec<String>,
    /// Some tags are rsf-io `traced` names (`io.rs`).
    io: bool,
    /// The `#[track]` tags among `tags`.
    track: BTreeSet<String>,
}

/// An entry's `coverage.json`.
struct Coverage {
    hits: BTreeSet<String>,
    /// Recorded with rsf-io's traced names.
    io: bool,
    /// The `#[track]` tags its binary had.
    tracked: BTreeSet<String>,
}

impl Sel {
    fn all(&mut self, reason: String) {
        if !self.all.contains(&reason) {
            self.all.push(reason);
        }
    }

    /// The tags a call of `f` records.
    fn add(&mut self, path: &str, f: &FnItem) {
        self.io |= path.starts_with(io::CRATE) && !f.cover.is_empty();
        if f.tracked {
            self.track.insert(cover::track_tag(path, f));
        }
        self.tags.extend(f.cover.iter().cloned());
    }

    /// The instrumented fns a changed non-port fn or item `what` reaches (`graph.rs`); none = everything.
    fn reach(&mut self, path: &str, what: &str, tags: impl FnOnce(&graph::Graph) -> BTreeSet<String>) -> Result<(), String> {
        if self.graph.is_none() {
            self.graph = Some(graph::build(self.head.as_deref(), &self.roots)?);
        }
        let g = self.graph.as_ref().ok_or("no graph")?;
        let tags = tags(g);
        if tags.is_empty() {
            self.all(format!("{path}: {what} reaches no port fn"));
        } else {
            self.why.push(format!("{path}: {what} → {} tags", tags.len()));
            self.io |= tags.iter().any(|t| g.is_io(t));
            self.track.extend(tags.iter().filter(|t| g.is_tracked(t)).cloned());
            self.tags.extend(tags);
        }
        Ok(())
    }
}

pub fn select(base: &str, head: Option<&str>, verbose: bool, vectors: Option<&str>) -> Result<u8, String> {
    let mb = diff::git(&["merge-base", base, head.unwrap_or("HEAD")])?.trim().to_owned();
    let closure = crate::deps::replay_closure()?;
    let roots = graph::crate_roots(&closure.dirs);
    let mut sel = Sel { all: Vec::new(), tags: BTreeSet::new(), entries: BTreeSet::new(), why: Vec::new(), head: head.map(str::to_owned), graph: None, closure, roots, io: false, track: BTreeSet::new() };
    for c in diff::changes(&mb, head)? {
        if c.old.as_deref() == Some("Cargo.lock") || c.new.as_deref() == Some("Cargo.lock") {
            match inputs::lock_changes(Some(&mb), head, &sel.closure.packages) {
                Ok(p) if p.is_empty() => sel.why.push("Cargo.lock: no package of the replay's closure changed".into()),
                Ok(p) => sel.all(format!("Cargo.lock: {} changed", p.into_iter().collect::<Vec<_>>().join(" "))),
                Err(e) => sel.all(e),
            }
            continue;
        }
        let whole = c.whole();
        let sides = [(c.old.as_deref(), Some(mb.as_str()), &c.old_ranges), (c.new.as_deref(), head, &c.new_ranges)];
        for (path, rev, ranges) in sides {
            let Some(path) = path else { continue };
            if !whole && ranges.is_empty() {
                continue;
            }
            classify(&mut sel, path, rev, ranges, whole)?;
        }
    }
    let names = entry_names()?;
    if let Some(r) = sel.all.first() {
        if verbose {
            sel.all.iter().for_each(|r| eprintln!("  ALL: {r}"));
        }
        eprintln!("porttags select: ALL {} entries ({r})", names.len());
        println!("ALL");
        return Ok(0);
    }
    if let Some(status) = vectors
        && sel.entries.is_empty()
        && !sel.tags.is_empty()
        && crate::vectors::all_pass(status, &sel.tags)?
    {
        eprintln!("porttags select: VECTORS ({} changed fns, each passes ≥ {} vectors)", sel.tags.len(), crate::vectors::MIN_PASS);
        println!("VECTORS");
        return Ok(0);
    }
    let mut picked: BTreeMap<String, &str> = BTreeMap::new();
    for n in &names {
        let why = if sel.entries.contains(n) {
            "toml changed"
        } else if canary(n) {
            "rng_canary"
        } else {
            match coverage(n) {
                None => "no coverage",
                Some(c) if sel.io && !c.io => "no rsf-io coverage",
                Some(c) if !sel.track.is_subset(&c.tracked) => "recorded before a changed fn was tracked",
                Some(c) if c.hits.iter().any(|h| sel.tags.contains(h)) => "covers a changed fn",
                Some(_) => continue,
            }
        };
        picked.insert(n.clone(), why);
    }
    if verbose {
        sel.why.iter().for_each(|w| eprintln!("  {w}"));
        eprintln!("  tags: {}", sel.tags.iter().cloned().collect::<Vec<_>>().join(" "));
        picked.iter().for_each(|(n, w)| eprintln!("  {n}: {w}"));
    }
    eprintln!("porttags select: {} of {} entries ({} changed tags)", picked.len(), names.len(), sel.tags.len());
    picked.keys().for_each(|n| println!("{n}"));
    Ok(0)
}

pub fn is_test(path: &str) -> bool {
    path.contains("/tests/") || path.ends_with("/tests.rs") || path.ends_with("_tests.rs")
}

/// Other crates' binaries, examples and benches: built beside the replay, never linked into it.
pub fn outside_replay(path: &str) -> bool {
    let target = ["/src/bin/", "/examples/", "/benches/"].iter().any(|d| path.contains(d)) || path.ends_with("/src/main.rs");
    (target && !path.starts_with("tools/replay/")) || UNREACHED.iter().any(|p| path.starts_with(p))
}

fn classify(sel: &mut Sel, path: &str, rev: Option<&str>, ranges: &Ranges, whole: bool) -> Result<(), String> {
    if is_test(path) || outside_replay(path) {
        return Ok(());
    }
    let src_root = sel.roots.iter().find(|r| path.starts_with(&format!("{r}src/"))).cloned();
    if let Some(e) = path.strip_prefix(&format!("{ENTRIES}/")).and_then(|f| f.strip_suffix(".toml")) {
        sel.entries.insert(e.to_owned());
    } else if path.ends_with("Cargo.toml") || ROOT_ALL.contains(&path) || path.starts_with(".cargo/") {
        sel.all(format!("{path} changed"));
    } else if TOOLS_ONLY.contains(&path) {
        sel.why.push(format!("{path}: tooling data, no replay reads it"));
    } else if path.starts_with("data/") {
        // a data file reaches a replay as a change to each line naming its path does
        let readers = inputs::data_readers(path, rev, &sel.closure.dirs)?;
        if readers.is_empty() {
            sel.why.push(format!("{path}: no replay source or entry names it"));
        }
        for (f, line) in readers {
            if f.ends_with(".rs") {
                sel.why.push(format!("{path}: read at {f}:{line}"));
                classify(sel, &f, rev, &vec![(line, line)], false)?;
            } else {
                sel.all(format!("{path} changed, {f}:{line} names it"));
            }
        }
    } else if path.starts_with(io::DEVICE) && path.ends_with(".rs") {
        match io::tags(path, rev, ranges, whole) {
            Ok(t) => {
                sel.why.push(format!("{path}: {} traced device fns", t.len()));
                sel.tags.extend(t);
                sel.io = true;
            }
            Err(r) => sel.all(r),
        }
    } else if src_root.is_some_and(|r| !EXPANDS_ALL.contains(&r.as_str())) && path.ends_with(".rs") {
        return map_hunks(sel, path, rev, ranges, whole, false);
    } else if path.starts_with(DRIVER) && path.ends_with(".rs") {
        return map_hunks(sel, path, rev, ranges, whole, true);
    } else if sel.closure.dirs.iter().any(|d| path.starts_with(d.as_str())) {
        sel.all(format!("{path}: the replay binary is built from it, no port coverage"));
    }
    Ok(())
}

/// `driver`: tools/replay, outside the graph: only lines in `#[track]` fns map.
fn map_hunks(sel: &mut Sel, path: &str, rev: Option<&str>, ranges: &Ranges, whole: bool, driver: bool) -> Result<(), String> {
    let Some(src) = diff::content(rev, path) else {
        sel.all(format!("{path}: unreadable at {rev:?}"));
        return Ok(());
    };
    let ff = match cover::parse_at(path, &src) {
        Ok(f) => f,
        Err(e) => {
            sel.all(format!("{path}: unparsable: {e}"));
            return Ok(());
        }
    };
    let text: Vec<&str> = src.lines().collect();
    let all_lines = [(1, text.len())];
    let (mut outside, mut helpers, mut items) = (false, BTreeMap::new(), BTreeSet::new());
    for &(a, b) in if whole { &all_lines[..] } else { ranges } {
        for line in a..=b.min(text.len()) {
            let t = text[line - 1].trim();
            if ff.inert(line) || t.is_empty() || t.starts_with("//") {
                continue;
            }
            if let Some(f) = ff.enclosing(line, |f| !f.cover.is_empty()) {
                sel.add(path, f);
            } else if driver {
                sel.all(format!("{path}: the replay driver, outside #[track] fns"));
            } else if let Some(f) = ff.enclosing(line, |_| true) {
                helpers.insert(f.lines, f.clone());
            } else if let Some((name, r)) = ff.item(line) {
                // innermost, so a line of the item's own (derive, serde attrs): its members change with it
                items.insert(name.clone());
                items.extend(ff.members(*r).map(str::to_owned));
            } else if let Some((_, r)) = ff.impl_at(line) {
                for f in ff.fns.iter().filter(|f| r.0 <= f.lines.0 && f.lines.1 <= r.1) {
                    if f.cover.is_empty() {
                        helpers.insert(f.lines, f.clone());
                    } else {
                        sel.add(path, f);
                    }
                }
            } else {
                outside = true;
            }
        }
    }
    for f in helpers.values() {
        sel.reach(path, &format!("fn {}", f.ident), |g| g.reach(f, path))?;
    }
    for i in &items {
        sel.reach(path, i, |g| g.up(i, path))?;
    }
    if outside {
        let covered: Vec<&FnItem> = ff.fns.iter().filter(|f| !f.cover.is_empty()).collect();
        if covered.is_empty() {
            sel.all(format!("{path}: an item outside fns changed, no port fns in the file"));
        } else {
            sel.why.push(format!("{path}: an item outside fns changed → its {} instrumented fns", covered.len()));
            covered.into_iter().for_each(|f| sel.add(path, f));
        }
    }
    Ok(())
}

fn entry_names() -> Result<Vec<String>, String> {
    let rd = std::fs::read_dir(ENTRIES).map_err(|e| format!("{ENTRIES}: {e}"))?;
    let mut out: Vec<String> = rd
        .filter_map(Result::ok)
        .filter_map(|d| d.file_name().to_str()?.strip_suffix(".toml").map(str::to_owned))
        .collect();
    out.sort();
    Ok(out)
}

fn canary(name: &str) -> bool {
    std::fs::read_to_string(format!("{ENTRIES}/{name}.toml"))
        .ok()
        .and_then(|s| s.parse::<toml::Table>().ok())
        .is_some_and(|t| t.get("rng_canary").and_then(toml::Value::as_bool) == Some(true))
}

/// The tags the entry's newest plain replay reached, and whether they include rsf-io's traced
/// names; `None` before its first.
fn coverage(name: &str) -> Option<Coverage> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{STORE}/{name}/coverage.json")).ok()?).ok()?;
    let strs = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|h| h.as_str().map(str::to_owned)).collect();
    v["hits"].as_array()?;
    Some(Coverage { hits: strs("hits"), io: v["io_instrumented"].as_u64().is_some_and(|n| n > 0), tracked: strs("tracked") })
}
