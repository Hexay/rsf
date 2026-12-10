//! Vanilla re-runs of a pinned scenario with probes armed (tools/det-record.sh under the vanilla
//! lock): the recorded input replayed (`INPUT`, `HOLDERS`), probes from the det start up to a few
//! frames past the divergence (`RSF_PROBE_TO`). Cached per recording (`layout::probe_root`).

use std::path::{Path, PathBuf};

use crate::cmd::{self, s};
use crate::entries::Entry;
use crate::layout;

/// Frames past the divergence still recorded (its callees and the next frame's).
const PAST: i64 = 8;
/// Probe cap per re-run (det-record keeps 150 GB free beyond it).
const MAX_MB: u32 = 8192;

/// `<dir>.<ext>` beside a run dir (fn names hold dots, so not `with_extension`).
pub fn beside(dir: &Path, ext: &str) -> PathBuf {
    PathBuf::from(format!("{}.{ext}", dir.display()))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Every census fn (`replay calldiff gen --wide`): calldiff's input.
    Wide,
    /// One fn as a vector probe (`pre`): stepdiff's input.
    Vector(String),
}

#[derive(Debug, Clone)]
pub struct Rerun {
    pub entry: Entry,
    pub kind: Kind,
    /// Det frame of the divergence.
    pub at: i64,
}

impl Rerun {
    pub fn out(&self) -> PathBuf {
        match &self.kind {
            Kind::Wide => layout::wide(&self.entry),
            Kind::Vector(f) => layout::vector(&self.entry, f),
        }
    }

    /// Recorded already (det-record wrote det-meta.json last).
    pub fn done(out: &Path) -> bool {
        out.join("det-meta.json").is_file()
    }

    pub fn line(&self) -> String {
        let what = match &self.kind {
            Kind::Wide => "wide".to_owned(),
            Kind::Vector(f) => format!("vector {f}"),
        };
        format!("{} {what} to frame {}", self.entry.name, self.at + PAST)
    }

    /// The probes file: the shared wide gen, or this fn's vector probe (its rsre packet first).
    fn probes(&self, replay: &str, build: &str) -> Result<PathBuf, String> {
        let log = beside(&self.out(), "probes.log");
        let (out, args): (PathBuf, Vec<String>) = match &self.kind {
            Kind::Wide => {
                let p = layout::wide_toml();
                if p.is_file() {
                    return Ok(p);
                }
                (p.clone(), vec![s("calldiff"), s("gen"), s("--wide"), s("--out"), p.display().to_string()])
            }
            Kind::Vector(f) => {
                let p = beside(&self.out(), "probes.toml");
                if cmd::run("task", &[s("rsre"), s("--"), s("packet"), s(build), f.clone()], &[], &log)? != 0 {
                    return Err(format!("rsre packet {f}: {}", cmd::tail(&log, 5)));
                }
                // cap: every call of the fn up to the divergence, not 200 a second
                (p.clone(), vec![s("probes-gen"), s("--vectors"), s("detloop"), s("--fns"), f.clone(), s("--cap"), s("1000000"), s("--out"), p.display().to_string()])
            }
        };
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        if cmd::run(replay, &args, &[], &log)? != 0 {
            return Err(format!("{}: {}", args.join(" "), cmd::tail(&log, 5)));
        }
        Ok(out)
    }

    /// Records it (minutes, vanilla lock); Err with the log's tail on failure. A failed run's
    /// partial dir stays for inspection: det-record refuses an existing OUT, so it isn't retried.
    pub fn run(&self, replay: &str, build: &str) -> Result<(), String> {
        let out = self.out();
        if Self::done(&out) {
            return Ok(());
        }
        if out.exists() {
            return Err(format!("{} is a failed re-run (see {}.log); remove it with tools/rm-out.sh to retry", out.display(), out.display()));
        }
        // without INPUT, det-record re-records with live bots: a different run, not this recording's
        if !std::fs::read_to_string("tools/det-record.sh").is_ok_and(|t| t.contains("INPUT")) {
            return Err("tools/det-record.sh has no INPUT replay mode at this master: no re-run".into());
        }
        let probes = self.probes(replay, build)?;
        let store = self.entry.store();
        let to = self.at + PAST;
        let frames = (to + 2).clamp(1, i64::from(self.entry.frames));
        let env = [
            ("OUT", out.display().to_string()),
            ("SCENARIO", store.join("scenario.txt").display().to_string()),
            ("INPUT", store.join("det-input.bin").display().to_string()),
            ("HOLDERS", self.entry.bots.to_string()),
            ("FRAMES", frames.to_string()),
            ("PROBES", probes.display().to_string()),
            ("RSF_PROBE_TO", to.to_string()),
            ("RSF_PROBE_MAX_MB", MAX_MB.to_string()),
        ]
        .map(|(k, v)| (k.to_owned(), v));
        let log = beside(&out, "log");
        let rc = cmd::run("tools/locked.sh", &[s("vanilla"), s("tools/det-record.sh")], &env, &log)?;
        if rc == 0 && Self::done(&out) { Ok(()) } else { Err(format!("det-record rc={rc}: {}", cmd::tail(&log, 5))) }
    }
}
