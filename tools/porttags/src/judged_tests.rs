//! Guards on `judged.rs`: judge files gain no write site and the rest of the replay no reference into them
//! unreviewed. A new entry here needs the argument of research/speed/gate-throughput.md § Judge modules: it
//! writes no hashed run-dir file (tools/wave-hashes.sh `sums`), and it runs in the regress parent, after the
//! child's last hashed write, or only in another subcommand (`tools/judge-trace.sh` re-checks a full regress).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use syn::visit::{self, Visit};

use crate::judged::{JUDGED_DATA, judges};

const SRC: &str = "tools/replay/src/";
const REGRESS_JUDGES: &[&str] = &["cache", "kicks", "lease", "outcome", "prune", "rmguard", "run", "sendcount", "slot"];
/// `regress/mod.rs`'s own items (its other names are flags.rs re-exports).
const REGRESS_MOD: &[&str] = &["main", "keep_flag"];

/// Every write, rename or delete call in judge files' non-test code: what it touches.
const WRITES: &[(&str, usize, &str)] = &[
    ("randdiff/mod.rs", 2, "`randdiff --json <path>`"),
    ("regress/cache.rs", 5, "out/regress/<e>/cache/ (entries' outcome cache)"),
    ("regress/kicks.rs", 3, "out/regress/<e>/vanilla.log"),
    ("regress/lease.rs", 1, "<run dir>/.lease"),
    ("regress/rmguard.rs", 2, "removes a pruned run dir or its log"),
    ("regress/run.rs", 4, "makes the empty run dir before the child, its sibling .log, the entry's coverage.json copy"),
    ("regress/slot.rs", 1, "the filtered-replay slot lock"),
    ("statediff/rejudge.rs", 1, "`statediff --report`: rewrites a report.json"),
    ("statediff/roundtrip.rs", 3, "`statediff --roundtrip`: out/statediff/roundtrip/"),
    ("statediff/watch/mod.rs", 1, "`replay watch --json <path>`"),
];
const WRITE_CALLS: &[&str] = &["::write(", "File::create(", "OpenOptions::new(", "::rename(", "::copy(", "hard_link(", "create_dir", "remove_file(", "remove_dir"];

/// References from the rest of the replay into judge code, and when they run.
const PARENT: &str = "regress parent process: the replay is its child";
const REPORT: &str = "child, after its last hashed write";
const SUBCOMMAND: &str = "another subcommand, never a regress child";
const NAME: &str = "a file-name const of statediff/mod.rs (not a judge)";
const REFS: &[(&str, &[&str], &str)] = &[
    ("decode/watch.rs", &["statediff::tree"], SUBCOMMAND),
    ("det/judge.rs", &["randdiff::det", "randdiff::load", "statediff::strict"], REPORT),
    ("det/mod.rs", &["statediff::OURS_END"], NAME),
    ("det/subject.rs", &["randdiff::load", "statediff::strict_scoped"], REPORT),
    ("end_save.rs", &["statediff::OURS_END"], NAME),
    ("firstdiv.rs", &["randdiff::Rec", "randdiff::ab", "randdiff::det", "randdiff::load", "randdiff::vanilla", "statediff::watch"], SUBCOMMAND),
    ("firstdiv_wire.rs", &["randdiff::load"], SUBCOMMAND),
    ("main.rs", &["randdiff::main", "statediff::main"], SUBCOMMAND),
    ("main.rs", &["regress::main"], PARENT),
    ("multi.rs", &["report::text"], REPORT),
    ("multi.rs", &["statediff::IDMAP"], NAME),
    ("multi.rs", &["statediff::section"], REPORT),
    ("regress/canary.rs", &["outcome::Outcome", "outcome::summary", "randdiff::ab", "randdiff::load", "run::Line", "run::Status", "run::line", "run::replay_in"], PARENT),
    (
        "regress/checkpoint.rs",
        &["kicks::VANILLA_LOG", "outcome::baseline", "outcome::summary", "randdiff::load", "randdiff::vanilla", "run::replay_in"],
        PARENT,
    ),
    ("regress/det.rs", &["cache::get", "cache::key", "outcome::baseline", "outcome::summary", "run::replay"], PARENT),
    (
        "regress/pin.rs",
        &["kicks::VANILLA_LOG", "outcome::baseline", "outcome::from_report", "outcome::summary", "run::replay", "statediff::VANILLA_END"],
        PARENT,
    ),
    ("regress/spawn.rs", &["statediff::VANILLA_END"], NAME),
    ("run.rs", &["report::census", "report::census_text", "report::text"], SUBCOMMAND),
    ("triage.rs", &["statediff::Group", "statediff::example"], REPORT),
];

