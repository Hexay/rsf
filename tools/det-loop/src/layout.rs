//! Where det-loop reads and writes, all under the shared `out/` (paths relative to the checkout root).

use std::path::PathBuf;

use crate::entries::Entry;

pub fn board(sha: &str) -> PathBuf {
    PathBuf::from(format!("out/det/board/{sha}.tsv"))
}

pub fn queue() -> PathBuf {
    PathBuf::from("out/det/queue.tsv")
}

/// One master's per-scenario work: ours' traced run, calldiff's and stepdiff's reports.
pub fn work(sha: &str, e: &Entry) -> PathBuf {
    PathBuf::from(format!("out/det/loop/{sha}/{}", e.name))
}

/// Vanilla re-runs of a scenario, cached per recording: they never change with ours' code.
pub fn probe_root(e: &Entry) -> PathBuf {
    PathBuf::from(format!("out/det/probe/{}/{}", e.rec, e.name))
}

/// The wide-probe recording (`replay calldiff gen --wide`) up to divergence frame `at`: keyed by it,
/// since a fix that moves the divergence later needs a recording that reaches it.
pub fn wide(e: &Entry, at: i64) -> PathBuf {
    probe_root(e).join(format!("wide-f{at}"))
}

/// The recording with `f` armed as a vector probe (`pre`, for stepdiff) up to frame `at`.
pub fn vector(e: &Entry, f: &str, at: i64) -> PathBuf {
    probe_root(e).join("vec").join(format!("{f}@f{at}"))
}

pub fn wide_toml() -> PathBuf {
    PathBuf::from("out/det/probe/wide.toml")
}

/// The archived binaries of a master (`tools/replay-at.sh <sha>`).
pub fn replay(sha: &str) -> PathBuf {
    PathBuf::from(format!("out/bin/{sha}/replay"))
}

pub fn replay_physx(sha: &str) -> PathBuf {
    PathBuf::from(format!("out/bin/{sha}/replay-physx"))
}
