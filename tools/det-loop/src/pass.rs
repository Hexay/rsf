//! One pass over a master (docs/net/replay/DET-LOOP.md): regress the det entries with its archived
//! binary, write the board, diagnose each non-exact scenario, run the queued vanilla re-runs and
//! re-diagnose, stepdiff the earliest ready findings, then write the queue.

use std::collections::BTreeMap;
use std::path::Path;

use crate::board::{self, Row};
use crate::cmd::{self, s};
use crate::diagnose::{Ctx, diagnose};
use crate::entries::{self, Entry};
use crate::layout;
use crate::queue::{self, Finding, Status};
use crate::rerun::Rerun;

pub struct Opts {
    pub only: Vec<String>,
    /// Vanilla re-runs per pass (minutes each, vanilla lock).
    pub reruns: usize,
    /// stepdiff runs per pass (an rsf-server fn rebuilds that crate traced: tens of minutes).
    pub stepdiffs: usize,
    pub build: String,
    pub dirty: bool,
}

fn master(o: &Opts) -> Result<Ctx, String> {
    let sha = cmd::read("git", &["rev-parse", "HEAD"])?;
    if !o.dirty && !cmd::read("git", &["status", "--porcelain", "-uno"])?.is_empty() {
        return Err("the checkout has local changes: the board is per master sha (--dirty to run anyway)".into());
    }
    let (replay, physx) = (layout::replay(&sha), layout::replay_physx(&sha));
    for b in [&replay, &physx] {
        if !b.is_file() {
            return Err(format!("{} missing: tools/replay-at.sh {sha} first (it archives both)", b.display()));
        }
    }
    Ok(Ctx { sha, replay: replay.display().to_string(), physx: physx.display().to_string() })
}

/// Past this many entries the regress takes the gate lock; at or under it, the one filtered slot at -j 1
/// (FIX-AGENT-BRIEF § Iterating).
const FILTERED_MAX: usize = 10;

/// The entries' rows from this binary's regress runs. `--fresh`: the wave already cached these
/// verdicts, and a cached verdict has no run dir (no report.json `det` first or boot).
fn board_rows(cx: &Ctx, es: &[Entry]) -> Result<Vec<Row>, String> {
    let log = Path::new("out/det/loop").join(&cx.sha).join("regress.log");
    let mut args = vec![s("regress"), s("run")];
    args.extend(es.iter().map(|e| e.name.clone()));
    args.push(s("--fresh"));
    let n = es.len().to_string();
    let (prog, args, env) = if es.len() > FILTERED_MAX {
        let mut wrapped = vec![s("gate"), cx.replay.clone()];
        wrapped.extend(args);
        wrapped.extend([s("-j"), s("4")]);
        (s("tools/locked.sh"), wrapped, vec![(s("LOCK_ENTRIES"), n)])
    } else {
        let mut wrapped = vec![s("-n"), s("10"), cx.replay.clone()];
        wrapped.extend(args);
        wrapped.extend([s("-j"), s("1")]);
        (s("nice"), wrapped, Vec::new())
    };
    let rc = cmd::run(&prog, &args, &env, &log)?;
    if rc > 1 {
        return Err(format!("regress run rc={rc}: {}", cmd::tail(&log, 5)));
    }
    let mut rows = Vec::new();
    for e in es {
        // MISSING/CHANGED (a re-pin in progress) or ERROR leaves no run: skip it, not the pass
        let dir = match cmd::read(&cx.replay, &["regress", "mine", &e.name]) {
            Ok(d) => d,
            Err(err) => {
                println!("  {}: skipped, no run ({})", e.name, err.lines().next().unwrap_or_default());
                continue;
            }
        };
        let report = std::fs::read_to_string(Path::new(&dir).join("report.json")).map_err(|err| format!("{dir}/report.json: {err}"))?;
        let v = serde_json::from_str(&report).map_err(|err| format!("{dir}/report.json: {err}"))?;
        rows.push(board::row(&e.name, &v).ok_or(format!("{dir}/report.json: no det section"))?);
    }
    Ok(rows)
}

