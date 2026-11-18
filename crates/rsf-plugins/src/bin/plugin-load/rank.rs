//! One plugin's load outcome from the host's report, and the ranked summary across plugins.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Default)]
pub struct Run {
    plugins: Vec<PluginState>,
    #[serde(rename = "loaderErrors")]
    loader_errors: BTreeMap<String, String>,
    problems: Vec<String>,
    hits: Vec<String>,
    #[serde(skip)]
    crash: Option<String>,
}

#[derive(Deserialize)]
struct PluginState {
    name: String,
    loaded: bool,
}

impl Run {
    pub fn parse(line: &str) -> Result<Run, String> {
        serde_json::from_str(line).map_err(|e| format!("bad report: {e}"))
    }

    pub fn crashed(why: String) -> Run {
        Run { crash: Some(why), ..Run::default() }
    }
}

#[derive(Serialize)]
pub struct Outcome {
    pub name: String,
    /// ok | degraded (loaded, a hook threw) | compile | failed (not loaded) | crash
    pub status: &'static str,
    pub compile_errors: Vec<String>,
    /// Stand-in members whose NotImplemented aborted a hook or the load.
    pub blockers: Vec<String>,
    /// Other exceptions Oxide logged for this plugin (first line each).
    pub errors: Vec<String>,
    /// Stand-in members hit beyond Oxide's own boot (thrown, caught or not).
    pub hits: Vec<String>,
    /// Each error with its logged stack (`at` frames, framework frames dropped).
    pub stacks: Vec<String>,
}

impl Outcome {
    pub fn of(name: &str, run: &Run, baseline: &Run) -> Outcome {
        let state = run.plugins.iter().find(|p| p.name == name);
        let compile_errors: Vec<String> = run
            .loader_errors
            .iter()
            .filter(|(k, _)| k.as_str() == name)
            .flat_map(|(_, v)| v.lines().filter(|l| l.contains(": error ")).map(compile_message))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut blockers = BTreeSet::new();
        let mut errors = BTreeSet::new();
        let mut stacks = BTreeSet::new();
        // Staged partners' compile errors are theirs (loader_errors); a missing hard dep still
        // shows in this plugin's own entry.
        let other_compile = |p: &str| p.split_once("] Error while compiling ").is_some_and(|(_, r)| !r.starts_with(&format!("{name}:")));
        for p in run.problems.iter().filter(|p| p.contains("[Error]") && !other_compile(p)) {
            match p.split_once("rsf stand-in: ") {
                Some((_, rest)) => _ = blockers.insert(rest.split([')', '\n', '\r']).next().unwrap_or(rest).trim().to_owned()),
                None => _ = errors.insert(first_line(p)),
            }
            stacks.insert(with_stack(p, name));
        }
        let base: BTreeSet<&String> = baseline.hits.iter().collect();
        let hits = run.hits.iter().filter(|h| !base.contains(h)).cloned().collect();
        let status = if run.crash.is_some() {
            "crash"
        } else if !compile_errors.is_empty() || run.loader_errors.contains_key(name) && state.is_none() {
            "compile"
        } else if !state.is_some_and(|s| s.loaded) {
            "failed"
        } else if !blockers.is_empty() || !errors.is_empty() {
            "degraded"
        } else {
            "ok"
        };
        if let Some(c) = &run.crash {
            errors.insert(c.clone());
        }
        let (blockers, errors) = (blockers.into_iter().collect(), errors.into_iter().collect());
        let stacks = stacks.into_iter().collect();
        Outcome { name: name.to_owned(), status, compile_errors, blockers, errors, hits, stacks }
    }

    pub fn loaded(&self) -> bool {
        matches!(self.status, "ok" | "degraded")
    }

    pub fn summary(&self) -> String {
        self.compile_errors.first().or(self.blockers.first()).or(self.errors.first()).cloned().unwrap_or_default()
    }
}

/// `File.cs(1,2): error CS0117: msg` → `CS0117: msg`.
fn compile_message(line: &str) -> String {
    line.split_once(": error ").map_or(line, |(_, m)| m).trim().to_owned()
}

/// Drops the `HH:mm [Error] ` prefix and anything after the first line.
fn first_line(p: &str) -> String {
    let l = p.lines().next().unwrap_or(p);
    l.split_once("[Error] ").map_or(l, |(_, m)| m).trim().to_owned()
}

