//! A checkpoint entry's replay against its parent's over the same span (`regress compare`): the
//! re-sync check of docs/net/REPLAY.md § Checkpoints. Actions pair by userid, label and vanilla's
//! tap time; one differs "only here" when the other side has it equal, differently or not at all.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Seconds after the checkpoint counted as its re-sync head.
pub const HEAD: f64 = 1.0;
/// Tap-clock slack pairing one action across the two replays.
const PAIR_TOL: f64 = 0.002;

#[derive(Debug, Default)]
pub struct SpanDiff {
    pub span: (f64, f64),
    pub whole: (usize, usize),
    pub part: (usize, usize),
    /// Differing in the part only (or differently), and how many of those fall in its [`HEAD`].
    pub part_only: usize,
    pub part_only_head: usize,
    /// Differing in the whole only, inside the part's span.
    pub whole_only: usize,
    /// Up to 8 part-only actions: `+t user label missing/extra`.
    pub examples: Vec<String>,
}

struct Act {
    t: f64,
    user: u64,
    label: String,
    diff: Option<String>,
}

fn acts(r: &Value) -> Vec<Act> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for c in list(&r["connections"]) {
        let base = c["start"].as_f64().unwrap_or(0.0) + c["report"]["window"][0].as_f64().unwrap_or(0.0);
        let user = c["userid"].as_u64().unwrap_or(0);
        for a in list(&c["report"]["actions"]) {
            let empty = |k: &str| a[k].as_array().is_none_or(Vec::is_empty);
            let differs = a["unmapped"].is_null() && !(empty("missing") && empty("extra"));
            let diff = differs.then(|| format!("missing {} extra {}", a["missing"], a["extra"]));
            let t = base + a["vanilla_t"].as_f64().unwrap_or(f64::NAN);
            out.push(Act { t, user, label: a["label"].as_str().unwrap_or("?").to_owned(), diff });
        }
    }
    out
}

/// The part replay's window (unix, tap clock).
pub fn window(r: &Value) -> (f64, f64) {
    let w = &r["window"];
    (w["start"].as_f64().unwrap_or(0.0), w["end"].as_f64().unwrap_or(f64::INFINITY))
}

pub fn compare(whole: &Value, part: &Value) -> SpanDiff {
    let span = window(part);
    let inside = |a: &Act| a.t >= span.0 && a.t < span.1;
    let (w, p): (Vec<Act>, Vec<Act>) = (acts(whole).into_iter().filter(inside).collect(), acts(part).into_iter().filter(inside).collect());
    let mut by: HashMap<(u64, &str), Vec<&Act>> = HashMap::new();
    for a in &w {
        by.entry((a.user, a.label.as_str())).or_default().push(a);
    }
    let count = |v: &[Act]| (v.len(), v.iter().filter(|a| a.diff.is_some()).count());
    let mut d = SpanDiff { span, whole: count(&w), part: count(&p), ..SpanDiff::default() };
    let (mut used, mut alike) = (HashSet::new(), HashSet::new());
    for a in &p {
        let twin = by.get(&(a.user, a.label.as_str())).and_then(|v| {
            v.iter().filter(|x| (x.t - a.t).abs() <= PAIR_TOL && !used.contains(&(x.t.to_bits(), x.user))).min_by(|x, y| (x.t - a.t).abs().total_cmp(&(y.t - a.t).abs()))
        });
        if let Some(x) = twin {
            used.insert((x.t.to_bits(), x.user));
        }
        let same = twin.is_some_and(|x| x.diff == a.diff);
        if let Some(x) = twin.filter(|_| same) {
            alike.insert((x.t.to_bits(), x.user));
        }
        if a.diff.is_some() && !same {
            d.part_only += 1;
            d.part_only_head += usize::from(a.t < span.0 + HEAD);
            if d.examples.len() < 8 {
                d.examples.push(format!("+{:.2}s {} {} {}", a.t - span.0, a.user, a.label, a.diff.as_deref().unwrap_or("")));
            }
        }
    }
    d.whole_only = w.iter().filter(|x| x.diff.is_some() && !alike.contains(&(x.t.to_bits(), x.user))).count();
    d
}

pub fn render(d: &SpanDiff) -> String {
    let mut s = format!(
        "span {:.1}s: part {}/{} differ, whole {}/{} differ over it; part-only {} ({} in the first {HEAD} s), whole-only {}",
        d.span.1 - d.span.0,
        d.part.1,
        d.part.0,
        d.whole.1,
        d.whole.0,
        d.part_only,
        d.part_only_head,
        d.whole_only
    );
    for e in &d.examples {
        s.push_str(&format!("\n  part-only {}", e.chars().take(220).collect::<String>()));
    }
    s
}

/// The newest run dir under `store` with a report.json: `last-<pid>*` or tools/retry.sh's `retry`.
pub fn newest_run(store: &Path) -> Option<PathBuf> {
    let rd = std::fs::read_dir(store).ok()?;
    let run = |n: &str| n.starts_with("last-") || n == "retry";
    rd.filter_map(Result::ok)
        .filter(|d| run(&d.file_name().to_string_lossy()) && d.path().join("report.json").is_file())
        .max_by_key(|d| d.path().join("report.json").metadata().and_then(|m| m.modified()).ok())
        .map(|d| d.path())
}

pub fn load(p: &Path) -> Result<Value, String> {
    let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))
}
