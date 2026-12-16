//! A scenario window replayed against ours (tools/replay, multi-session lockstep) and its
//! report.json boiled down; each vanilla coverage line is matched to the replayed action it
//! caused, so an entry counts as verified when ours answered that action the same.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::capture::CovLine;
use crate::proc::{self, Outcome};

pub struct Job<'a> {
    pub exe: &'a Path,
    pub dir: &'a Path,
    pub n: u32,
    pub map: Option<&'a Path>,
    pub colliders: &'a Path,
    pub ids: &'a [u64],
    pub timeout: Duration,
    pub console: bool,
    /// The probe config vanilla ran with (`--probes`), so ours records the same fns.
    pub probes: Option<&'a Path>,
    /// One segment of the window instead of the whole (`segments.rs`).
    pub seg: Option<&'a crate::segments::Seg>,
}

/// Runs the replay; `Ok(code)` for 0 (all equal) and 1 (diverged), else the failure.
pub fn run(j: &Job) -> Result<i32, String> {
    let mut cmd = command(j, &j.dir.join("replay"));
    // the reach map (`porttags reach`, docs/net/REPRO.md § Reach) reads it
    cmd.env("RSF_COVERAGE", j.dir.join("replay").join("coverage.json"));
    std::fs::create_dir_all(j.dir.join("replay")).map_err(|e| e.to_string())?;
    match proc::run_logged(&mut cmd, &j.dir.join("replay.log"), j.timeout) {
        Outcome::Exited(c @ (0 | 1)) => Ok(c),
        other => Err(format!("replay {other}")),
    }
}

