//! `porttags select`: the regress entries a branch's diff can move (docs/net/REPLAY.md § Selective
//! gate). A changed line inside an instrumented `/// port:` fn of rsf-server selects the entries
//! whose `out/regress/<e>/coverage.json` reached that tag; any other changed line of a file with
//! such fns selects by all of the file's tags; anything else the replay binary is built from
//! (other crates it links, tools/replay, data/, Cargo.lock) selects everything. Always added: the
//! `rng_canary` entries, entries without coverage and entries whose toml changed.

use std::collections::{BTreeMap, BTreeSet};

use crate::diff::{self, Ranges};
use crate::fns;

const ENTRIES: &str = "data/regress";
const STORE: &str = "out/regress";
const SERVER_SRC: &str = "crates/rsf-server/src/";
const ROOT_ALL: &[&str] = &["Cargo.lock", "Cargo.toml", "rust-toolchain.toml"];

#[derive(Default)]
struct Sel {
    all: Option<String>,
    tags: BTreeSet<String>,
    entries: BTreeSet<String>,
    why: Vec<String>,
}

impl Sel {
    fn all(&mut self, reason: String) {
        self.all.get_or_insert(reason);
    }
}

pub fn select(base: &str, head: Option<&str>, verbose: bool) -> Result<u8, String> {
    let mb = diff::git(&["merge-base", base, head.unwrap_or("HEAD")])?.trim().to_owned();
    let closure = crate::deps::replay_closure()?;
    let mut sel = Sel::default();
    for c in diff::changes(&mb, head)? {
        let whole = c.whole();
        let sides = [(c.old.as_deref(), Some(mb.as_str()), &c.old_ranges), (c.new.as_deref(), head, &c.new_ranges)];
        for (path, rev, ranges) in sides {
            let Some(path) = path else { continue };
            if !whole && ranges.is_empty() {
                continue;
            }
            classify(&mut sel, &closure, path, rev, ranges, whole);
        }
    }
    let names = entry_names()?;
    if let Some(r) = &sel.all {
        eprintln!("porttags select: ALL {} entries ({r})", names.len());
        println!("ALL");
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
                Some(hits) if hits.iter().any(|h| sel.tags.contains(h)) => "covers a changed fn",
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

fn is_test(path: &str) -> bool {
    path.contains("/tests/") || path.ends_with("/tests.rs") || path.ends_with("_tests.rs")
}

fn classify(sel: &mut Sel, closure: &[String], path: &str, rev: Option<&str>, ranges: &Ranges, whole: bool) {
    if is_test(path) {
        return;
    }
    if let Some(e) = path.strip_prefix(&format!("{ENTRIES}/")).and_then(|f| f.strip_suffix(".toml")) {
        sel.entries.insert(e.to_owned());
    } else if path.starts_with(SERVER_SRC) && path.ends_with(".rs") {
        map_hunks(sel, path, rev, ranges, whole);
    } else if path.starts_with("data/") || ROOT_ALL.contains(&path) || path.starts_with(".cargo/") {
        sel.all(format!("{path} changed"));
    } else if closure.iter().any(|d| path.starts_with(d.as_str())) {
        sel.all(format!("{path}: the replay binary links it, no port coverage"));
    }
}

fn map_hunks(sel: &mut Sel, path: &str, rev: Option<&str>, ranges: &Ranges, whole: bool) {
    let Some(src) = diff::content(rev, path) else { return sel.all(format!("{path}: unreadable at {rev:?}")) };
    let ff = match fns::parse(&src) {
        Ok(f) => f,
        Err(e) => return sel.all(format!("{path}: unparsable: {e}")),
    };
    let n = src.lines().count().max(1);
    let mut outside = whole;
    for &(a, b) in ranges {
        for line in a..=b.min(n) {
            if ff.in_test(line) {
                continue;
            }
            match ff.enclosing(line) {
                Some(f) => _ = sel.tags.insert(f.tag.clone()),
                None => outside = true,
            }
        }
    }
    if !outside {
        return;
    }
    let tags: Vec<String> = ff.instrumented().map(|f| f.tag.clone()).collect();
    if tags.is_empty() {
        return sel.all(format!("{path}: changed, no port fns in the file"));
    }
    sel.why.push(format!("{path}: change outside port fns → its {} tags", tags.len()));
    sel.tags.extend(tags);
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

/// The tags the entry's newest plain replay reached; `None` before its first.
fn coverage(name: &str) -> Option<BTreeSet<String>> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{STORE}/{name}/coverage.json")).ok()?).ok()?;
    Some(v["hits"].as_array()?.iter().filter_map(|h| h.as_str().map(str::to_owned)).collect())
}
