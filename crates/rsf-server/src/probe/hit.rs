//! Coverage bits: one per `#[hit]`/`#[port]` fn, set on its first call; [`write_hits`] lists the
//! tags this process reached. `regress run` keeps one list per entry for the selective gate
//! (docs/net/replay/REGRESS.md § Selective gate).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Hit {
    pub(super) tag: &'static str,
    on: AtomicBool,
    /// `+rsf.trace` names this fn (`trace::install`).
    armed: AtomicBool,
    /// Its `/// inlines:` tags: vanilla callees its body does itself.
    pub(super) inlines: &'static [&'static str],
}

impl Hit {
    pub const fn new(tag: &'static str) -> Self {
        Self { tag, on: AtomicBool::new(false), armed: AtomicBool::new(false), inlines: &[] }
    }

    pub const fn inlining(self, inlines: &'static [&'static str]) -> Self {
        Self { inlines, ..self }
    }

    #[inline]
    pub fn armed(&self) -> bool {
        self.armed.load(Ordering::Relaxed)
    }

    pub(super) fn arm(&self) {
        self.armed.store(true, Ordering::Relaxed);
    }

    #[inline]
    pub fn set(&self) {
        // load first: hot fns would otherwise keep writing a shared cache line
        if !self.on.load(Ordering::Relaxed) {
            self.on.store(true, Ordering::Relaxed);
        }
    }
}

pub struct HitRef(pub &'static Hit);

inventory::collect!(HitRef);

pub(super) fn all() -> impl Iterator<Item = &'static Hit> {
    inventory::iter::<HitRef>.into_iter().map(|h| h.0)
}

/// Whether a fn tagged `tag` declares `/// inlines: <callee>`.
pub fn inlined(tag: &str, callee: &str) -> bool {
    all().any(|h| h.tag == tag && h.inlines.contains(&callee))
}

/// The tags of every instrumented fn, and of those called so far.
pub fn hits() -> (BTreeSet<&'static str>, BTreeSet<&'static str>) {
    let all: Vec<&Hit> = all().collect();
    let hit = all.iter().filter(|h| h.on.load(Ordering::Relaxed)).map(|h| h.tag).collect();
    (all.iter().map(|h| h.tag).collect(), hit)
}

/// `{"instrumented": N, "hits": [tag…]}` at `path`.
pub fn write_hits(path: &Path) -> std::io::Result<()> {
    let (all, mut hit) = hits();
    // rsf-io's traced fns (porttags maps rsf-io/device by them)
    let (io_all, io_hit) = rsf_io::cover::hits();
    hit.extend(io_hit);
    hit.extend(rsf_vectors::cover::hits());
    // unity_cover: rsf-unity's `#[cover]` fns record here (porttags treats older files as uncovered for them)
    let json = serde_json::json!({ "instrumented": all.len(), "io_instrumented": io_all, "unity_cover": true, "hits": hit });
    std::fs::write(path, json.to_string())
}