pub(crate) fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `(path under SRC, non-test source)` of every replay file; test files and `#[cfg(test)]` tails dropped.
fn replay_files() -> Vec<(String, String)> {
    let (root, mut files) = (root(), Vec::new());
    rs_files(&root.join(SRC), &mut files);
    let mut out: Vec<_> = files
        .iter()
        .filter_map(|f| {
            let rel = f.strip_prefix(&root).ok()?.to_string_lossy().into_owned();
            if crate::select::is_test(&rel) {
                return None;
            }
            let src = std::fs::read_to_string(f).ok()?;
            Some((rel.strip_prefix(SRC)?.to_owned(), live(&src)))
        })
        .collect();
    out.sort();
    out
}

/// `src` without the lines of its `#[cfg(test)]` items (inline modules included, at any depth); code after one stays.
/// Unparseable `src` comes back whole: test code counted as live fails loudly, hidden live code wouldn't.
pub(crate) fn live(src: &str) -> String {
    let Ok(file) = syn::parse_file(src) else { return src.to_owned() };
    let mut drop = Vec::new();
    test_items(&file.items, &mut drop);
    src.lines()
        .enumerate()
        .filter(|(i, _)| !drop.iter().any(|(a, b)| (*a..=*b).contains(&(i + 1))))
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n")
}

/// 1-based line spans of the `#[cfg(test)]` items in `items` and their inline modules.
fn test_items(items: &[syn::Item], out: &mut Vec<(usize, usize)>) {
    use syn::spanned::Spanned;
    for item in items {
        let attrs: &[syn::Attribute] = match item {
            syn::Item::Const(i) => &i.attrs,
            syn::Item::Enum(i) => &i.attrs,
            syn::Item::Fn(i) => &i.attrs,
            syn::Item::Impl(i) => &i.attrs,
            syn::Item::Macro(i) => &i.attrs,
            syn::Item::Mod(i) => &i.attrs,
            syn::Item::Static(i) => &i.attrs,
            syn::Item::Struct(i) => &i.attrs,
            syn::Item::Trait(i) => &i.attrs,
            syn::Item::Type(i) => &i.attrs,
            syn::Item::Use(i) => &i.attrs,
            _ => &[],
        };
        let test = attrs.iter().any(|a| a.path().is_ident("cfg") && a.meta.require_list().is_ok_and(|l| l.tokens.to_string() == "test"));
        if test {
            out.push((item.span().start().line, item.span().end().line));
        } else if let syn::Item::Mod(syn::ItemMod { content: Some((_, inner)), .. }) = item {
            test_items(inner, out);
        }
    }
}

