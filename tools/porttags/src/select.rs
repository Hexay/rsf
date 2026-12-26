//! `porttags select`: the regress entries a branch's diff can move (docs/net/replay/REGRESS.md § Selective
//! gate). A changed line inside an instrumented `/// port:` fn of rsf-server selects the entries
//! whose `out/regress/<e>/coverage.json` reached that tag; one in another fn selects by the port
//! fns it reaches (`graph.rs`); one outside fns by all of the file's tags. Anything else the replay
//! binary is built from (other crates it links, tools/replay, data/, Cargo.lock) selects
//! everything, except tooling-only data (`TOOLS_ONLY`, `REPLAY_UNREAD`, a vector dir's `known.txt`) and judge code
//! and data (`judged.rs`). Always added: `rng_canary` entries, entries without coverage, entries whose toml changed.
//! With `--vectors <status>`: `VECTORS` (no regress) when every changed tag passes its vectors
//! (`vectors.rs`) and no entry toml changed.
//! `--strict`: only a changed line inside a port fn selects by tag; anything the
//! name graph or a file's tags would map (other fns, items, consts, impl headers, macros) selects everything.
//! `--coverage DIR` reads each entry's coverage from `DIR/<entry>/coverage.json` (one binary's run dirs).

use std::collections::{BTreeMap, BTreeSet};

use crate::diff::{self, Ranges};
use crate::entries::{self, ENTRIES};
use crate::{fns, graph, io, unity};

const SERVER_SRC: &str = "crates/rsf-server/src/";
/// The regress replays' probe config (tools/replay/src/probe_report.rs DEFAULT).
const PROBES: &str = "data/probes.toml";
const ROOT_ALL: &[&str] = &["Cargo.lock", "Cargo.toml", "rust-toolchain.toml"];
const TOOLS_ONLY: &[&str] = &[crate::pins::MAP, "data/systems.toml", crate::census::UNOBSERVABLE];
/// data/ paths no replay opens (its header has the proof); also left out of the regress cache key.
pub const REPLAY_UNREAD: &str = "data/replay-unread.txt";
/// Linked files that may name a [`REPLAY_UNREAD`] path: only other subcommands reach them, never a
/// regress child (check a new one with strace). Read by tests::replay_unread_data_unnamed.
#[cfg(test)]
pub const UNREAD_NAMERS: &[(&str, &str)] = &[
    ("crates/rsf-vectors/src/cli.rs", "`replay vectors` and the vectors bin"),
    ("crates/rsf-server/src/vector/mod.rs", "`ServerPort::new`: only the vector and emit tests and the fastloop runner make one"),
    ("crates/rsf-server/src/vector/statics.rs", "the vector harness (`replay vectors`)"),
    ("tools/replay/src/probes_gen.rs", "`replay probes-gen`"),
    ("tools/replay/src/probes_vectors.rs", "`replay probes-gen --vectors`"),
    ("tools/replay/src/calldiff/arm.rs", "`replay calldiff gen`"),
    ("tools/calldiff/src/stepdiff.rs", "calldiff's report (the vector probe file to re-arm)"),
    ("tools/fidelity/src/cli/compare.rs", "a module of fidelity's main.rs, not its lib"),
    ("tools/fidelity/src/cli/passes.rs", "a module of fidelity's main.rs, not its lib"),
    ("tools/fidelity/src/cli/settings.rs", "a module of fidelity's main.rs, not its lib"),
    ("tools/fidelity/src/cli/statediff.rs", "a module of fidelity's main.rs, not its lib"),
];
/// Library code of linked crates that regress replays never run (guard: tests::bot_driver_unreached).
pub const UNREACHED: &[&str] = &["crates/rsf-client/src/bot/"];

#[derive(Default)]
struct Sel {
    /// Every reason the diff selects everything (-v lists them all).
    all: Vec<String>,
    tags: BTreeSet<String>,
    entries: BTreeSet<String>,
    why: Vec<String>,
    /// Per tree (`None` = the worktree): a removed line's users are found in the base tree's graph.
    graphs: BTreeMap<Option<String>, graph::Graph>,
    /// The merge base: names it doesn't know are new.
    base: Option<String>,
    /// Some tags are rsf-io device names (`io.rs`).
    io: bool,
    /// Some tags are rsf-unity `#[cover]` fns' (`unity.rs`).
    unity: bool,
    off: Option<Vec<(String, String)>>,
    strict: bool,
}

