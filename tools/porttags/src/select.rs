//! `porttags select`: the regress entries a branch's diff can move (docs/net/replay/REGRESS.md § Selective
//! gate). A changed line inside an instrumented `/// port:` fn of rsf-server selects the entries
//! whose `out/regress/<e>/coverage.json` reached that tag; one in another fn selects by the port
//! fns it reaches (`graph.rs`); one outside fns by all of the file's tags. Anything else the replay
//! binary is built from (other crates it links, tools/replay, data/, Cargo.lock) selects
//! everything. Always added: `rng_canary` entries, entries without coverage, entries whose toml changed.
//! With `--vectors <status>`: `VECTORS` (no regress) when every changed tag passes its vectors
//! (`vectors.rs`) and no entry toml changed.

use std::collections::{BTreeMap, BTreeSet};

use crate::diff::{self, Ranges};
use crate::{fns, graph, io};

const ENTRIES: &str = "data/regress";
const STORE: &str = "out/regress";
const SERVER_SRC: &str = "crates/rsf-server/src/";
const ROOT_ALL: &[&str] = &["Cargo.lock", "Cargo.toml", "rust-toolchain.toml"];
const TOOLS_ONLY: &[&str] = &[crate::pins::MAP, "data/systems.toml", crate::census::UNOBSERVABLE];
/// Linked crates whose port fns can record coverage through `rsf_vectors::cover::hit` ([`covered_tags`]).
const COVERED: &[&str] = &["crates/rsf-ai/src/", "crates/rsf-physics/src/"];
/// Library code of linked crates that regress replays never run (guard: tests::bot_driver_unreached).
pub const UNREACHED: &[&str] = &["crates/rsf-client/src/bot/"];

#[derive(Default)]
struct Sel {
    all: Option<String>,
    tags: BTreeSet<String>,
    entries: BTreeSet<String>,
    why: Vec<String>,
    head: Option<String>,
    graph: Option<graph::Graph>,
    /// Some tags are rsf-io device names (`io.rs`).
    io: bool,
}

impl Sel {
    fn all(&mut self, reason: String) {
        self.all.get_or_insert(reason);
    }

    /// The port fns a changed non-port fn or item `what` reaches (`graph.rs`); none = everything.
    fn reach(&mut self, path: &str, what: &str, tags: impl FnOnce(&graph::Graph) -> BTreeSet<String>) -> Result<(), String> {
        if self.graph.is_none() {
            self.graph = Some(graph::build(self.head.as_deref())?);
        }
        let tags = self.graph.as_ref().map(tags).unwrap_or_default();
        if tags.is_empty() {
            self.all(format!("{path}: {what} reaches no port fn"));
        } else {
            self.why.push(format!("{path}: {what} → {} tags", tags.len()));
            self.tags.extend(tags);
        }
        Ok(())
    }
}

pub fn select(base: &str, head: Option<&str>, verbose: bool, vectors: Option<&str>) -> Result<u8, String> {
    let mb = diff::git(&["merge-base", base, head.unwrap_or("HEAD")])?.trim().to_owned();
    let closure = crate::deps::replay_closure()?;
    let mut sel = Sel { head: head.map(str::to_owned), ..Sel::default() };
    for c in diff::changes(&mb, head)? {
        if let Some(p) = comments_only(&c, &mb, head) {
            sel.why.push(format!("{p}: comments only"));
            continue;
        }
        let whole = c.whole();
        let sides = [(c.old.as_deref(), Some(mb.as_str()), &c.old_ranges), (c.new.as_deref(), head, &c.new_ranges)];
        for (path, rev, ranges) in sides {
            let Some(path) = path else { continue };
            if !whole && ranges.is_empty() {
                continue;
            }
            classify(&mut sel, &closure, path, rev, ranges, whole)?;
        }
    }
    let names = entry_names()?;
    if let Some(r) = &sel.all {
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
                Some((_, false)) if sel.io => "no rsf-io coverage",
                Some((hits, _)) if hits.iter().any(|h| sel.tags.contains(h)) => "covers a changed fn",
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

/// The path of an in-place `.rs` change whose code tokens are unchanged (`comments.rs`): no binary moves.
/// Gotcha: not rsf-server, whose `#[hit]`/`#[port]` read the `/// port:` doc line (rsf-port).
fn comments_only<'a>(c: &'a diff::Change, mb: &str, head: Option<&str>) -> Option<&'a str> {
    let p = c.new.as_deref().filter(|p| p.ends_with(".rs") && !p.starts_with(SERVER_SRC) && c.old.as_deref() == Some(*p))?;
    let (a, b) = (diff::content(Some(mb), p)?, diff::content(head, p)?);
    crate::comments::same_code(&a, &b).then_some(p)
}

pub fn is_test(path: &str) -> bool {
    path.contains("/tests/") || path.ends_with("/tests.rs") || path.ends_with("_tests.rs")
}

