//! Load and frame measurements: time to the first frame, time until every requested prefab and
//! asset is in (`fully loaded`), resident texture + mesh bytes, and frame times once loaded.

use crate::load::LoaderLink;
use crate::load::receive::LoadStats;
use crate::spawn::PendingPrefab;
use crate::stream::Residency;
use bevy::prelude::*;
use std::time::Instant;

#[derive(Resource)]
pub struct Perf {
    start: Instant,
    pub first_frame: Option<f64>,
    /// Everything requested is in at its starting size.
    pub initial: Option<f64>,
    /// ... and streaming has brought every texture to its wanted size.
    pub loaded: Option<f64>,
    frames: Vec<f32>,
}

impl Perf {
    /// `start` is when the process started, so mapping the install counts.
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            first_frame: None,
            initial: None,
            loaded: None,
            frames: Vec::new(),
        }
    }

    /// Mean and median of the last `n` frame times, ms.
    pub fn recent_ms(&self, n: usize) -> (f32, f32, usize) {
        let mut f = self.frames[self.frames.len().saturating_sub(n)..].to_vec();
        f.sort_by(f32::total_cmp);
        let mean = f.iter().sum::<f32>() / f.len().max(1) as f32;
        (mean * 1e3, f.get(f.len() / 2).map_or(0.0, |s| s * 1e3), f.len())
    }

    pub fn summary(&self, stats: &LoadStats, residency: &Residency) -> String {
        let mut f = self.frames.clone();
        f.sort_by(f32::total_cmp);
        let ms = |q: f32| {
            f.get(((f.len() as f32 - 1.0) * q) as usize) // as-ok: client tooling
                .map_or(0.0, |s| s * 1e3)
        };
        let mean = f.iter().sum::<f32>() / f.len().max(1) as f32 * 1e3;
        format!(
            "first frame {:.2}s, initial load {}, fully loaded {}, VRAM {:.1} MB textures ({} images, {} converted) \
             + {:.1} MB meshes ({}), frame mean {mean:.2} ms p50 {:.2} p95 {:.2} over {} frames, \
             {} failures",
            self.first_frame.unwrap_or(0.0),
            self.initial.map_or("-".into(), |s| format!("{s:.2}s")),
            self.loaded.map_or("-".into(), |s| format!("{s:.2}s")),
            residency.resident_bytes() as f64 / 1048576.0,
            residency.resident_count(),
            stats.converted,
            stats.mesh_bytes as f64 / 1048576.0,
            stats.meshes,
            ms(0.5),
            ms(0.95),
            f.len(),
            stats.failures
        )
    }
}

/// Loads outside the prefab loader (terrain arrays) that "loaded" waits for.
#[derive(Resource, Default)]
pub struct LoadGate {
    pub pending: usize,
    /// Something was loaded besides prefabs, so an empty prefab set can count as loaded.
    pub other: bool,
}

/// Nothing requested is loading, no prefab waits for its definition, and something has loaded.
pub fn loading_idle(
    link: &LoaderLink,
    no_pending: bool,
    gate: &LoadGate,
    stats: &LoadStats,
) -> bool {
    link.is_idle() && no_pending && gate.pending == 0 && (stats.prefabs > 0 || gate.other)
}

/// Stamps the first frame and the moment loading went idle; records frame times after that.
pub fn track_frames(
    time: Res<Time<Real>>,
    link: Res<LoaderLink>,
    pending: Query<(), With<PendingPrefab>>,
    stats: Res<LoadStats>,
    residency: Res<Residency>,
    gate: Res<LoadGate>,
    mut perf: ResMut<Perf>,
) {
    let now = perf.start.elapsed().as_secs_f64();
    if perf.first_frame.is_none() {
        perf.first_frame = Some(now);
        return;
    }
    if perf.loaded.is_none() {
        let idle = loading_idle(&link, pending.is_empty(), &gate, &stats);
        if idle && perf.initial.is_none() {
            perf.initial = Some(now);
        }
        if idle && residency.settled() {
            perf.loaded = Some(now);
            info!("fully loaded: {}", perf.summary(&stats, &residency));
        }
        return;
    }
    perf.frames.push(time.delta_secs());
}
