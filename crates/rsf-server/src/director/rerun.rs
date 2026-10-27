//! Re-running the scenes on the connected client: creating `<signal_file>.rerun` after `Done`
//! reloads the scene file (edits apply) and starts again after [`RERUN_DELAY_SECONDS`], so a
//! vanilla pass needs no server restart or reconnect (`tools/fidelity/state-vanilla.sh`).

use std::path::{Path, PathBuf};

use fidelity::scenes::SceneFile;

/// The client is already awake and placed: no `start_delay_ms` on a re-run.
pub const RERUN_DELAY_SECONDS: f32 = 2.0;

pub fn trigger_path(signal_file: &Path) -> PathBuf {
    let mut s = signal_file.as_os_str().to_owned();
    s.push(".rerun");
    PathBuf::from(s)
}

/// Consumes the trigger. `Some(Some(file))` = re-run with the reloaded scenes, `Some(None)` = re-run
/// with the loaded ones (no path, or the reload failed), `None` = no trigger.
pub fn take(signal_file: &Path, scenes_path: Option<&Path>) -> Option<Option<SceneFile>> {
    std::fs::remove_file(trigger_path(signal_file)).ok()?;
    Some(scenes_path.and_then(|p| {
        SceneFile::load(p)
            .map_err(|e| {
                tracing::error!("director: rerun: {}: {e}; keeping the loaded scenes", p.display())
            })
            .ok()
    }))
}
