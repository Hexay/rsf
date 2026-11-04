//! `out/botfarm/<run>/report.md` + `summary.json` from the run's `s<n>/scenario.json` files.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::coverage::{self, Coverage, Stats, Totals};
use crate::findings::{self, Candidate, RankedCause};
use crate::scenario::Record;
use crate::surface::{CONSOLE, MESSAGE, RPC, Surface};
use crate::throughput;

pub fn records(run_dir: &Path) -> Vec<Record> {
    let mut out: Vec<Record> = std::fs::read_dir(run_dir)
        .map(|d| {
            d.filter_map(Result::ok)
                .filter_map(|e| Record::load(&e.path().join("scenario.json")))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|r| r.n);
    out
}

fn section(s: &str) -> &'static str {
    match s {
        RPC => RPC,
        CONSOLE => CONSOLE,
        _ => MESSAGE,
    }
}

fn run_stats(records: &[Record]) -> Stats {
    let mut out = Stats::new();
    for r in records {
        for (s, k, st) in &r.stats {
            out.entry((section(s), k.clone())).or_default().add(st);
        }
    }
    out
}

fn row(name: &str, t: &Totals) -> String {
    let pct = |n: u64| {
        if t.entries == 0 {
            0.0
        } else {
            100.0 * n as f64 / t.entries as f64
        }
    };
    format!(
        "| {name} | {} | {} ({:.1}%) | {} ({:.1}%) | {} ({:.1}%) |\n",
        t.entries,
        t.exercised,
        pct(t.exercised),
        t.accepted,
        pct(t.accepted),
        t.verified,
        pct(t.verified)
    )
}

fn scenarios_md(md: &mut String, records: &[Record]) {
    md.push_str("## Scenarios\n\n| # | scenario | seed | status | secs | conns | actions | differ | new entries | kept |\n|---|---|---|---|---|---|---|---|---|---|\n");
    for r in records {
        let secs = r
            .window
            .map_or(String::from("-"), |w| format!("{:.0}", w.1 - w.0));
        let (conns, acts, diff) = r.replay.as_ref().map_or((0, 0, 0), |x| {
            (
                x.connections.len(),
                x.connections.iter().map(|c| c.actions).sum(),
                x.connections.iter().map(|c| c.differ).sum::<usize>(),
            )
        });
        _ = writeln!(
            md,
            "| [s{0}](s{0}/) | {1} | {2} | {3} | {secs} | {conns} | {acts} | {diff} | {4} | {5} |",
            r.n,
            r.scenario,
            r.seed,
            r.status,
            r.new_keys.len(),
            if r.kept { "yes" } else { "no" }
        );
    }
}

fn coverage_md(md: &mut String, surface: &Surface, run: &Stats, cumulative: &Coverage) {
    let (rt, rs, rg) = coverage::totals(surface, |k| run.get(k));
    let (ct, cs, _) = coverage::totals(surface, |k| cumulative.get(k));
    md.push_str("\n## Coverage\n\nSurface entries exercised (vanilla handled a call), accepted (no guard/handler reject) and verified (a replayed call, accepted or rejected, got equal responses from ours).\n\n");
    md.push_str("| | entries | exercised | accepted | verified equal |\n|---|---|---|---|---|\n");
    md.push_str(&row("**this run**", &rt));
    for (s, t) in &rs {
        md.push_str(&row(&format!("this run: {s}"), t));
    }
    md.push_str(&row(
        &format!("**all runs** ({} scenarios)", cumulative.scenarios),
        &ct,
    ));
    for (s, t) in &cs {
        md.push_str(&row(&format!("all runs: {s}"), t));
    }
    md.push_str("\n### Per entity type (this run, types with an exercised entry)\n\n| type | entries | exercised | accepted | verified equal |\n|---|---|---|---|---|\n");
    for (g, t) in rg.iter().filter(|(_, t)| t.exercised > 0) {
        md.push_str(&row(g, t));
    }
    let off: Vec<_> = run.iter().filter(|(k, _)| k.1.starts_with('?')).collect();
    if !off.is_empty() {
        md.push_str("\nOff-surface calls (unknown RPC id for the target, unknown command): ");
        let list: Vec<String> = off
            .iter()
            .map(|(k, s)| format!("`{}` ×{}", k.1, s.exercised))
            .collect();
        md.push_str(&list.join(", "));
        md.push('\n');
    }
}