#[test]
fn live_drops_only_test_items() {
    let src = "fn a() {}\n#[cfg(test)]\nmod t;\n#[cfg(test)]\nmod tests {\n    fn t1() { let _ = \"}\"; }\n}\nfn after_tests() {}\n\
               mod m {\n    #[cfg(test)]\n    fn nested_test() {}\n    fn nested_live() {}\n}\n#[cfg(test)]\nfn lone_test() {}\nfn last() {}";
    let l = live(src);
    for keep in ["fn a()", "fn after_tests()", "mod m {", "fn nested_live()", "fn last()"] {
        assert!(l.contains(keep), "{keep} dropped:\n{l}");
    }
    for gone in ["mod t;", "mod tests", "t1", "nested_test", "lone_test", "cfg(test)"] {
        assert!(!l.contains(gone), "{gone} kept:\n{l}");
    }
    assert_eq!(live("fn broken( {"), "fn broken( {", "unparseable source stays whole");
}

#[test]
fn judges_write_nothing_new() {
    let mut seen = BTreeMap::new();
    for (rel, src) in replay_files().iter().filter(|(r, _)| judges(&format!("{SRC}{r}"))) {
        let code = code(src);
        let n: usize = WRITE_CALLS.iter().map(|c| code.matches(c).count()).sum();
        if n > 0 {
            seen.insert(rel.clone(), n);
        }
    }
    let want: BTreeMap<String, usize> = WRITES.iter().map(|(f, n, _)| ((*f).to_owned(), *n)).collect();
    assert_eq!(seen, want, "a judge's write sites changed: one that can write a hashed run-dir file leaves judged::JUDGES, else update WRITES");
}

/// `module::item` paths naming judge code, as written in `file` (under SRC).
struct Refs<'a> {
    file: &'a str,
    out: BTreeSet<String>,
}

impl Refs<'_> {
    fn add(&mut self, segs: &[String]) {
        let s: Vec<&str> = segs.iter().map(String::as_str).filter(|s| *s != "self").collect();
        let (s, rooted) = match s.split_first() {
            Some((&"crate", rest)) => (rest, true),
            _ => (&s[..], false),
        };
        let in_regress = self.file.starts_with("regress/");
        let hit = match s {
            [m @ ("statediff" | "randdiff"), i, ..] => Some(format!("{m}::{i}")),
            ["regress", i] if REGRESS_MOD.contains(i) => Some(format!("regress::{i}")),
            ["super", i] if in_regress && REGRESS_MOD.contains(i) => Some(format!("regress::{i}")),
            ["regress", m, i, ..] if REGRESS_JUDGES.contains(m) => Some(format!("{m}::{i}")),
            ["super", m, i, ..] if in_regress && REGRESS_JUDGES.contains(m) => Some(format!("{m}::{i}")),
            [m, i, ..] if in_regress && !rooted && REGRESS_JUDGES.contains(m) => Some(format!("{m}::{i}")),
            ["report", i, ..] if rooted || !self.file.contains('/') => Some(format!("report::{i}")),
            _ => None,
        };
        self.out.extend(hit);
    }

    fn use_tree(&mut self, prefix: &mut Vec<String>, t: &syn::UseTree) {
        match t {
            syn::UseTree::Path(p) => {
                prefix.push(p.ident.to_string());
                self.use_tree(prefix, &p.tree);
                prefix.pop();
            }
            syn::UseTree::Name(n) => self.leaf(prefix, n.ident.to_string()),
            syn::UseTree::Rename(r) => self.leaf(prefix, r.ident.to_string()),
            syn::UseTree::Glob(_) => self.leaf(prefix, "*".to_owned()),
            syn::UseTree::Group(g) => g.items.iter().for_each(|i| self.use_tree(prefix, i)),
        }
    }

    fn leaf(&mut self, prefix: &[String], name: String) {
        let mut segs = prefix.to_vec();
        segs.push(name);
        self.add(&segs);
    }
}

impl<'ast> Visit<'ast> for Refs<'_> {
    fn visit_path(&mut self, p: &'ast syn::Path) {
        self.add(&p.segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>());
        visit::visit_path(self, p);
    }

    fn visit_item_use(&mut self, u: &'ast syn::ItemUse) {
        self.use_tree(&mut Vec::new(), &u.tree);
    }

    /// Macro bodies stay unparsed: their `a::b::c` runs, from the printed tokens.
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        let text: String = m.tokens.to_string().split_whitespace().collect();
        for run in text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':')) {
            let segs: Vec<String> = run.split("::").filter(|s| !s.is_empty()).map(str::to_owned).collect();
            if segs.len() > 1 {
                self.add(&segs);
            }
        }
        visit::visit_macro(self, m);
    }
}

