//! `regress run --canary <spec|default>`: each entry replayed twice, normally and with
//! `+rsf.canary <spec>` (rsf_server::determinism), compared. Changed numbers = the entry depends
//! on archetype/resource ids, entity index order or net-id values (ORDER-DEPENDENT, a fail);
//! equal numbers but other bytes or draws = latent (a pass with a note). Each names the first
//! `ours.jsonl` record and the first draw (site, caller, system) where the two runs part.

use std::path::Path;
use std::time::Instant;

use super::entry;
use super::outcome::{Outcome, summary};
use super::run::{Line, Status, line, replay_in};
use crate::randdiff;

/// Throwaway archetypes and resources ahead of the real ones, and 512 freed entity indices.
pub const DEFAULT: &str = "archetypes=48,resources=8,entities=512";

pub(super) fn one(name: &str, spec: &str) -> Line {
    let t = Instant::now();
    let fail = |status, text: String| line(status, name, &text);
    let e = match entry::load(name) {
        Ok(e) => e,
        Err(err) => return fail(Status::Error, err),
    };
    if let Err(err) = entry::verify(name, &e) {
        return fail(Status::Missing, format!("{err} (re-pin from {})", e.source));
    }
    let stack = "+rsf.randstack 8";
    let canary = format!("{stack} +rsf.canary {spec}");
    let runs = replay_in(name, &e, "", stack).and_then(|a| Ok((a, replay_in(name, &e, "-canary", &canary)?)));
    let ((base, dir_a), (can, dir_b)) = match runs {
        Ok(r) => r,
        Err(err) => return fail(Status::Error, err),
    };
    let moved = changes(&base, &can);
    let mut notes = Vec::new();
    if !spec.contains("uidbase")
        && let Some(d) = first_line_diff(&dir_a.join("ours.jsonl"), &dir_b.join("ours.jsonl"))
    {
        notes.push(d);
    }
    if let Some(d) = draw_parting(&dir_a, &dir_b) {
        notes.push(d);
    }
    let secs = t.elapsed().as_secs_f64();
    let detail = if notes.is_empty() { String::new() } else { format!(" — {}", notes.join("; ")) };
    if !moved.is_empty() {
        let more = if moved.len() > 4 { format!(" (+{} more)", moved.len() - 4) } else { String::new() };
        let shown = moved.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
        return line(Status::Fail, name, &format!("ORDER-DEPENDENT: {shown}{more}{detail} [{secs:.1}s] {}", dir_a.display()));
    }
    let latent = if notes.is_empty() { String::new() } else { format!(" — latent{detail}") };
    line(Status::Pass, name, &format!("{} unchanged under canary{latent} [{secs:.1}s] {}", summary(&base), dir_a.display()))
}

fn changes(a: &Outcome, b: &Outcome) -> Vec<String> {
    let mut out = Vec::new();
    let nums = [
        ("actions", a.actions, b.actions),
        ("differ", a.differ, b.differ),
        ("unmapped", a.unmapped, b.unmapped),
        ("kicked", a.kicked, b.kicked),
        ("probes≠", a.unequal_probes, b.unequal_probes),
        ("state≠", a.state_diffs.unwrap_or(0), b.state_diffs.unwrap_or(0)),
    ];
    out.extend(nums.iter().filter(|(_, x, y)| x != y).map(|(k, x, y)| format!("{k} {x}→{y}")));
    out.extend(b.causes.iter().filter(|c| !a.causes.contains(c)).map(|c| format!("+cause {c}")));
    out.extend(a.causes.iter().filter(|c| !b.causes.contains(c)).map(|c| format!("-cause {c}")));
    out
}

/// The first record two captures differ in: its index, time and message type.
fn first_line_diff(a: &Path, b: &Path) -> Option<String> {
    let (ta, tb) = (std::fs::read_to_string(a).ok()?, std::fs::read_to_string(b).ok()?);
    let (la, lb): (Vec<&str>, Vec<&str>) = (ta.lines().collect(), tb.lines().collect());
    let i = (0..la.len().max(lb.len())).find(|&i| la.get(i) != lb.get(i))?;
    let what = |l: Option<&&str>| {
        let v: serde_json::Value = l.and_then(|l| serde_json::from_str(l).ok()).unwrap_or_default();
        format!("{} {} {}", v["t"].as_f64().map_or("-".into(), |t| format!("{t:.3}")), v["dir"].as_str().unwrap_or("-"), v["type"].as_str().unwrap_or("(ends)"))
    };
    Some(format!("ours.jsonl parts at record {i} ({} vs canary {})", what(la.get(i)), what(lb.get(i))))
}

fn draw_parting(a: &Path, b: &Path) -> Option<String> {
    let (la, lb) = (randdiff::load(&a.join("randlog.jsonl")).ok()?, randdiff::load(&b.join("randlog.jsonl")).ok()?);
    let d = randdiff::ab::diff(&la, &lb);
    let p = d.first.as_ref()?;
    let r = p.a.as_ref().or(p.b.as_ref())?;
    Some(format!("draws part at #{} ({:?}): {} at {}", p.index, p.kind, r.site, r.place()))
}
