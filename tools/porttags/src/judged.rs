//! tools/replay files that only judge or schedule a regress run: changing them moves no byte of a run dir's
//! compared outputs (tools/ab-bytes.sh `sums`), so `select` picks no entry for them. Proof: strace of a
//! full regress, frames resolved to source files (53b65283b).
//! Guards: judged_tests.rs (no new write site, no new reference from the rest of the replay).

/// The regress parent's scheduling and verdict code (the replay itself is a separate child process, whose
/// whole input `regress/spawn.rs` builds: that file, `entry.rs` and `flags.rs` stay out), the
/// world-state and rand differs (`statediff/mod.rs` stays out: its file-name consts name hashed outputs)
/// and the readable report: run only after the child's last hashed write, or in other subcommands.
pub const JUDGES: &[&str] = &[
    "tools/replay/src/randdiff/",
    "tools/replay/src/regress/cache.rs",
    "tools/replay/src/regress/kicks.rs",
    "tools/replay/src/regress/lease.rs",
    "tools/replay/src/regress/mod.rs",
    "tools/replay/src/regress/noise.rs",
    "tools/replay/src/regress/outcome.rs",
    "tools/replay/src/regress/prune.rs",
    "tools/replay/src/regress/rmguard.rs",
    "tools/replay/src/regress/run.rs",
    "tools/replay/src/regress/sendcount.rs",
    "tools/replay/src/regress/slot.rs",
    "tools/replay/src/report.rs",
    "tools/replay/src/statediff/",
];

/// Not a judge though under one: see [`JUDGES`].
const NOT_JUDGES: &[&str] = &["tools/replay/src/statediff/mod.rs"];

/// data/ read only by a judge (the regress parent's send-count ratchet), never by a replay child.
pub const JUDGED_DATA: &[&str] = &["data/replay-sendcount-known.toml"];

pub fn judges(path: &str) -> bool {
    path.ends_with(".rs") && JUDGES.iter().any(|j| path.starts_with(j)) && !NOT_JUDGES.contains(&path)
}

/// Why `path` selects nothing, if it is judge code or judged data.
pub fn why(path: &str) -> Option<&'static str> {
    if judges(path) {
        Some("judge code, writes nothing the wave hashes (judged.rs)")
    } else if JUDGED_DATA.contains(&path) {
        Some("read only by the regress parent's judge (judged.rs)")
    } else {
        None
    }
}
