//! `--screenshot`: once everything is loaded, render a fixed number of frames, save the primary
//! window, print the perf summary and exit.

use crate::load::receive::LoadStats;
use crate::perf::Perf;
use crate::stream::Residency;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use std::path::PathBuf;

/// Pipelines compile asynchronously; meshes whose pipeline isn't ready yet are simply not drawn.
const MIN_SECONDS: f32 = 4.0;
/// Capture anyway after this long, loaded or not.
const MAX_SECONDS: f32 = 180.0;

#[derive(Resource)]
pub struct ScreenshotPlan {
    pub path: PathBuf,
    /// Frames to render after loading finished.
    pub frames_left: u32,
    pub requested: bool,
}

/// Counts frames down after loading (and waits [`MIN_SECONDS`]), then requests one capture
/// whose observer saves it, prints the summary and exits the app.
pub fn capture_screenshot_then_exit(
    mut commands: Commands,
    mut plan: ResMut<ScreenshotPlan>,
    time: Res<Time<Real>>,
    perf: Res<Perf>,
    stats: Res<LoadStats>,
    residency: Res<Residency>,
) {
    let t = time.elapsed_secs();
    if perf.loaded.is_some() {
        plan.frames_left = plan.frames_left.saturating_sub(1);
    }
    let ready = perf.loaded.is_some() && plan.frames_left == 0 && t >= MIN_SECONDS;
    if plan.requested || !(ready || t >= MAX_SECONDS) {
        return;
    }
    plan.requested = true;
    let path = plan.path.clone();
    let summary = perf.summary(&stats, &residency);
    let mut save = save_to_disk(path.clone());
    commands.spawn(Screenshot::primary_window()).observe(
        move |shot: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
            save(shot);
            info!("screenshot saved to {}", path.display());
            println!("perf: {summary}");
            exit.write(AppExit::Success);
        },
    );
}