impl Sel {
    /// Why the gate's replay build leaves `path` out, if it does (`gated.rs`).
    fn gated_off(&mut self, closure: &[String], path: &str) -> Result<Option<String>, String> {
        if self.off.is_none() {
            self.off = Some(crate::gated::off_modules(closure)?);
        }
        let off = self.off.as_deref().unwrap_or_default();
        Ok(off.iter().find(|(m, _)| path == format!("{m}.rs") || path.starts_with(&format!("{m}/"))).map(|(_, f)| f.clone()))
    }

    fn all(&mut self, reason: String) {
        self.all.push(reason);
    }

    /// The port fns a changed non-port fn or item `what` of tree `rev` reaches in that tree (`graph.rs`); none = everything.
    fn reach(&mut self, path: &str, rev: Option<&str>, what: &str, tags: impl FnOnce(&graph::Graph) -> BTreeSet<String>) -> Result<(), String> {
        if self.strict {
            self.all(format!("{path}: {what} changed, not a port fn's body (--strict)"));
            return Ok(());
        }
        let tags = tags(self.graph(rev)?);
        if tags.is_empty() {
            self.all(format!("{path}: {what} reaches no port fn"));
        } else {
            self.why.push(format!("{path}: {what} → {} tags", tags.len()));
            self.tags.extend(tags);
        }
        Ok(())
    }

    fn graph(&mut self, rev: Option<&str>) -> Result<&graph::Graph, String> {
        let key = rev.map(str::to_owned);
        if !self.graphs.contains_key(&key) {
            self.graphs.insert(key.clone(), graph::build(rev)?);
        }
        Ok(&self.graphs[&key])
    }

    /// Whether a head-side fn or item named `names` (with its owner or outer struct) is new, outside any trait
    /// impl: the base tree knows none of the names, so only changed lines can name it and they select
    /// on their own. Gotcha: a trait impl fn can override a default no changed line calls; and a name the
    /// base knows can shadow (a glob import, an inherent method over a trait one).
    fn added(&mut self, path: &str, rev: Option<&str>, in_trait_impl: bool, names: &[&str]) -> Result<bool, String> {
        let Some(base) = self.base.clone().filter(|b| rev != Some(b.as_str()) && !in_trait_impl) else { return Ok(false) };
        let g = self.graph(Some(&base))?;
        let new = names.iter().any(|n| !g.knows(n));
        if new {
            self.why.push(format!("{path}: {} is new (unknown at the base, no trait impl)", names.join(" of ")));
        }
        Ok(new)
    }
}

pub struct Opts<'a> {
    pub base: &'a str,
    pub head: Option<&'a str>,
    pub verbose: bool,
    pub vectors: Option<&'a str>,
    pub strict: bool,
    pub coverage: Option<&'a str>,
    /// On ALL, print `ALL` on stderr's summary line but still the coverage picks on stdout: the wave measures the rest.
    pub targeted: bool,
}

/// Every change of merge-base(base, head)..head (the worktree when `head` is None) classified.
fn changed_sel(base: &str, head: Option<&str>, strict: bool) -> Result<Sel, String> {
    let mb = diff::git(&["merge-base", base, head.unwrap_or("HEAD")])?.trim().to_owned();
    let closure = crate::deps::replay_closure()?;
    let mut sel = Sel { base: Some(mb.clone()), strict, ..Sel::default() };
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
    Ok(sel)
}

/// [`changed`]'s answer: every reason the diff can change all fns, and the port tags it can change.
pub fn changed_tags(base: &str, head: Option<&str>) -> Result<(Vec<String>, BTreeSet<String>), String> {
    let sel = changed_sel(base, head, false)?;
    Ok((sel.all, sel.tags))
}

/// `porttags changed [--base REV] [--head REV]`: the port tags the diff can change, one per line, or one
/// `ALL <reason>` line (select's rules without the regress entries; the oracle batch's rerun set,
/// docs/oracle/BATCH.md § Incremental).
pub fn changed(base: &str, head: Option<&str>) -> Result<u8, String> {
    let sel = changed_sel(base, head, false)?;
    match sel.all.first() {
        Some(r) => println!("ALL {r}"),
        None => sel.tags.iter().for_each(|t| println!("{t}")),
    }
    Ok(0)
}