/// Other crates' binaries, examples and benches: built beside the replay, never linked into it.
fn outside_replay(path: &str) -> bool {
    let target = ["/src/bin/", "/examples/", "/benches/"].iter().any(|d| path.contains(d)) || path.ends_with("/src/main.rs");
    (target && !path.starts_with("tools/replay/")) || UNREACHED.iter().any(|p| path.starts_with(p))
}

fn classify(sel: &mut Sel, closure: &[String], path: &str, rev: Option<&str>, ranges: &Ranges, whole: bool) -> Result<(), String> {
    if is_test(path) || outside_replay(path) {
        return Ok(());
    }
    if let Some(e) = path.strip_prefix(&format!("{ENTRIES}/")).and_then(|f| f.strip_suffix(".toml")) {
        sel.entries.insert(e.to_owned());
    } else if path.starts_with(SERVER_SRC) && path.ends_with(".rs") {
        return map_hunks(sel, path, rev, ranges, whole);
    } else if path.starts_with(io::DEVICE) && path.ends_with(".rs") {
        match io::tags(path, rev, ranges, whole) {
            Ok(t) => {
                sel.why.push(format!("{path}: {} traced device fns", t.len()));
                sel.tags.extend(t);
                sel.io = true;
            }
            Err(r) => sel.all(r),
        }
    } else if TOOLS_ONLY.contains(&path) {
        sel.why.push(format!("{path}: tooling data, no replay reads it"));
    } else if path.starts_with("data/") || ROOT_ALL.contains(&path) || path.starts_with(".cargo/") {
        sel.all(format!("{path} changed"));
    } else if path.ends_with(".rs") && COVERED.iter().any(|c| path.starts_with(c)) {
        match diff::content(rev, path).ok_or_else(|| format!("unreadable at {rev:?}")).and_then(|s| covered_tags(&s, ranges, whole)) {
            Ok(t) => {
                sel.why.push(format!("{path}: {} covered fns", t.len()));
                sel.tags.extend(t);
            }
            Err(r) => sel.all(format!("{path}: {r}")),
        }
    } else if closure.iter().any(|d| path.starts_with(d.as_str())) {
        sel.all(format!("{path}: the replay binary links it, no port coverage"));
    }
    Ok(())
}

fn map_hunks(sel: &mut Sel, path: &str, rev: Option<&str>, ranges: &Ranges, whole: bool) -> Result<(), String> {
    let Some(src) = diff::content(rev, path) else {
        sel.all(format!("{path}: unreadable at {rev:?}"));
        return Ok(());
    };
    let ff = match fns::parse(&src) {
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
            if let Some(t) = ff.enclosing(line, |f| f.hit_tag().is_some()).and_then(fns::FnItem::hit_tag) {
                sel.tags.insert(t.to_owned());
            } else if let Some(f) = ff.enclosing(line, |_| true) {
                helpers.insert(f.lines, f.clone());
            } else if let Some(i) = ff.item(line) {
                items.insert(i.to_owned());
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
        let tags: Vec<String> = ff.hit_tags().map(str::to_owned).collect();
        if tags.is_empty() {
            sel.all(format!("{path}: an item outside fns changed, no port fns in the file"));
        } else {
            sel.why.push(format!("{path}: an item outside fns changed → its {} tags", tags.len()));
            sel.tags.extend(tags);
        }
    }
    Ok(())
}

/// The tags of a [`COVERED`] file's changed lines. Every line outside `#[cfg(test)]` must sit in a fn
/// whose own first statement is `cover::hit` (`fns::leading_cover`); any other line (`use`, an item, a
/// helper, a trait impl, a nested uncovered fn) is `Err`: nothing bounds who runs it, so everything.
pub fn covered_tags(src: &str, ranges: &[(usize, usize)], whole: bool) -> Result<BTreeSet<String>, String> {
    let ff = fns::parse(src).map_err(|e| format!("unparsable: {e}"))?;
    let text: Vec<&str> = src.lines().collect();
    let all_lines = [(1, text.len())];
    let mut tags = BTreeSet::new();
    for &(a, b) in if whole { &all_lines[..] } else { ranges } {
        for line in a..=b.min(text.len()) {
            let t = text[line - 1].trim();
            if ff.test_only(line) || t.is_empty() || t.starts_with("//") {
                continue;
            }
            match ff.enclosing(line, |_| true).and_then(|f| f.cover.as_deref()) {
                Some(tag) => _ = tags.insert(tag.to_owned()),
                None => return Err(format!("line {line} is outside a fn led by cover::hit")),
            }
        }
    }
    Ok(tags)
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
fn coverage(name: &str) -> Option<(BTreeSet<String>, bool)> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{STORE}/{name}/coverage.json")).ok()?).ok()?;
    let hits = v["hits"].as_array()?.iter().filter_map(|h| h.as_str().map(str::to_owned)).collect();
    Some((hits, v["io_instrumented"].as_u64().is_some_and(|n| n > 0)))
}