#[test]
fn judges_reached_only_where_listed() -> Result<(), String> {
    let mut got = BTreeSet::new();
    for (rel, src) in replay_files().iter().filter(|(r, _)| !judges(&format!("{SRC}{r}"))) {
        let file = syn::parse_file(src).map_err(|e| format!("{rel}: {e}"))?;
        let mut v = Refs { file: rel, out: BTreeSet::new() };
        v.visit_file(&file);
        got.extend(v.out.into_iter().map(|r| format!("{rel}: {r}")));
    }
    let want: BTreeSet<String> = REFS.iter().flat_map(|(f, rs, _)| rs.iter().map(move |r| format!("{f}: {r}"))).collect();
    let new: Vec<_> = got.difference(&want).collect();
    let gone: Vec<_> = want.difference(&got).collect();
    assert!(new.is_empty() && gone.is_empty(), "judge references changed (list each in REFS with when it runs):\nnew {new:#?}\ngone {gone:#?}");
    Ok(())
}

/// The replay child's whole input from the regress parent: no judge item in them but a file-name const.
const CHILD_INPUT: &[&str] = &["regress/child.rs", "regress/entry.rs", "regress/flags.rs", "regress/rundir.rs", "regress/spawn.rs"];
/// What `run.rs` hands the child (whitespace dropped), each once: `one`'s entry as loaded, under its own name.
const CHILD_CALLS: &[&str] = &[
    "lete=matchentry::load(name){Ok(e)=>e,",
    "replay_in(name,&e,\"\",\"\")",
    "letlast=spawn::last(name,tag);",
    "letmutcmd=spawn::command(name,e,tag,server,log)?;",
    "Entry{expect,..e.clone()}",
];
/// Bindings that would shadow what CHILD_CALLS pass.
const CHILD_SHADOWS: &[&str] = &["lete=", "letmute=", "letname=", "lettag=", "letserver=", "letmutcmd="];
/// A command of its own, or process state a child inherits: none in the regress parent's judges.
const CHILD_STATE: &[&str] = &["Command::", "CommandExt", "set_current_dir", "set_var(", "remove_var(", ".arg(", ".args(", ".env(", ".envs(", ".stdin(", "umask"];

fn code(src: &str) -> String {
    src.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<String>().split_whitespace().collect()
}

#[test]
fn driver_hands_child_only_its_entry() -> Result<(), String> {
    let files = replay_files();
    let mut bad = Vec::new();
    for (rel, src) in files.iter().filter(|(r, _)| r.starts_with("regress/") && judges(&format!("{SRC}{r}"))) {
        let c = code(src);
        bad.extend(CHILD_STATE.iter().filter(|s| c.contains(*s)).map(|s| format!("{rel}: {s}")));
    }
    let run = files.iter().find(|(r, _)| r == "regress/run.rs").map(|(_, s)| code(s)).ok_or("no regress/run.rs")?;
    bad.extend(CHILD_CALLS.iter().filter(|s| run.matches(*s).count() != 1).map(|s| format!("regress/run.rs: not exactly once: {s}")));
    bad.extend(CHILD_SHADOWS.iter().filter(|s| run.matches(*s).count() > 1).map(|s| format!("regress/run.rs: rebinds {s}")));
    bad.extend(REFS.iter().filter(|(f, _, when)| CHILD_INPUT.contains(f) && *when != NAME).map(|(f, rs, _)| format!("{f}: child input naming {rs:?}")));
    let src = files.iter().find(|(r, _)| r == "regress/mod.rs").map(|(_, s)| s).ok_or("no regress/mod.rs")?;
    for item in syn::parse_file(src).map_err(|e| e.to_string())?.items {
        let ok = match &item {
            syn::Item::Mod(_) => true,
            syn::Item::Fn(f) => REGRESS_MOD.contains(&f.sig.ident.to_string().as_str()),
            syn::Item::Use(u) => ["std::process::ExitCode", "flags::{flag, parse_flags}"].contains(&quote_tree(&u.tree).as_str()),
            _ => false,
        };
        if !ok {
            bad.push(format!("regress/mod.rs: an item other than mods, {REGRESS_MOD:?} and the flags.rs re-export"));
        }
    }
    assert!(bad.is_empty(), "the regress parent could change the child's input (judged.rs JUDGES; spawn.rs builds it):\n{}", bad.join("\n"));
    Ok(())
}

