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

/// `botfarm triage` flags beside the [`Config`] ones.
#[derive(Debug, Clone)]
pub struct Opts {
    /// Each scenario's replay output dir: `s<n>/<replay_dir>/report.json`.
    pub replay_dir: String,
    /// `--vs <prev-run>`: the per-cause change split into ours vs capture (`triage_vs.rs`).
    pub vs: Option<String>,
    /// `--vs-bin <commit|path>`: the previous binary, when the previous run has no run.json.
    pub vs_bin: Option<String>,
    /// `--only 3,25,35`: these scenarios only.
    pub only: Option<Vec<u32>>,
    pub jobs: usize,
    /// `--segments`: count the segment replays' causes (`replay-seg/<k>/`), per segment.
    pub segments: bool,
}

/// Splits the triage flags off `args`; the rest are [`Config`]'s.
pub fn parse_opts(args: impl Iterator<Item = String>) -> Result<(Opts, Vec<String>), String> {
    let mut o = Opts { replay_dir: "replay".into(), vs: None, vs_bin: None, only: None, jobs: 2, segments: false };
    let mut rest = Vec::new();
    let mut it = args;
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--replay-dir" => o.replay_dir = val()?,
            "--vs" => o.vs = Some(val()?),
            "--vs-bin" => o.vs_bin = Some(val()?),
            "--only" => o.only = Some(val()?.split(',').map(|s| s.trim_start_matches('s').parse().map_err(|_| format!("--only: {s}"))).collect::<Result<_, _>>()?),
            "--jobs" | "-j" => o.jobs = val()?.parse().map_err(|_| "--jobs needs a number".to_owned())?,
            "--segments" => o.segments = true,
            _ => rest.push(a),
        }
    }
    Ok((o, rest))
}

impl Opts {
    pub fn wants(&self, n: u32) -> bool {
        self.only.as_ref().is_none_or(|l| l.contains(&n))
    }

    /// `triage.md` for the run's own replays; a variant never overwrites it.
    fn file_name(&self) -> String {
        let mut s = String::from("triage");
        if self.replay_dir != "replay" {
            s += &format!("-{}", self.replay_dir);
        }
        if self.segments {
            s += "-seg";
        }
        if let Some(l) = &self.only {
            s += &format!("-s{}", l.iter().map(u32::to_string).collect::<Vec<_>>().join("_"));
        }
        s + ".md"
    }
}

pub fn run_dir(cfg: &Config, run: &str) -> PathBuf {
    if Path::new(run).is_dir() { PathBuf::from(run) } else { cfg.root.join(run) }
}

/// One scenario's cause.
pub struct Row {
    pub cause: String,
    pub count: u64,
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
    scenarios: BTreeMap<Label, u64>,
    /// The shortest repro's (seconds, example line, command).
    example: Option<(f64, String, String)>,
}

pub fn write(cfg: &Config, run: &str, o: &Opts) -> Result<PathBuf, String> {
    let dir = run_dir(cfg, run);
    if let Some(prev) = &o.vs {
        return crate::triage_vs::write(cfg, &dir, &run_dir(cfg, prev), o);
    }
    let mut merged: BTreeMap<String, Merged> = BTreeMap::new();
    let (mut scenarios, mut actions) = (0, 0);
    for rec in crate::report::records(&dir).into_iter().filter(|r| o.wants(r.n)) {
        let sdir = dir.join(format!("s{}", rec.n));
        for (label, report) in reports(&sdir, rec.n, o) {
            scenarios += 1;
            actions += report["totals"]["differ"].as_u64().unwrap_or(0);
            for r in causes(cfg, &dir, &sdir, rec.n, &report) {
                let m = merged.entry(r.cause).or_default();
                m.count += r.count;
                *m.scenarios.entry(label).or_default() += r.count;
                for a in r.at {
                    if !m.at.contains(&a) {
                        m.at.push(a);
                    }
                }
                if m.example.as_ref().is_none_or(|e| r.until < e.0) {
                    m.example = Some((r.until, format!("{} {}", label_text(label), r.example), r.repro));
                }
            }
        }
    }
    let mut ranked: Vec<(String, Merged)> = merged.into_iter().collect();
    ranked.sort_by(|a, b| b.1.count.cmp(&a.1.count).then_with(|| a.0.cmp(&b.0)));
    let path = dir.join(o.file_name());
    std::fs::write(&path, markdown(&dir, scenarios, actions, &ranked)).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Scenario `n` and, for a segment replay, its segment.
pub type Label = (u32, Option<usize>);

fn label_text((n, k): Label) -> String {
    k.map_or(format!("s{n}"), |k| format!("s{n}.{k}"))
}

/// A scenario's replay report(s): `o.replay_dir`'s, or with `--segments` each segment's.
pub fn reports(sdir: &Path, n: u32, o: &Opts) -> Vec<(Label, Value)> {
    if !o.segments {
        return replay::load(&sdir.join(&o.replay_dir).join("report.json")).ok().map(|r| ((n, None), r)).into_iter().collect();
    }
    (0..)
        .map_while(|k| {
            let d = crate::segments::out_dir(sdir, k);
            d.is_dir().then(|| replay::load(&d.join("report.json")).ok().map(|r| ((n, Some(k)), r)))
        })
        .flatten()
        .collect()
}

pub fn causes(cfg: &Config, run: &Path, sdir: &Path, n: u32, r: &Value) -> Vec<Row> {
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

/// The `.map` the scenario's vanilla (`scenario.json` `vanilla`) ran.
pub fn window_map(run: &Path, sdir: &Path) -> Option<PathBuf> {
    let scenario = std::fs::read_to_string(sdir.join("scenario.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let k = scenario.as_ref().and_then(|v| v["vanilla"].as_u64()).unwrap_or(1);
    std::fs::read_dir(run.join(format!("vanilla-{k}")))
        .ok()
        .and_then(|d| d.filter_map(Result::ok).map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "map")))
}

/// The report's member userids (a run without run.json: its moderators).
pub fn report_ids(r: &Value) -> Vec<u64> {
    let mut ids: Vec<u64> = r["connections"].as_array().map_or(Vec::new(), |cs| cs.iter().filter_map(|c| c["userid"].as_u64()).collect());
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The scenario's replay command (`replay::command`) cut at `until` seconds.
fn legacy_repro(cfg: &Config, run: &Path, sdir: &Path, n: u32, r: &Value, until: f64) -> String {
    let map = window_map(run, sdir);
    let ids = report_ids(r);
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
        seg: None,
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
    let spread = |m: &Merged| m.scenarios.iter().map(|(l, c)| format!("{}×{c}", label_text(*l))).collect::<Vec<_>>().join(" ");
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