/// The scenario window's replay command into `out` (`triage.rs` reuses it for repros).
pub fn command(j: &Job, out: &Path) -> Command {
    let mods: String = j.ids.iter().map(|id| format!("+moderatorid {id} ")).collect();
    let whole = crate::segments::Seg::whole(j.n);
    let s = j.seg.unwrap_or(&whole);
    let mut cmd = Command::new(j.exe);
    cmd.arg(j.dir.join("tap.jsonl"))
        .args(["--fast", "--session", "all"])
        .args(["--from-mark", &s.from, "--to-mark", &s.to])
        .arg("--save")
        .arg(j.dir.join(&s.save))
        .arg("--save-end")
        .arg(j.dir.join(&s.save_end));
    if let Some(m) = &s.save_mark {
        cmd.args(["--save-mark", m]);
    }
    cmd.arg("--colliders")
        .arg(j.colliders)
        // tap-run's loopback-auth vanilla allows 64 connections per IP (ours defaults to 5).
        .args(["--server", &format!("{mods}+rsf.maxconnectionsperip 64")])
        .arg("--out")
        .arg(out);
    if let Some(m) = j.map {
        cmd.arg("--map").arg(m);
    }
    if j.console {
        cmd.arg("--console");
    }
    if let Some(p) = j.probes {
        cmd.arg("--probes").arg(p);
    }
    // as regress's: a staged truth dump instead of out/truth/<build>
    if let Ok(t) = std::env::var("RSF_REGRESS_TRUTH") {
        cmd.args(["--truth", &t]);
    }
    cmd
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Example {
    pub conn: u64,
    pub n: usize,
    pub label: String,
    pub vanilla_t: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cause {
    pub kind: String,
    pub target: String,
    pub reason: String,
    pub count: u64,
    pub example: Option<Example>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conn {
    pub conn: u64,
    pub userid: u64,
    pub actions: usize,
    pub differ: usize,
    pub kicked: Option<String>,
    pub first_divergence: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Summary {
    pub totals: Value,
    pub connections: Vec<Conn>,
    pub causes: Vec<Cause>,
    /// report.json's `end_save`: both end-of-window saves and the idmap (docs/net/replay/STATEDIFF.md
    /// § World-state diff).
    #[serde(default)]
    pub end_save: Value,
    /// World-state difference groups (report.json `state.groups`); 0 = equal or not compared.
    #[serde(default)]
    pub state_groups: usize,
}

fn actions(c: &Value) -> &[Value] {
    c["report"]["actions"].as_array().map_or(&[], Vec::as_slice)
}

fn differs(a: &Value) -> bool {
    let empty = |k: &str| a[k].as_array().is_none_or(Vec::is_empty);
    a["unmapped"].is_null() && !(empty("missing") && empty("extra"))
}

/// Drops a side replay's (segment, other binary) bulky outputs, keeping its report (pins.json alone
/// is ~50 MB).
pub fn drop_bulky(out: &Path) {
    for f in ["pins.json", "ours.jsonl", "server.log", "probe.jsonl"] {
        _ = std::fs::remove_file(out.join(f));
    }
}

/// The report's actions (and differing ones) vanilla handled inside `span` (unix, tap clock).
pub fn count_in(r: &Value, span: (f64, f64)) -> (usize, usize) {
    let conns = r["connections"].as_array().map_or(&[][..], Vec::as_slice);
    let mut out = (0, 0);
    for c in conns {
        let base = c["start"].as_f64().unwrap_or(0.0) + c["report"]["window"][0].as_f64().unwrap_or(0.0);
        for a in actions(c) {
            let t = base + a["vanilla_t"].as_f64().unwrap_or(f64::NAN);
            if t >= span.0 && t < span.1 {
                out.0 += 1;
                out.1 += usize::from(differs(a));
            }
        }
    }
    out
}

pub fn load(report: &Path) -> Result<Value, String> {
    let s = std::fs::read_to_string(report).map_err(|e| format!("{}: {e}", report.display()))?;
    serde_json::from_str(&s).map_err(|e| format!("{}: {e}", report.display()))
}

pub fn summarize(r: &Value) -> Summary {
    let conns = r["connections"].as_array().map_or(&[][..], Vec::as_slice);
    let example = |conn: u64, n: usize| {
        let c = conns.iter().find(|c| c["conn"].as_u64() == Some(conn))?;
        let a = actions(c)
            .iter()
            .find(|a| a["n"].as_u64() == Some(n as u64))?;
        Some(Example {
            conn,
            n,
            label: a["label"].as_str()?.to_owned(),
            vanilla_t: a["vanilla_t"].as_f64()?,
        })
    };
    fn list(v: &Value) -> &[Value] {
        v.as_array().map_or(&[], Vec::as_slice)
    }
    // `--console` replays: reply causes (`console <command> …`) rank beside the others.
    let causes = list(&r["causes"])
        .iter()
        .chain(list(&r["console"]["causes"]))
        .map(|c| {
            let first = c["actions"]
                .get(0)
                .and_then(|a| Some((a.get(0)?.as_u64()?, a.get(1)?.as_u64()? as usize)));
            Cause {
                kind: c["kind"].as_str().unwrap_or_default().into(),
                target: c["target"].as_str().unwrap_or_default().into(),
                reason: c["reason"].as_str().unwrap_or_default().into(),
                count: c["count"].as_u64().unwrap_or(0),
                example: first.and_then(|(conn, n)| example(conn, n)),
            }
        })
        .collect();
    let connections = conns
        .iter()
        .map(|c| Conn {
            conn: c["conn"].as_u64().unwrap_or(0),
            userid: c["userid"].as_u64().unwrap_or(0),
            actions: actions(c).len(),
            differ: actions(c).iter().filter(|a| differs(a)).count(),
            kicked: c["report"]["kicked"].as_str().map(str::to_owned),
            first_divergence: c["first_divergence"]["what"].as_str().map(str::to_owned),
        })
        .collect();
    Summary {
        totals: r["totals"].clone(),
        connections,
        causes,
        end_save: r["end_save"].clone(),
        state_groups: list(&r["state"]["groups"]).len(),
    }
}

/// Max seconds between vanilla handling a message and the tap's record of its packet.
const MATCH_SLACK: f64 = 0.5;

/// Per coverage line: `Some(true)` = its replayed action got equal responses, `Some(false)` = it
/// differed, `None` = no replayed action (before FinishLoading, unmapped, or not replayed).
pub fn verify(r: &Value, lines: &[CovLine]) -> Vec<Option<bool>> {
    let conns = r["connections"].as_array().map_or(&[][..], Vec::as_slice);
    let mut used = std::collections::HashSet::new();
    lines
        .iter()
        .map(|l| {
            let c = conns.iter().find(|c| c["conn"].as_u64() == Some(l.conn))?;
            let base = c["start"].as_f64()? + c["report"]["window"].get(0)?.as_f64()?;
            let rpc = format!("rpc {}", l.name.as_deref().unwrap_or_default()).to_lowercase();
            let fits = |label: &str| match l.kind.as_str() {
                "rpc" => label.to_lowercase() == rpc,
                "console" => label.to_lowercase().contains("consolecommand"),
                _ => false,
            };
            let (i, a) = actions(c)
                .iter()
                .enumerate()
                .filter(|(i, a)| {
                    !used.contains(&(l.conn, *i)) && a["label"].as_str().is_some_and(fits)
                })
                .filter_map(|(i, a)| Some((i, a, (base + a["vanilla_t"].as_f64()? - l.t).abs())))
                .filter(|x| x.2 <= MATCH_SLACK)
                .min_by(|x, y| x.2.total_cmp(&y.2))
                .map(|(i, a, _)| (i, a))?;
            used.insert((l.conn, i));
            a["unmapped"].is_null().then(|| !differs(a))
        })
        .collect()
}