fn causes_md(md: &mut String, ranked: &[RankedCause]) {
    md.push_str("\n## Divergences by cause\n\nRanked by score = count × novelty, novelty = 1 / (1 + earlier runs with the cause).\n\n");
    if ranked.is_empty() {
        md.push_str("None.\n");
        return;
    }
    md.push_str("| # | score | count | action, first differing key | target | our first validate reason | novelty | scenarios | example |\n|---|---|---|---|---|---|---|---|---|\n");
    for (i, c) in ranked.iter().enumerate().take(MAX_CAUSES) {
        let ex = c.example.as_ref().map_or(String::from("-"), |(n, e)| {
            format!(
                "[s{n} conn {} #{} `{}` @{:.1}s](s{n}/replay/report.txt)",
                e.conn, e.n, e.label, e.vanilla_t
            )
        });
        let scen: Vec<String> = c.scenarios.iter().map(|n| format!("s{n}")).collect();
        _ = writeln!(
            md,
            "| {} | {:.1} | {} | `{}` | {} | `{}` | {:.2} | {} | {ex} |",
            i + 1,
            c.score,
            c.count,
            c.kind,
            c.target,
            c.reason,
            c.novelty,
            scen.join(" ")
        );
    }
    if ranked.len() > MAX_CAUSES {
        _ = writeln!(md, "\n{} more in summary.json.", ranked.len() - MAX_CAUSES);
    }
}

/// Cause rows in report.md; summary.json has them all.
const MAX_CAUSES: usize = 40;

fn candidates_md(md: &mut String, cands: &[Candidate]) {
    md.push_str("\n## Regression candidates\n\nSessions replayed fully equal from scenarios that added coverage (captures kept).\n\n");
    if cands.is_empty() {
        md.push_str("None.\n");
        return;
    }
    md.push_str("| scenario | conn | userid | actions | new entries | capture |\n|---|---|---|---|---|---|\n");
    for c in cands {
        _ = writeln!(
            md,
            "| s{0} | {1} | {2} | {3} | {4} | [s{0}/tap.jsonl](s{0}/tap.jsonl) + window.sav, marks start-{0}..end-{0} |",
            c.scenario, c.conn, c.userid, c.actions, c.new_keys
        );
    }
}

/// Writes both files; returns report.md's path.
pub fn write(run_dir: &Path, root: &Path, surface: &Surface) -> Result<PathBuf, String> {
    let records = records(run_dir);
    let run = run_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let history_path = root.join("causes.json");
    let mut history = findings::load_history(&history_path);
    let ranked = findings::rank(&records, &mut history, &run);
    _ = std::fs::write(
        &history_path,
        serde_json::to_string_pretty(&history).unwrap_or_default(),
    );
    let cands = findings::candidates(&records);
    let cumulative = Coverage::load(&root.join("coverage.json"))?;
    let stats = run_stats(&records);
    let mut by_status: BTreeMap<&str, usize> = BTreeMap::new();
    for r in &records {
        *by_status.entry(r.status.as_str()).or_default() += 1;
    }
    let mut md = format!(
        "# Botfarm run {run}\n\nBuild {} · {} scenarios {:?}\n\n",
        surface.build,
        records.len(),
        by_status
    );
    scenarios_md(&mut md, &records);
    throughput::md(&mut md, &records);
    crate::segments::md(&mut md, &records);
    coverage_md(&mut md, surface, &stats, &cumulative);
    causes_md(&mut md, &ranked);
    candidates_md(&mut md, &cands);
    let failed: Vec<&Record> = records.iter().filter(|r| r.status != "ok").collect();
    if !failed.is_empty() {
        md.push_str("\n## Failed scenarios (recorded, not replayed)\n\n");
        for r in failed {
            _ = writeln!(
                md,
                "- s{}: {} — bots {}; {}",
                r.n,
                r.status,
                r.bots,
                r.error.as_deref().unwrap_or("-")
            );
        }
    }
    let thrown: Vec<&Record> = records.iter().filter(|r| !r.vanilla_exceptions.is_empty()).collect();
    if !thrown.is_empty() {
        md.push_str("\n## Vanilla exceptions (server.log during the window, RCON's own left out)\n\n");
        for r in &thrown {
            _ = writeln!(md, "- [s{0}](s{0}/vanilla.log) ({1}): {2}", r.n, r.scenario, r.vanilla_exceptions.join("; "));
        }
    }
    let (rt, rs, rg) = coverage::totals(surface, |k| stats.get(k));
    let (ct, cs, _) = coverage::totals(surface, |k| cumulative.get(k));
    let new: Vec<&String> = records.iter().flat_map(|r| &r.new_keys).collect();
    let summary = json!({
        "run": run, "build": surface.build, "scenarios": records.len(), "by_status": by_status,
        "coverage": { "run": { "all": rt, "by_section": rs, "by_type": rg.iter().filter(|(_, t)| t.exercised > 0).collect::<BTreeMap<_, _>>() },
                      "cumulative": { "all": ct, "by_section": cs, "scenarios": cumulative.scenarios },
                      "new_entries": new },
        "throughput": throughput::of(&records),
        "causes": ranked, "regression_candidates": cands,
        "replay_binary": crate::archive::RunInfo::load(run_dir).map(|r| r.replay),
    });
    let s = serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?;
    std::fs::write(run_dir.join("summary.json"), s).map_err(|e| e.to_string())?;
    let path = run_dir.join("report.md");
    std::fs::write(&path, md).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}
