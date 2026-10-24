//! The inputs diff: every constant the captured draw read (named by its variant's layout) next
//! to what the oracle reconstructs for it (`values::fill`) and what rsf-game fed the same scene
//! (`rsf-game --dump-passes` inputs.json, keyed by the same global names).

use std::collections::BTreeMap;
use std::fmt::Write as _;

pub struct Row {
    pub name: String,
    pub captured: [f32; 4],
    pub oracle: Option<[f32; 4]>,
    pub ours: Option<[f32; 4]>,
}

/// Over the captured field's own components (`captured` is NaN beyond its width).
fn max_abs(v: [f32; 4], captured: [f32; 4]) -> f32 {
    (0..4)
        .filter(|&i| !captured[i].is_nan())
        .map(|i| (v[i] - captured[i]).abs())
        .fold(0.0, f32::max)
}

fn fmt4(v: [f32; 4], width_of: [f32; 4]) -> String {
    (0..4)
        .filter(|&i| !width_of[i].is_nan())
        .map(|i| format!("{:.4}", v[i]))
        .collect::<Vec<_>>()
        .join(" ")
}

/// rsf-game's inputs.json (empty when absent).
pub fn load_ours(path: Option<&std::path::Path>) -> BTreeMap<String, [f32; 4]> {
    path.and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn rows(
    captured: &[(String, [f32; 4])],
    oracle: &BTreeMap<String, [f32; 4]>,
    ours: &BTreeMap<String, [f32; 4]>,
) -> Vec<Row> {
    let mut seen = std::collections::BTreeSet::new();
    captured
        .iter()
        .filter(|(n, _)| seen.insert(n.clone()))
        .map(|(n, v)| {
            let base = n.trim_end_matches("[0]");
            Row {
                name: n.clone(),
                captured: *v,
                oracle: oracle.get(base).copied(),
                ours: ours.get(base).copied(),
            }
        })
        .collect()
}

pub fn markdown(rows: &[Row], ours: &BTreeMap<String, [f32; 4]>) -> String {
    let mut md = String::from(
        "| constant | captured | oracle reconstruction | max abs | rsf-game | max abs |\n|---|---|---|---|---|---|\n",
    );
    for r in rows {
        let col = |v: Option<[f32; 4]>| match v {
            Some(v) => (
                fmt4(v, r.captured),
                format!("{:.4}", max_abs(v, r.captured)),
            ),
            None => ("-".into(), "-".into()),
        };
        let (o, od) = col(r.oracle);
        let (g, gd) = col(r.ours);
        let _ = writeln!(
            md,
            "| {} | {} | {o} | {od} | {g} | {gd} |",
            r.name,
            fmt4(r.captured, r.captured)
        );
    }
    let unread: Vec<&String> = ours
        .keys()
        .filter(|k| {
            !rows
                .iter()
                .any(|r| r.name.trim_end_matches("[0]") == k.as_str())
        })
        .collect();
    if !unread.is_empty() {
        let names: Vec<&str> = unread.iter().map(|s| s.as_str()).collect();
        let _ = writeln!(
            md,
            "\nrsf-game inputs this draw does not read: {}",
            names.join(", ")
        );
    }
    md
}
