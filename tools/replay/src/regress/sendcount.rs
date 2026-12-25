//! The send-count ratchet: an entry's [`Row`]s (`sendcounts.rs`) against `data/replay-sendcount-known.toml`,
//! grouped by prefab + message + the side sending more, each with its worst ratio, owner and reason.
//! A row outside a group, or > [`WORSE`]× its group's `worst`, fails the entry; a full run lists the
//! groups no entry trips any more (delete them). docs/net/replay/REGRESS.md § Send counts.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use serde::Deserialize;

use super::outcome::Outcome;
use crate::sendcounts::Row;

pub const KNOWN: &str = "data/replay-sendcount-known.toml";
pub const WORSE: f64 = 1.5;

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    row: Vec<Known>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Known {
    prefab: String,
    message: String,
    more: String,
    worst: f64,
    owner: String,
    #[serde(rename = "reason")]
    _reason: String,
}

/// A group's worst ratio and owner.
type Groups = BTreeMap<String, (f64, String)>;

pub fn group(r: &Row) -> String {
    format!("{} {} ({} more)", r.prefab, r.message, r.more())
}

/// Parsed once per process.
fn known() -> Result<&'static Groups, String> {
    static K: OnceLock<Result<Groups, String>> = OnceLock::new();
    K.get_or_init(|| {
        let s = std::fs::read_to_string(KNOWN).map_err(|e| format!("{KNOWN}: {e}"))?;
        let f: File = toml::from_str(&s).map_err(|e| format!("{KNOWN}: {e}"))?;
        Ok(f.row.into_iter().map(|k| (format!("{} {} ({} more)", k.prefab, k.message, k.more), (k.worst, k.owner))).collect())
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// A fresh replay's outcome with its run dir's rows at the gate's threshold.
pub fn with_rows((mut o, run): (Outcome, PathBuf)) -> Result<(Outcome, PathBuf), String> {
    use crate::paired::unmeasurable;
    use crate::sendcounts::{MIN, Measured, RATIO, default_names};
    o.sendcounts = match unmeasurable(&run) {
        Some(why) => Measured::Skipped(why),
        None => Measured::Rows(crate::sendcounts::rows(&run, RATIO, MIN, default_names()).map_err(|e| format!("sendcounts: {e}"))?),
    };
    Ok((o, run))
}

/// The entry's rows that are new or past [`WORSE`]× their group, one per group (its worst row);
/// an unreadable [`KNOWN`] is one such line.
pub fn judge(rows: &[Row]) -> Vec<String> {
    known().map_or_else(|e| vec![format!("sendcount: {e}")], |k| judge_with(k, rows))
}

/// ` — sendcounts skipped: <why>` for a run with nothing to count, else empty.
pub fn note(m: &crate::sendcounts::Measured) -> String {
    match m {
        crate::sendcounts::Measured::Skipped(why) => format!(" — sendcounts skipped: {why}"),
        _ => String::new(),
    }
}

fn judge_with(known: &Groups, rows: &[Row]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    // rows come largest ratio first, so a group's first row is its worst
    for r in rows {
        let g = group(r);
        if !seen.insert(g.clone()) {
            continue;
        }
        let what = format!("{g} {}→{} vanilla {} ours {} ×{:.1}", r.vanilla_id, r.ours_id, r.vanilla, r.ours, r.ratio());
        match known.get(&g) {
            None => out.push(format!("sendcount new: {what}")),
            Some((w, owner)) if r.ratio() > w * WORSE => out.push(format!("sendcount worse: {what} > {WORSE}×{w:.1} ({owner})")),
            Some(_) => {}
        }
    }
    out
}

/// After a clean run of every entry (`full`): prints the known groups none of them tripped, to delete from [`KNOWN`].
pub fn print_unseen<'a>(full: bool, seen: impl Iterator<Item = &'a String>) {
    if !full {
        return;
    }
    let seen: BTreeSet<&String> = seen.collect();
    let gone: Vec<&String> = known().map(|k| k.keys().filter(|g| !seen.contains(g)).collect()).unwrap_or_default();
    if !gone.is_empty() {
        println!("sendcounts: {} known group(s) no entry trips any more; delete them from {KNOWN}:", gone.len());
        gone.iter().for_each(|g| println!("  {g}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(prefab: &str, vanilla: usize, ours: usize) -> Row {
        Row { vanilla_id: 1, ours_id: 2, prefab: prefab.into(), message: "EntityPosition".into(), vanilla, ours }
    }

    #[test]
    fn new_groups_and_worse_ratios_fail_known_ones_pass() {
        let known = Groups::from([("boar EntityPosition (ours more)".to_owned(), (30.0, "livestock".to_owned()))]);
        assert!(judge_with(&known, &[row("boar", 10, 300), row("boar", 10, 200)]).is_empty());
        let w = judge_with(&known, &[row("boar", 10, 460), row("boar", 300, 10), row("stag", 0, 60)]);
        assert_eq!(w.len(), 3, "{w:?}");
        assert!(w[0].starts_with("sendcount worse: boar EntityPosition (ours more)"), "{w:?}");
        assert!(w[1].starts_with("sendcount new: boar EntityPosition (vanilla more)"), "{w:?}");
        assert!(w[2].starts_with("sendcount new: stag EntityPosition (ours more)"), "{w:?}");
    }

    #[test]
    fn a_run_without_idmap_is_skipped_with_a_note_not_an_error() -> Result<(), String> {
        let entry = std::env::temp_dir().join(format!("rsf-sendcount-{}", std::process::id()));
        let run = entry.join("last-x-1");
        std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
        for f in [entry.join("tap.jsonl"), run.join("ours.jsonl"), run.join("report.json")] {
            std::fs::write(f, "").map_err(|e| e.to_string())?;
        }
        let o = with_rows((Outcome::default(), run));
        _ = std::fs::remove_dir_all(&entry);
        let (o, _) = o?;
        assert_eq!(o.sendcounts, crate::sendcounts::Measured::Skipped("no idmap.json".into()));
        assert!(o.sendcounts.rows().is_empty());
        assert_eq!(note(&o.sendcounts), " — sendcounts skipped: no idmap.json");
        Ok(())
    }
}
