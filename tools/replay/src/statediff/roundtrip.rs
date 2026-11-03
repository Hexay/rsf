//! The identity check's "ours": a vanilla save loaded as the server boots and saved at once
//! (as `persist`'s vanilla round trip, docs/server/PERSISTENCE.md § Verification).

use std::path::{Path, PathBuf};

use rsf_server::config::{DEFAULT_COLLIDERS, DEFAULT_TRUTH};

use crate::server::ServerOpts;

/// Writes our save of `vanilla` to `<out>/ours.roundtrip.sav` and returns its path.
pub fn save(vanilla: &Path, map: Option<&str>, server: Option<&str>, out: &Path) -> Result<PathBuf, String> {
    let opts = ServerOpts {
        map: map.map_or_else(|| crate::MAP.into(), PathBuf::from),
        save: vanilla.to_path_buf(),
        truth: DEFAULT_TRUTH.into(),
        colliders: Some(DEFAULT_COLLIDERS.into()),
        extra: server.map_or(Vec::new(), |s| s.split_whitespace().map(str::to_owned).collect()),
    };
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut cfg = crate::server::config(&opts, None, &out.join("unused.jsonl"))?;
    cfg.capture = None;
    let sim = crate::fast::Lockstep::boot(cfg)?.sim;
    let (bytes, n) = rsf_server::persist::write::to_bytes(sim.world());
    let path = out.join("ours.roundtrip.sav");
    std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    eprintln!("statediff: our load + save of {}: {n} records → {}", vanilla.display(), path.display());
    Ok(path)
}
