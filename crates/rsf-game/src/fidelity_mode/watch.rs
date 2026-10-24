//! `--watch` (offline): after the last scene the app stays up with everything loaded; shader
//! edits show live (`crate::shader_reload`), and the file `<shot-dir>/rerun` renders and dumps
//! the whole scene list again (an explicit trigger, so a script never races an automatic run);
//! `<shot-dir>/quit` exits. Each finished run writes its number to `<shot-dir>/watch.txt`, which
//! `tools/fidelity/loop.sh` waits on.

use super::Fidelity;
use super::offline::SceneLoop;
use bevy::prelude::*;
use std::path::Path;

pub const RERUN_SETTLE_MS: u64 = 1500;
const STAMP: &str = "watch.txt";
const RERUN: &str = "rerun";
const QUIT: &str = "quit";
const POLL_SECS: f32 = 0.1;

pub fn add_watch(app: &mut App) {
    let out = app.world().resource::<Fidelity>().out.clone();
    for stale in [RERUN, QUIT, STAMP] {
        take(&out, stale);
    }
    app.add_systems(Update, restart_on_trigger);
}

pub fn write_stamp(out: &Path, run: u32) {
    if let Err(e) = std::fs::write(out.join(STAMP), format!("{run}\n")) {
        warn!("watch: {}: {e}", out.join(STAMP).display());
    }
}

/// Takes a trigger file if present.
fn take(out: &Path, name: &str) -> bool {
    std::fs::remove_file(out.join(name)).is_ok()
}

fn restart_on_trigger(
    time: Res<Time<Real>>,
    f: Res<Fidelity>,
    mut next_poll: Local<f32>,
    mut sl: ResMut<SceneLoop>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    if now < *next_poll {
        return;
    }
    *next_poll = now + POLL_SECS;
    if take(&f.out, QUIT) {
        exit.write(AppExit::Success);
        return;
    }
    // A trigger during a run is taken by the next poll after it.
    if sl.finished && take(&f.out, RERUN) {
        info!("watch: rerunning {} scenes", f.scenes.len());
        sl.restart();
    }
}