/// The first line, then up to 8 of the logged `at` frames: plugin `name`'s own and any outside
/// Oxide and the BCL (all-framework stacks: their first 4), one per line; `(no stack)` when the
/// log carried none (a logged message, not an exception).
fn with_stack(p: &str, name: &str) -> String {
    const FRAMEWORK: [&str; 5] = ["at Oxide.", "at System.", "at RsfHost.", "at Microsoft.", "at (wrapper"];
    let own = format!("at Oxide.Plugins.{name}");
    let all: Vec<&str> = p.lines().skip(1).map(str::trim).filter(|l| l.starts_with("at ")).collect();
    let mut frames: Vec<&str> = all.iter().copied().filter(|l| l.starts_with(&own) || !FRAMEWORK.iter().any(|f| l.starts_with(f))).take(8).collect();
    if frames.is_empty() {
        frames = all.into_iter().take(4).collect();
    }
    let stack = if frames.is_empty() { "(no stack)".to_owned() } else { frames.join("\n") };
    format!("{}\n{stack}", first_line(p))
}

/// Plugin name → top-50 rank, from `<plugins>/../../top50.tsv` when present.
pub fn order(plugins: &Path) -> BTreeMap<String, usize> {
    let tsv = plugins.parent().and_then(Path::parent).map(|p| p.join("top50.tsv"));
    let text = tsv.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.nth(1)?.to_owned(), f.next().map(|_| ())?))
        })
        .enumerate()
        .map(|(i, (n, ()))| (n, i + 1))
        .collect()
}

/// (key, plugins) sorted by plugin count, then key.
fn ranked<'a>(runs: &'a [Outcome], keys: impl Fn(&'a Outcome) -> &'a [String]) -> Vec<(&'a str, Vec<&'a str>)> {
    let mut m: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for r in runs {
        for k in keys(r) {
            m.entry(k).or_default().push(&r.name);
        }
    }
    let mut v: Vec<_> = m.into_iter().collect();
    v.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    v
}

pub fn write(runs: &[Outcome], order: &BTreeMap<String, usize>) -> (String, String) {
    let blockers = ranked(runs, |r| &r.blockers);
    let compile = ranked(runs, |r| &r.compile_errors);
    let hits = ranked(runs, |r| &r.hits);
    let json = serde_json::json!({
        "loaded": runs.iter().filter(|r| r.loaded()).count(),
        "total": runs.len(),
        "plugins": runs,
        "blockers": blockers,
        "compile_errors": compile,
    });
    let mut md = String::from("# Plugin load against the stand-in (`task modscan:load`)\n\n");
    let count = |s: &str| runs.iter().filter(|r| r.status == s).count();
    md += &format!(
        "{} / {} load (ok {}, degraded {}); compile {}, failed {}, crash {}.\n\n",
        runs.iter().filter(|r| r.loaded()).count(),
        runs.len(),
        count("ok"),
        count("degraded"),
        count("compile"),
        count("failed"),
        count("crash"),
    );
    md += "## Plugins\n\n| rank | plugin | status | first problem |\n|---|---|---|---|\n";
    let mut sorted: Vec<&Outcome> = runs.iter().collect();
    sorted.sort_by_key(|r| (order.get(&r.name).copied().unwrap_or(usize::MAX), r.name.clone()));
    for r in sorted {
        let rank = order.get(&r.name).map_or("-".into(), |n| n.to_string());
        md += &format!("| {rank} | {} | {} | {} |\n", r.name, r.status, r.summary().replace('|', "\\|"));
    }
    md += "\n## Degraded and failed: logged stacks\n";
    for r in runs.iter().filter(|r| matches!(r.status, "degraded" | "failed")) {
        md += &format!("\n### {} ({})\n", r.name, r.status);
        if r.stacks.is_empty() {
            md += "\nNo error logged.\n";
        }
        for s in &r.stacks {
            md += &format!("\n```\n{s}\n```\n");
        }
    }
    for (title, list) in [("Blocking stand-in members", &blockers), ("Compile errors", &compile), ("Stand-in members hit", &hits)] {
        md += &format!("\n## {title}\n\n| plugins | member / error | which |\n|---|---|---|\n");
        for (k, ps) in list.iter().take(60) {
            md += &format!("| {} | `{}` | {} |\n", ps.len(), k.replace('|', "\\|"), ps.join(", "));
        }
    }
    (serde_json::to_string_pretty(&json).unwrap_or_default(), md)
}
