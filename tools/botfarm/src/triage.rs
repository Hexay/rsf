//! `botfarm triage <run>`: the causes of every scenario's replay (report.json `triage`,
//! docs/net/PROBES.md § Triage) merged into `<run>/triage.md`, most frequent first, each with
//! the `/// port:` location of its first unequal fn, an example and an offline repro command
//! (the shortest replay among the scenarios'). A report from before the triage section falls
//! back to its message-kind `causes` and a repro rebuilt from the scenario's replay command.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::config::Config;
use crate::replay;

/// Detail sections written; the table lists every cause.
const DETAILS: usize = 30;

/// One scenario's cause.
struct Row {
    cause: String,
    count: u64,
    at: Vec<String>,
    example: String,
    /// Seconds the repro replays.
    until: f64,
    repro: String,
}

#[derive(Default)]
struct Merged {
    count: u64,
    at: Vec<String>,
    /// Scenario → count there.
    scenarios: BTreeMap<u32, u64>,
    /// The shortest repro's (seconds, example line, command).
    example: Option<(f64, String, String)>,
}

pub fn write(cfg: &Config, run: &str) -> Result<PathBuf, String> {
    let dir = if Path::new(run).is_dir() { PathBuf::from(run) } else { cfg.root.join(run) };
    let mut merged: BTreeMap<String, Merged> = BTreeMap::new();
    let (mut scenarios, mut actions) = (0, 0);
    for rec in crate::report::records(&dir) {
        let sdir = dir.join(format!("s{}", rec.n));
        let Ok(report) = replay::load(&sdir.join("replay").join("report.json")) else { continue };
        scenarios += 1;
        actions += report["totals"]["differ"].as_u64().unwrap_or(0);
        for r in causes(cfg, &dir, &sdir, rec.n, &report) {
            let m = merged.entry(r.cause).or_default();
            m.count += r.count;
            *m.scenarios.entry(rec.n).or_default() += r.count;
            for a in r.at {
                if !m.at.contains(&a) {
                    m.at.push(a);
                }
            }
            if m.example.as_ref().is_none_or(|e| r.until < e.0) {
                m.example = Some((r.until, format!("s{} {}", rec.n, r.example), r.repro));
            }
        }
    }
    let mut ranked: Vec<(String, Merged)> = merged.into_iter().collect();
    ranked.sort_by(|a, b| b.1.count.cmp(&a.1.count).then_with(|| a.0.cmp(&b.0)));
    let path = dir.join("triage.md");
    std::fs::write(&path, markdown(&dir, scenarios, actions, &ranked)).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

fn causes(cfg: &Config, run: &Path, sdir: &Path, n: u32, r: &Value) -> Vec<Row> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    if let Some(t) = r["triage"].as_array() {
        return t
            .iter()
            .map(|c| {
                let e = &c["examples"][0];
                Row {
                    cause: c["cause"].as_str().unwrap_or("?").to_owned(),
                    count: c["count"].as_u64().unwrap_or(0),
                    at: list(&c["where"]).iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
                    example: format!(
                        "conn {} #{} {} at {:.3}s: {}",
                        e["conn"],
                        e["n"],
                        e["label"].as_str().unwrap_or("?"),
                        e["vanilla_t"].as_f64().unwrap_or(0.0),
                        e["what"].as_str().unwrap_or("")
                    ),
                    until: c["until"].as_f64().unwrap_or(f64::INFINITY),
                    repro: c["repro"].as_str().unwrap_or("").to_owned(),
                }
            })
            .collect();
    }
    list(&r["causes"])
        .iter()
        .map(|c| {
            let first = &c["actions"][0];
            let (conn, an) = (first[0].as_u64().unwrap_or(0), first[1].as_u64().unwrap_or(0));
            let (label, t, abs) = action(r, conn, an).unwrap_or_default();
            let until = (abs - r["window"]["origin"].as_f64().unwrap_or(abs) + 2.0).max(1.0);
            Row {
                cause: format!("message {}", c["kind"].as_str().unwrap_or("?")),
                count: c["count"].as_u64().unwrap_or(0),
                at: Vec::new(),
                example: format!("conn {conn} #{an} {label} at {t:.3}s"),
                until,
                repro: legacy_repro(cfg, run, sdir, n, r, until),
            }
        })
        .collect()
}

