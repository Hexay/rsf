//! The identity check's "ours": a vanilla save loaded as the server boots and saved at once
//! (as `persist`'s vanilla round trip, docs/server/PERSISTENCE.md § Verification), against the
//! same save as vanilla's own `Load(fromDisk)` leaves it (`rsf_server::persist::reload`).

use std::path::{Path, PathBuf};

use rsf_server::config::{DEFAULT_COLLIDERS, DEFAULT_TRUTH};
use rsf_server::persist::reload;
use rsf_server::persist::write::to_bytes;

use crate::server::ServerOpts;

/// Writes our save of `vanilla` to `<out>/ours.roundtrip.sav` and vanilla's loaded form to
/// `<out>/vanilla.loaded.sav`; returns (vanilla loaded, ours).
pub fn save(vanilla: &Path, map: Option<&str>, server: Option<&str>, out: &Path) -> Result<(PathBuf, PathBuf), String> {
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
    let (bytes, n) = to_bytes(sim.world());
    let path = out.join("ours.roundtrip.sav");
    std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    eprintln!("statediff: our load + save of {}: {n} records → {}", vanilla.display(), path.display());
    let ours = rsf_server::world::sav::load(&path).map_err(|e| e.to_string())?;
    let saved = rsf_server::world::sav::load(vanilla).map_err(|e| e.to_string())?;
    let w = sim.world();
    let start = reload::Start { epoch: rsf_server::persist::epoch_at(w, 0.0), wipe_id: saved.extra.and_then(|x| x.wipe_id) };
    let mut loaded = reload::reloaded(w, &start, &saved.entities);
    reload::dungeon_draws(w, &mut loaded, &ours.entities);
    let reference = out.join("vanilla.loaded.sav");
    std::fs::write(&reference, reload::to_sav(sim.world(), &loaded)).map_err(|e| format!("{}: {e}", reference.display()))?;
    Ok((reference, path))
}
