//! Divergences grouped by cause (docs/net/PROBES.md § Triage): an action's cause is the fn of its
//! first differing probe call (`probe <fn>`), else its first differing message kind (`message
//! <kind>`, `causes::key`). Per cause: count, example actions (earliest first), the `/// port:`
//! locations of the fn (ledger), and an offline repro: this replay's command cut short.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use serde::Serialize;

use crate::align::{LifeReport, WINDOW};
use crate::causes;
use crate::probe_report::detail;
use crate::probes::Unequal;

/// The ledger the code locations come from (`task ledger -- 26139947`).
pub const LEDGER: &str = "out/ledger/26139947.json";
const EXAMPLES: usize = 3;

#[derive(Debug, Clone, Serialize)]
pub struct Example {
    pub conn: u64,
    pub n: usize,
    pub label: String,
    pub vanilla_t: f64,
    pub what: String,
}

#[derive(Debug, Serialize)]
pub struct Cause {
    pub cause: String,
    /// The probe fn, for a `probe` cause.
    #[serde(rename = "fn")]
    pub f: Option<String>,
    pub count: usize,
    pub examples: Vec<Example>,
    #[serde(rename = "where")]
    pub at: Vec<String>,
    /// The repro's `--until`: seconds of replay up to the earliest example.
    pub until: f64,
    pub repro: String,
    /// A `state:` cause's example (it has no action).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

pub const STATE: &str = "state:";

/// The world-state diff's groups as causes `state:<prefab>.<field path>`; their repro is the
/// whole window (`until`), whose end the saves were taken at.
pub fn state(groups: &[crate::statediff::Group], until: f64, repro: &dyn Fn(f64) -> String) -> Vec<Cause> {
    groups
        .iter()
        .map(|g| Cause {
            cause: format!("{STATE}{}.{}", g.prefab, g.path),
            f: None,
            count: g.count,
            examples: Vec::new(),
            at: Vec::new(),
            until,
            repro: repro(until),
            detail: Some(crate::statediff::example(g)),
        })
        .collect()
}

pub struct Row<'a> {
    pub conn: u64,
    pub report: &'a LifeReport,
    pub prefabs: &'a HashMap<u64, String>,
}

/// `origin`: the window's (vanilla unix seconds); `repro(until)`: the command replaying that
/// many seconds of it. Most frequent first.
pub fn group(
    rows: &[Row],
    first: &HashMap<(u64, usize), Unequal>,
    at: &HashMap<String, Vec<String>>,
    origin: f64,
    repro: &dyn Fn(f64) -> String,
) -> Vec<Cause> {
    type Occurrences = Vec<(f64, Example)>;
    let mut by: BTreeMap<(String, Option<String>), Occurrences> = BTreeMap::new();
    for r in rows {
        for a in r.report.actions.iter().filter(|a| a.differs()) {
            let (cause, f, what) = match first.get(&(r.conn, a.n)) {
                Some(u) if u.kind == crate::probes::UNSEEN => (format!("{} ({})", u.kind, u.f), Some(u.f.clone()), format!("{} — {}", u.f, detail(u))),
                Some(u) => (format!("probe {}", u.f), Some(u.f.clone()), format!("{} — {}", u.f, detail(u))),
                None => {
                    let what = format!("missing [{}] extra [{}]", head(&a.missing), head(&a.extra));
                    (format!("message {}", causes::key(a, r.prefabs).kind), None, what)
                }
            };
            let ex = Example { conn: r.conn, n: a.n, label: a.label.clone(), vanilla_t: a.vanilla_t, what };
            by.entry((cause, f)).or_default().push((r.report.origins.0 + a.vanilla_t, ex));
        }
    }
    let mut out: Vec<Cause> = by
        .into_iter()
        .map(|((cause, f), mut exs)| {
            exs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let at = f.as_ref().and_then(|f| at.get(f)).cloned().unwrap_or_default();
            let (count, until) = (exs.len(), until(exs[0].0, origin));
            let examples = exs.into_iter().take(EXAMPLES).map(|e| e.1).collect();
            Cause { cause, count, at, until, repro: repro(until), f, examples, detail: None }
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.cause.cmp(&b.cause)));
    out
}

fn head(keys: &[String]) -> String {
    let mut s = keys.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if keys.len() > 3 {
        _ = write!(s, ", … {} more", keys.len() - 3);
    }
    s
}

/// The `== triage` lines of report.txt.
pub fn text(causes: &[Cause]) -> String {
    let mut s = format!("\n== triage: {} causes\n", causes.len());
    let is_state = |c: &&Cause| c.cause.starts_with(STATE);
    let actions = causes.iter().filter(|c| !is_state(c)).take(20);
    for c in actions.chain(causes.iter().filter(is_state).take(10)) {
        let at = if c.at.is_empty() { String::new() } else { format!(" @ {}", c.at.join(", ")) };
        _ = writeln!(s, "  {}× {}{at}", c.count, c.cause);
        if let Some(e) = c.examples.first() {
            _ = writeln!(s, "      e.g. conn {} #{} {} at {:.3}s: {}", e.conn, e.n, e.label, e.vanilla_t, e.what);
        } else if let Some(d) = &c.detail {
            _ = writeln!(s, "      {d}");
        }
        _ = writeln!(s, "      repro: {}", c.repro);
    }
    s
}

/// This replay's own command line ending `secs` after the window's origin, writing to `out`.
pub fn command(secs: f64, out: &Path) -> String {
    let mut args: Vec<String> = std::env::args().collect();
    set(&mut args, "--until", format!("{secs:.1}"));
    set(&mut args, "--out", out.display().to_string());
    let cwd = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_else(|_| ".".into());
    format!("(cd {} && {})", quote(&cwd), args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" "))
}

/// `t` (vanilla unix seconds) as `--until` from `origin`: its action's window plus a margin.
pub fn until(t: f64, origin: f64) -> f64 {
    (t - origin + WINDOW + 0.5).max(1.0)
}

fn set(args: &mut Vec<String>, flag: &str, v: String) {
    match args.iter().position(|a| a == flag) {
        Some(i) if i + 1 < args.len() => args[i + 1] = v,
        _ => args.extend([flag.to_owned(), v]),
    }
}

fn quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_./:=+,-@".contains(c)) {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn flags_are_replaced_or_appended_and_args_quoted() {
        let mut a = vec!["replay".to_owned(), "--until".into(), "9".into()];
        super::set(&mut a, "--until", "3.5".into());
        super::set(&mut a, "--out", "o".into());
        assert_eq!(a, ["replay", "--until", "3.5", "--out", "o"]);
        assert_eq!(super::quote("+moderatorid 1 +x"), "'+moderatorid 1 +x'");
        assert_eq!(super::quote("out/a.jsonl"), "out/a.jsonl");
        assert_eq!(super::quote("it's"), r"'it'\''s'");
    }
}