/// A connection's action `n`: its label, vanilla_t and unix time on the tap clock.
fn action(r: &Value, conn: u64, n: u64) -> Option<(String, f64, f64)> {
    let c = r["connections"].as_array()?.iter().find(|c| c["conn"].as_u64() == Some(conn))?;
    let a = c["report"]["actions"].as_array()?.iter().find(|a| a["n"].as_u64() == Some(n))?;
    let t = a["vanilla_t"].as_f64()?;
    let abs = c["start"].as_f64()? + c["report"]["window"][0].as_f64()? + t;
    Some((a["label"].as_str()?.to_owned(), t, abs))
}

/// The scenario's replay command (`replay::command`) cut at `until` seconds.
fn legacy_repro(cfg: &Config, run: &Path, sdir: &Path, n: u32, r: &Value, until: f64) -> String {
    let scenario = std::fs::read_to_string(sdir.join("scenario.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let k = scenario.as_ref().and_then(|v| v["vanilla"].as_u64()).unwrap_or(1);
    let map = std::fs::read_dir(run.join(format!("vanilla-{k}")))
        .ok()
        .and_then(|d| d.filter_map(Result::ok).map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "map")));
    let mut ids: Vec<u64> = r["connections"].as_array().map_or(Vec::new(), |cs| cs.iter().filter_map(|c| c["userid"].as_u64()).collect());
    ids.sort_unstable();
    ids.dedup();
    let exe = cfg.exe("replay");
    let job = replay::Job {
        exe: &exe,
        dir: sdir,
        n,
        map: map.as_deref(),
        colliders: &cfg.colliders,
        ids: &ids,
        timeout: Duration::ZERO,
        console: r["console"].is_object(),
        probes: None,
    };
    let mut cmd = replay::command(&job, &sdir.join("replay-repro"));
    cmd.arg("--until").arg(format!("{until:.1}"));
    render(&cmd)
}

fn render(cmd: &Command) -> String {
    let q = |s: &str| {
        if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_./:=+,-@".contains(c)) {
            s.to_owned()
        } else {
            format!("'{}'", s.replace('\'', r"'\''"))
        }
    };
    let cwd = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_else(|_| ".".into());
    let mut parts = vec![q(&cmd.get_program().to_string_lossy())];
    parts.extend(cmd.get_args().map(|a| q(&a.to_string_lossy())));
    format!("(cd {} && {})", q(&cwd), parts.join(" "))
}

fn markdown(dir: &Path, scenarios: usize, actions: u64, ranked: &[(String, Merged)]) -> String {
    let name = dir.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let mut s = format!(
        "# Triage: run {name}\n\n{actions} differing actions in {scenarios} replayed scenarios, {} causes. Cause = the fn of an \
         action's first differing probe call, else its first differing message kind (docs/net/PROBES.md § Triage).\n\n\
         | # | count | cause | where | scenarios |\n|---|---|---|---|---|\n",
        ranked.len()
    );
    let spread = |m: &Merged| m.scenarios.iter().map(|(n, c)| format!("s{n}×{c}")).collect::<Vec<_>>().join(" ");
    for (i, (cause, m)) in ranked.iter().enumerate() {
        _ = writeln!(s, "| {} | {} | {} | {} | {} |", i + 1, m.count, cell(cause), cell(&m.at.join(", ")), spread(m));
    }
    for (i, (cause, m)) in ranked.iter().take(DETAILS).enumerate() {
        _ = writeln!(s, "\n## {}. {} ({})\n", i + 1, cause, m.count);
        if !m.at.is_empty() {
            _ = writeln!(s, "- where: {}", m.at.join(", "));
        }
        if let Some((until, example, repro)) = &m.example {
            _ = writeln!(s, "- e.g. {example}\n- repro (offline, no vanilla; {until:.1} s of the window):\n\n```sh\n{repro}\n```");
        }
    }
    s
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|")
}