pub fn select(o: &Opts) -> Result<u8, String> {
    let (head, verbose, vectors) = (o.head, o.verbose, o.vectors.filter(|_| !o.strict));
    let sel = changed_sel(o.base, head, o.strict)?;
    let names = entries::names()?;
    if let Some(r) = sel.all.first() {
        eprintln!("porttags select: ALL {} entries ({r})", names.len());
        if verbose {
            sel.all.iter().for_each(|r| eprintln!("  ALL: {r}"));
        }
        if !o.targeted {
            println!("ALL");
            return Ok(0);
        }
    }
    if let Some(status) = vectors
        && sel.all.is_empty()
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
        } else if entries::canary(n) {
            "rng_canary"
        } else {
            match entries::coverage(n, o.coverage) {
                None => "no coverage",
                Some(c) if sel.io && !c.io => "no rsf-io coverage",
                Some(c) if sel.unity && !c.unity => "no rsf-unity coverage",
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
pub fn outside_replay(path: &str) -> bool {
    let target = ["/src/bin/", "/examples/", "/benches/"].iter().any(|d| path.contains(d)) || path.ends_with("/src/main.rs");
    (target && !path.starts_with("tools/replay/")) || UNREACHED.iter().any(|p| path.starts_with(p))
}

/// A vector dir's explained-fails list: read only by `crates/rsf-server/tests/vectors.rs`. Other
/// `data/vectors` files still select everything (no proof the replay never reads them).
fn bench_known(path: &str) -> bool {
    path.starts_with("data/vectors/") && path.ends_with("/known.txt")
}

/// The data/ paths `REPLAY_UNREAD` lists (none when it's absent).
pub fn replay_unread() -> Result<Vec<String>, String> {
    match std::fs::read_to_string(REPLAY_UNREAD) {
        Ok(t) => Ok(t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_owned).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{REPLAY_UNREAD}: {e}")),
    }
}

fn classify(sel: &mut Sel, closure: &[String], path: &str, rev: Option<&str>, ranges: &Ranges, whole: bool) -> Result<(), String> {
    // the judge rule's own lists and guards: a branch that edits them also decides what its judge edits select
    if path.starts_with("tools/porttags/src/judged") {
        sel.all(format!("{path}: the judge rule itself changed"));
        return Ok(());
    }
    if is_test(path) || outside_replay(path) {
        return Ok(());
    }
    if path.ends_with(".rs")
        && closure.iter().any(|d| path.starts_with(d.as_str()))
        && let Some(f) = sel.gated_off(closure, path)?
    {
        sel.why.push(format!("{path}: not in the replay build ({f})"));
        return Ok(());
    }
    if let Some(e) = path.strip_prefix(&format!("{ENTRIES}/")).and_then(|f| f.strip_suffix(".toml")) {
        sel.entries.insert(e.to_owned());
    } else if graph::SRCS.iter().any(|s| path.starts_with(&format!("{s}/"))) && path.ends_with(".rs") {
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
    } else if path.starts_with(unity::SRC) && path.ends_with(".rs") {
        match unity::tags(path, rev, ranges, whole) {
            Ok(t) => {
                sel.why.push(format!("{path}: {} #[cover] fns", t.len()));
                sel.tags.extend(t);
                sel.unity = true;
            }
            Err(r) => sel.all(r),
        }
    } else if TOOLS_ONLY.contains(&path) || bench_known(path) || replay_unread()?.iter().any(|u| path.starts_with(u.as_str())) {
        sel.why.push(format!("{path}: tooling data, no replay reads it"));
    } else if let Some(why) = crate::judged::why(path) {
        sel.why.push(format!("{path}: {why}"));
    } else if path.starts_with("data/") || ROOT_ALL.contains(&path) || path.starts_with(".cargo/") {
        sel.all(format!("{path} changed"));
    } else if closure.iter().any(|d| path.starts_with(d.as_str())) {
        sel.all(format!("{path}: the replay binary links it, no port coverage"));
    }
    Ok(())
}

/// What a method's impl self type `o` reaches: through `path`'s own type, else every fn naming any `o`.
fn owner_reach(g: &graph::Graph, o: &str, path: &str) -> BTreeSet<String> {
    let t = g.up(o, path);
    if t.is_empty() { g.up_any(o) } else { t }
}

/// A fn's `#[hit]` attribute or `/// port:` doc line (single-line forms; anything else maps as code).
fn probe_line(t: &str) -> bool {
    t.starts_with("/// port:") || t == "#[hit]" || t == "#[crate::probe::hit]" || t.starts_with("#[hit(\"") || t.starts_with("#[crate::probe::hit(\"")
}

/// A changed `#[hit]` or `/// port:` line of `f`. Gotcha: `#[hit]`'s tag reaches the replay's bytes only as a probe
/// record's name (`#[port]` fns) or through a `PROBES` spec naming it (`within`, `stack`); `#[hit]` alone opens a
/// `+rsf.trace` record (off in regress), the coverage bit and the vector invoker (crates/rsf-port/src/lib.rs `wrap`).
fn probe_tag_line(sel: &mut Sel, path: &str, rev: Option<&str>, f: &fns::FnItem) -> Result<(), String> {
    let Some(tag) = f.tag.as_deref() else { return Ok(()) };
    if tag_line_moves(f.port, diff::content(rev, PROBES).as_deref(), tag) {
        sel.tags.insert(tag.to_owned());
    } else {
        sel.why.push(format!("{path}: fn {}'s probe tag line only (#[hit], not in {PROBES})", f.ident));
    }
    Ok(())
}

/// Whether a tag line can move bytes: a `#[port]` fn's, or one the probe config names (unreadable: assume it does).
fn tag_line_moves(port: bool, probes: Option<&str>, tag: &str) -> bool {
    port || probes.is_none_or(|p| p.contains(tag))
}

/// A fn is new when its name or its impl's self type is.
fn fn_names(f: &fns::FnItem) -> Vec<&str> {
    std::iter::once(f.ident.as_str()).chain(f.owner.as_deref()).collect()
}

/// An item or field is new when its outermost named item is (a field of a new struct).
fn outermost<S: AsRef<str>>(chain: &[S]) -> Vec<&str> {
    chain.last().map(|s| vec![s.as_ref()]).unwrap_or_default()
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
            if ff.inert(line) {
                continue;
            }
            if probe_line(t)
                && let Some(f) = ff.enclosing(line, |f| f.sig_line > line)
            {
                probe_tag_line(sel, path, rev, f)?;
                continue;
            }
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            if let Some(t) = ff.enclosing(line, |f| f.hit_tag().is_some()).and_then(fns::FnItem::hit_tag) {
                sel.tags.insert(t.to_owned());
            } else if let Some(f) = ff.enclosing(line, |_| true) {
                helpers.insert(f.lines, f.clone());
            } else if let Some(i) = ff.item(line) {
                items.insert((i.to_owned(), ff.items_at(line).into_iter().map(str::to_owned).collect::<Vec<_>>(), ff.in_trait_impl(line)));
            } else {
                outside = true;
            }
        }
    }
    for f in helpers.values() {
        if sel.added(path, rev, ff.in_trait_impl(f.sig_line), &fn_names(f))? {
            continue;
        }
        // a method only other crates call (a trait impl handed to rsf-ai, rsf-deploy…) runs where its self type is built
        sel.reach(path, rev, &format!("fn {}", f.ident), |g| {
            let t = g.reach(f, path);
            match &f.owner {
                Some(o) if t.is_empty() => owner_reach(g, o, path),
                _ => t,
            }
        })?;
    }
    for (i, chain, in_trait) in &items {
        if sel.added(path, rev, *in_trait, &outermost(chain))? {
            continue;
        }
        // a field whose name is too common to resolve (`first`) moves what its struct reaches
        sel.reach(path, rev, i, |g| chain.iter().map(|c| g.up(c, path)).find(|t| !t.is_empty()).unwrap_or_default())?;
    }
    if outside {
        let tags: Vec<String> = ff.hit_tags().map(str::to_owned).collect();
        if tags.is_empty() {
            // a use line, impl header or attribute moves only the file's own fns and items
            for f in ff.fns.iter().filter(|f| !ff.inert(f.sig_line)) {
                if sel.added(path, rev, ff.in_trait_impl(f.sig_line), &fn_names(f))? {
                    continue;
                }
                sel.reach(path, rev, &format!("outside fns, so fn {}", f.ident), |g| match &f.owner {
                    Some(o) => g.reach(f, path).into_iter().chain(owner_reach(g, o, path)).collect(),
                    None => g.reach(f, path),
                })?;
            }
            for (i, (a, _)) in &ff.items {
                let chain = ff.items_at(*a);
                if sel.added(path, rev, ff.in_trait_impl(*a), &outermost(&chain))? {
                    continue;
                }
                sel.reach(path, rev, &format!("outside fns, so {i}"), |g| {
                    chain.iter().map(|c| g.up(c, path)).find(|t| !t.is_empty()).unwrap_or_default()
                })?;
            }
            if ff.fns.is_empty() && ff.items.is_empty() {
                sel.all(format!("{path}: an item outside fns changed, no fns or items in the file"));
            }
        } else if sel.strict {
            sel.all(format!("{path}: a line outside fns changed (--strict)"));
        } else {
            sel.why.push(format!("{path}: an item outside fns changed → its {} tags", tags.len()));
            sel.tags.extend(tags);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    fn sel_of(src: &str) -> Result<super::Sel, String> {
        let p = std::env::temp_dir().join(format!("porttags-use-{}.rs", std::process::id()));
        std::fs::write(&p, src).map_err(|e| e.to_string())?;
        let mut s = super::Sel::default();
        let r = super::map_hunks(&mut s, &p.to_string_lossy(), None, &vec![(1, 1)], false);
        _ = std::fs::remove_file(&p);
        r.map(|()| s)
    }

    #[test]
    fn a_changed_use_line_selects_the_files_tags_or_all() -> Result<(), String> {
        let s = sel_of("use a::b;\n\n/// port: A.B\n#[crate::probe::hit]\nfn ab() {}\n")?;
        assert!(s.all.is_empty() && s.tags.contains("A.B"), "a use line maps to its file's tags");
        assert!(!sel_of("use a::b;\n")?.all.is_empty(), "no fn or item in the file: everything");
        Ok(())
    }

    #[test]
    fn strict_selects_by_tag_only_inside_port_fn_bodies() -> Result<(), String> {
        let src = "const N: u32 = 1;\n/// port: A.B\n#[crate::probe::hit]\nfn ab() {\n    x();\n}\nfn helper() {\n    y();\n}\n";
        let p = std::env::temp_dir().join(format!("porttags-strict-{}.rs", std::process::id()));
        std::fs::write(&p, src).map_err(|e| e.to_string())?;
        let at = |line: usize| {
            let mut s = super::Sel { strict: true, ..super::Sel::default() };
            super::map_hunks(&mut s, &p.to_string_lossy(), None, &vec![(line, line)], false).map(|()| s)
        };
        let (body, helper, konst) = (at(5), at(8), at(1));
        _ = std::fs::remove_file(&p);
        let body = body?;
        assert!(body.all.is_empty() && body.tags.contains("A.B"), "a port fn's body: its tag");
        assert!(!helper?.all.is_empty(), "a non-port fn: everything, no name graph");
        assert!(!konst?.all.is_empty(), "a const outside fns: everything");
        Ok(())
    }

    #[test]
    fn a_hit_tag_line_moves_bytes_only_for_port_fns_or_probed_tags() {
        let probes = Some("[[probe]]\nf = \"A.B\"\nwithin = \"V.Fixed\"\n");
        assert!(!super::tag_line_moves(false, probes, "P.Remove"), "#[hit] only: coverage, trace, invoker");
        assert!(super::tag_line_moves(true, probes, "P.Remove"), "#[port]: probe records carry the tag");
        assert!(super::tag_line_moves(false, probes, "V.Fixed"), "a `within` tag");
        assert!(super::tag_line_moves(false, None, "P.Remove"), "no probe config: assume it");
        assert!(super::probe_line("#[crate::probe::hit]") && super::probe_line("/// port: A.B") && !super::probe_line("#[hit(tag = \"x\", vector = y)]"));
    }

    #[test]
    fn a_vector_known_txt_selects_nothing_other_vector_data_everything() -> Result<(), String> {
        let classify = |path: &str| -> Result<super::Sel, String> {
            let mut s = super::Sel::default();
            super::classify(&mut s, &[], path, None, &vec![(1, 1)], true).map(|()| s)
        };
        let known = classify("data/vectors/server/passive-gather/known.txt")?;
        assert!(known.all.is_empty() && known.tags.is_empty() && known.entries.is_empty(), "known.txt: bench-only");
        assert!(classify("data/vectors/server/known.txt")?.all.is_empty(), "the shared known.txt too");
        assert!(!classify("data/vectors/server/passive-gather/HeldEntity.Save.jsonl")?.all.is_empty(), "a vector file: everything");
        assert!(!classify("data/vectors/server/known.txt.bak")?.all.is_empty(), "only known.txt itself");
        Ok(())
    }
}