pub fn run(o: &Opts) -> Result<(), String> {
    let cx = master(o)?;
    let es = entries::load(&o.only)?;
    let rows = board_rows(&cx, &es)?;
    // a filtered pass would leave a board of just its scenarios
    let at = if o.only.is_empty() {
        board::write(&layout::board(&cx.sha), &rows)?;
        layout::board(&cx.sha).display().to_string()
    } else {
        s("filtered: board not written")
    };
    println!("det-loop {}: {} ({at})", &cx.sha[..9], board::totals(&rows));
    let by: BTreeMap<&str, &Entry> = es.iter().map(|e| (e.name.as_str(), e)).collect();
    let open: Vec<(&Entry, Row)> =
        rows.iter().filter(|r| !r.exact).filter_map(|r| Some((*by.get(r.scenario.as_str())?, r))).flat_map(|(e, r)| board::targets(r).into_iter().map(move |t| (e, t))).collect();
    let mut found: BTreeMap<String, Finding> = BTreeMap::new();
    let mut budget = o.reruns;
    let mut next = open;
    // a scenario can need a wide re-run, then a vector one: re-diagnose only those a re-run fed
    while !next.is_empty() {
        let mut todo: Vec<(&Entry, Row, Rerun)> = Vec::new();
        for (e, r) in next {
            match diagnose(&cx, e, &r) {
                Ok((f, re)) => {
                    found.insert(format!("{}#{}", e.name, r.stream), f);
                    if let Some(x) = re {
                        todo.push((e, r, x));
                    }
                }
                Err(err) => println!("  {}: {err}", e.name),
            }
        }
        next = Vec::new();
        for (e, r, x) in todo {
            if budget == 0 {
                println!("  queued re-run (next pass): {}", x.line());
                continue;
            }
            budget -= 1;
            println!("  re-run: {}", x.line());
            match x.run(&cx.replay, &o.build) {
                Ok(()) => next.push((e, r)),
                Err(err) => println!("    {err}"),
            }
        }
    }
    let mut found: Vec<Finding> = found.into_values().collect();
    stepdiff(&cx, &mut found, o.stepdiffs);
    let rows = queue::rank(&found);
    let qpath = if o.only.is_empty() { layout::queue() } else { Path::new("out/det/loop").join(&cx.sha).join("queue-filtered.tsv") };
    queue::write(&qpath, &rows)?;
    println!("queue: {} rows ({})", rows.len(), qpath.display());
    for (i, r) in rows.iter().take(5).enumerate() {
        println!("  {}. [{}] {} {} @{} {} {}", i + 1, r.scenarios.len(), r.key.0, r.key.1, r.frame, r.status.text(), r.note);
    }
    Ok(())
}

/// Runs stepdiff on the earliest ready findings (one per fn), `n` at most.
fn stepdiff(cx: &Ctx, found: &mut [Finding], n: usize) {
    let mut ready: Vec<usize> = (0..found.len()).filter(|&i| found[i].status == Status::Ready && found[i].stepdiff.is_some()).collect();
    ready.sort_by_key(|&i| found[i].frame);
    let mut done: Vec<String> = Vec::new();
    for i in ready {
        if done.len() >= n || done.contains(&found[i].fnn) {
            continue;
        }
        let f = &mut found[i];
        let Some(line) = f.stepdiff.clone() else { continue };
        let args: Vec<String> = line.split_whitespace().skip(1).map(str::to_owned).collect();
        let log = Path::new("out/det/loop").join(&cx.sha).join(format!("stepdiff-{}.txt", f.fnn));
        println!("  stepdiff {}", f.fnn);
        f.status = match cmd::run("task", &args, &[], &log) {
            // ours skipped (a pre field it can't set): `SKIPPED:` exit 1 since fix-stepdiff3, before
            // that exit 0 with "0 ours". Never a pass, never a difference.
            Ok(_) if std::fs::read_to_string(&log).is_ok_and(|t| t.contains("SKIPPED:") || t.contains(", 0 ours,")) => {
                Status::Stepped("unproven".into())
            }
            Ok(0) => Status::Stepped("same".into()),
            Ok(_) => Status::Stepped("differs".into()),
            Err(e) => Status::Stepped(format!("error {e}")),
        };
        f.report = log.display().to_string();
        done.push(f.fnn.clone());
    }
}