/// A use tree as `a::b::{c, d}`.
fn quote_tree(t: &syn::UseTree) -> String {
    match t {
        syn::UseTree::Path(p) => format!("{}::{}", p.ident, quote_tree(&p.tree)),
        syn::UseTree::Name(n) => n.ident.to_string(),
        syn::UseTree::Rename(r) => format!("{} as {}", r.ident, r.rename),
        syn::UseTree::Glob(_) => "*".to_owned(),
        syn::UseTree::Group(g) => format!("{{{}}}", g.items.iter().map(quote_tree).collect::<Vec<_>>().join(", ")),
    }
}

#[test]
fn judged_data_read_only_by_judges() -> Result<(), String> {
    let root = root();
    let mut files = Vec::new();
    for dir in crate::deps::replay_closure()? {
        rs_files(&root.join(dir).join("src"), &mut files);
    }
    let mut hits = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&root).unwrap_or(&f).to_string_lossy().into_owned();
        if crate::select::is_test(&rel) || judges(&rel) {
            continue;
        }
        let src = live(&std::fs::read_to_string(&f).unwrap_or_default());
        for (i, l) in src.lines().enumerate() {
            let code = l.split("//").next().unwrap_or("");
            let names = |d: &&&str| Path::new(**d).file_name().and_then(|n| n.to_str()).is_some_and(|n| code.contains(n));
            if let Some(d) = JUDGED_DATA.iter().find(names) {
                hits.push(format!("{rel}:{}: names {d}", i + 1));
            }
        }
    }
    assert!(hits.is_empty(), "drop these from judged::JUDGED_DATA, or show the namer runs only in a judge:\n{}", hits.join("\n"));
    Ok(())
}

#[test]
fn judge_paths_and_refs_parse() -> Result<(), String> {
    use crate::judged::why;
    assert!(why("tools/replay/src/statediff/ids.rs").is_some() && why("tools/replay/src/regress/cache.rs").is_some());
    assert!(why("tools/replay/src/statediff/mod.rs").is_none() && why("tools/replay/src/regress/spawn.rs").is_none());
    assert!(why("tools/replay/src/regress/run.rs").is_some() && why("tools/replay/src/regress/mod.rs").is_some());
    assert!(why("data/replay-sendcount-known.toml").is_some() && why("tools/replay/src/statediff/allow.toml").is_none());
    let src = "use super::{cache, outcome::{self, Outcome}};\n#[cfg(test)]\nmod tests;\nfn f() { cache::key(); println!(\"{}\", crate::statediff::IDMAP); }\n#[cfg(test)]\nmod t { fn g() { slot::take(); } }\n";
    let mut v = Refs { file: "regress/x.rs", out: BTreeSet::new() };
    v.visit_file(&syn::parse_file(&live(src)).map_err(|e| e.to_string())?);
    assert_eq!(v.out.into_iter().collect::<Vec<_>>(), ["cache::key", "outcome::Outcome", "statediff::IDMAP"]);
    Ok(())
}
