//! A det run judged against its vanilla run: per stream (draws, spawns) the first divergent frame,
//! the end saves' differences, and the exact prefix. Writes the run dir's report.json (regress
//! reads `totals`, `state`, `causes` and `det`) and report.txt.

use std::path::Path;

use capdiff::names::Names;
use serde_json::{Value, json};

use super::{OURS_END, Spec, WORLD};
use crate::spawndiff::first::{First, boot as boot_progress, firsts};

/// Ours' frame = vanilla's + 1 (boot is ours' frame 0).
const OFFSET: i64 = 1;

pub fn write(store: &Path, out: &Path, spec: &Spec) -> Result<(), String> {
    let pool = Names::load(&format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH)).unwrap_or_default();
    let mut text = String::new();
    let mut found = Vec::new();
    let (draws, draws_text, draws_gap) = draws(store, out, spec)?;
    text += &draws_text;
    found.extend(draws);
    found.extend(firsts(&store.join("det-spawns.jsonl"), &out.join("det-spawns.jsonl"), OFFSET, 0.01, &pool)?);
    let (boot_takes, boot_div) = boot_progress(&store.join("det-spawns.jsonl"), &out.join("det-spawns.jsonl"), OFFSET)?;
    let sends = super::sends::first(store, out)?;
    let (excused_text, threaded_excused) = (sends.excused_text(), sends.threaded_sends());
    found.extend(sends.first);
    found.sort_by_key(|f| f.frame);
    let state = crate::statediff::strict(&store.join("det-end.sav"), &out.join(OURS_END), &store.join(WORLD), &pool)?;
    text += &state.text(20);
    let boot: Value = std::fs::read_to_string(out.join(super::boot::REPORT)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let boot_sim: u64 = boot["sim"].as_object().map_or(0, |m| m.values().filter_map(Value::as_u64).sum());
    if boot_sim > 0 {
        text = format!("BOOT: {boot_sim} boot draws unpinned (gen sim): {}\n{text}", boot["sim"]);
    }
    let first = found.first();
    // a boot divergence (frame -1) leaves no exact frame
    let prefix = first.map_or(prefix_none(spec), |f| f.frame.max(0));
    let starts = super::starts::diff(store, out)?;
    let exact = first.is_none() && state.totals.differences == 0 && boot_sim == 0 && starts.as_ref().is_none_or(super::starts::same);
    let mut head = format!("det: {}, prefix {prefix} of {} frames\n", if exact { "EXACT" } else { "parts" }, spec.frames + 1);
    if let Some(s) = &starts {
        head += &super::starts::line(s);
    }
    if let Some(id) = boot_div {
        head += &format!("  boot: {boot_takes} takes match, first divergence id {id}\n");
    }
    for f in &found {
        head += &format!("  first {} at frame {}: {}\n", f.stream, f.frame, f.what);
    }
    head += &excused_text;
    let end = (store.join("det-end.sav"), out.join(OURS_END), store.join(WORLD));
    // ungated: a scoping failure must not fail the run's verdict
    let subject = super::subject::judge(store, out, OFFSET, prefix_none(spec), &pool, (&end.0, &end.1, &end.2)).unwrap_or_else(|e| json!({ "error": e }));
    if let Some(p) = subject["prefix"].as_i64() {
        let shadow = if subject["stream_shadow"] == true { " (stream shadow: ours' Random state already differs there)" } else { "" };
        head += &format!("  subject ({} ids, not gated): prefix {p}{shadow}, {} state differences\n", subject["ids"], subject["state_diffs"]);
    }
    if let Some(k) = draws_gap["top"].as_str() {
        head += &format!("  draws lag: net {} (vanilla − ours), top {k} {}\n", draws_gap["net"], draws_gap["top_gap"]);
    }
    let report = json!({
        "totals": { "actions": 0, "differ": 0, "unmapped": 0, "kicked": 0 },
        "state": { "totals": { "differences": state.totals.differences } },
        "causes": first.map(cause).into_iter().collect::<Vec<_>>(),
        "det": {
            "frames": spec.frames + 1,
            "prefix": prefix,
            "join_excused": sends.excused,
            "threaded_excused": threaded_excused,
            "exact": exact,
            "boot_sim": boot_sim,
            "boot_sim_sites": boot["sim"],
            "boot_takes": boot_takes,
            "boot_div_id": boot_div,
            "first": first.map(|f| json!({ "stream": f.stream, "frame": f.frame, "what": f.what, "context": f.context })),
            "streams": found.iter().map(|f| json!({ "stream": f.stream, "frame": f.frame, "what": f.what })).collect::<Vec<_>>(),
            "state_groups": state.groups.iter().take(20).map(|g| json!([g.prefab, g.path, g.count])).collect::<Vec<_>>(),
            "subject": subject,
            "draws_gap": draws_gap,
            "starts": starts,
        },
    });
    let put = |f: &str, s: String| std::fs::write(out.join(f), s).map_err(|e| format!("{}: {e}", out.join(f).display()));
    put("report.json", serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?)?;
    put("report.txt", head.clone() + &text)?;
    print!("{head}");
    Ok(())
}

/// The prefix of a run with no divergence: every frame.
fn prefix_none(spec: &Spec) -> i64 {
    i64::from(spec.frames) + 1
}

/// Vanilla's census (keyed by det-invokes.txt beside it) against ours' randlog.
fn draws(store: &Path, out: &Path, spec: &Spec) -> Result<(Vec<First>, String, Value), String> {
    let ours = crate::randdiff::load(&out.join("randlog.jsonl"))?;
    let (text, json, _) = crate::randdiff::det::diff(&store.join("det-rand.jsonl"), &ours, OFFSET, i64::from(spec.frames))?;
    let gap = draws_gap(&json["keys"]);
    let first = json["first"]["frame"].as_i64().map(|frame| First {
        stream: "draws",
        frame,
        what: text.lines().next().unwrap_or_default().to_owned(),
        context: text.lines().skip(1).take(5).map(str::to_owned).collect(),
    });
    Ok((first.into_iter().collect(), text, gap))
}

/// randdiff's per-key totals (`[key, vanilla, ours]`, largest gap first) as the lag: the top key,
/// its gap and the net gap over every key, so a board shows it shrinking.
fn draws_gap(keys: &Value) -> Value {
    let rows: Vec<(&str, i64, i64)> = keys.as_array().into_iter().flatten().filter_map(|k| Some((k[0].as_str()?, k[1].as_i64()?, k[2].as_i64()?))).collect();
    let net: i64 = rows.iter().map(|r| r.1 - r.2).sum();
    let top = rows.first().filter(|r| r.1 != r.2);
    json!({ "top": top.map(|r| r.0), "top_gap": top.map(|r| r.1 - r.2), "net": net })
}

/// The first divergence as a regress cause: its stream and text with numbers masked (net ids,
/// frames and counts move between runs without being a new cause).
fn cause(f: &First) -> Value {
    let masked: String = f.what.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect();
    json!({ "kind": "det", "target": f.stream, "reason": masked })
}
