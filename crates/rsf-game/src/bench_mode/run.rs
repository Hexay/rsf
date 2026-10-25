//! The run: after the first full load, per item spawn it at the origin and time its load; per
//! camera point wait for streaming to settle, warm up, measure; despawn; after the last item write
//! the report and exit.

use super::Bench;
use crate::fidelity_mode::ready::Readiness;
use crate::gpu_timings::Timings;
use crate::load::receive::LoadStats;
use crate::spawn::{PendingPrefab, RootPose};
use crate::stream::Residency;
use bench::report::{Item, Point, Report};
use bench::stats::FrameStats;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use std::collections::BTreeMap;

const LOAD_TIMEOUT_SECS: f32 = 180.0;
const SETTLE_TIMEOUT_SECS: f32 = 30.0;
/// Frames dropped after the camera settles (exposure and LOD transitions).
const WARMUP_FRAMES: u32 = 30;
/// Frames a phase runs before it may trust `Readiness` (spawn commands apply a frame late).
const MIN_PHASE_FRAMES: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Terrain, sky and pipelines of the empty scene.
    Boot,
    Spawn,
    Loading,
    Settling,
    Warmup,
    Measure,
    Done,
}

#[derive(Resource)]
pub(super) struct BenchRun {
    report: Report,
    phase: Phase,
    since: f32,
    phase_frames: u32,
    item: usize,
    point: usize,
    root: Option<Entity>,
    current: Item,
    frames: Vec<f32>,
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn git_head() -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

impl BenchRun {
    pub(super) fn new(bench: &Bench) -> Self {
        Self {
            report: Report {
                scene: bench.scene.clone(),
                client_build: rsf_assets::install::client_build(),
                git: git_head(),
                started: unix_now(),
                secs_per_point: bench.secs,
                ..Default::default()
            },
            phase: Phase::Boot,
            since: 0.0,
            phase_frames: 0,
            item: 0,
            point: 0,
            root: None,
            current: Item::default(),
            frames: Vec::new(),
        }
    }

    fn enter(&mut self, phase: Phase, t: f32) {
        self.phase = phase;
        self.since = t;
        self.phase_frames = 0;
    }
}

/// Scene counts at the end of a window.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Counts<'w, 's> {
    stats: Res<'w, LoadStats>,
    residency: Res<'w, Residency>,
    meshes: Query<'w, 's, &'static ViewVisibility, With<Mesh3d>>,
}

impl Counts<'_, '_> {
    fn snapshot(&self) -> BTreeMap<String, u64> {
        let visible = self.meshes.iter().filter(|v| v.get()).count();
        [
            ("mesh_entities", self.meshes.iter().count() as u64),
            ("visible_meshes", visible as u64),
            ("meshes_loaded", self.stats.meshes as u64),
            ("mesh_mb", self.stats.mesh_bytes >> 20),
            ("textures_resident", self.residency.resident_count() as u64),
            ("texture_mb", self.residency.resident_bytes() >> 20),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_bench(
    mut commands: Commands,
    time: Res<Time<Real>>,
    bench: Res<Bench>,
    mut run: ResMut<BenchRun>,
    readiness: Readiness,
    timings: Timings,
    counts: Counts,
    mut camera: Query<&mut Transform, With<Camera3d>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    let t = time.elapsed_secs();
    run.phase_frames += 1;
    let settled = run.phase_frames >= MIN_PHASE_FRAMES && readiness.idle();
    let mut place = |i: usize| {
        if let (Ok(mut cam), Some(p)) = (camera.single_mut(), bench.points.get(i)) {
            *cam = p.camera;
        }
    };
    match run.phase {
        Phase::Boot => {
            if run.phase_frames >= MIN_PHASE_FRAMES && readiness.ready() {
                info!("bench: empty scene loaded at {t:.1}s");
                run.enter(Phase::Spawn, t);
            }
        }
        Phase::Spawn => {
            let Some(path) = bench.items.get(run.item) else {
                finish(&mut run, &window, &bench, t, &mut exit);
                return;
            };
            place(0);
            run.root = Some(
                commands
                    .spawn((
                        Transform::IDENTITY,
                        Visibility::default(),
                        PendingPrefab {
                            path: path.clone(),
                            chain: Vec::new(),
                            root: RootPose::Keep,
                        },
                    ))
                    .id(),
            );
            run.current = Item {
                name: path.clone(),
                ..Default::default()
            };
            run.point = 0;
            run.enter(Phase::Loading, t);
        }
        Phase::Loading => {
            let elapsed = t - run.since;
            if settled || elapsed > LOAD_TIMEOUT_SECS {
                run.current.load_secs = f64::from(elapsed);
                run.current.failed = !settled;
                if settled {
                    run.enter(Phase::Warmup, t);
                } else {
                    warn!("bench: {} not loaded after {elapsed:.0}s", run.current.name);
                    end_item(&mut commands, &mut run, t);
                }
            }
        }
        Phase::Settling => {
            if settled || t - run.since > SETTLE_TIMEOUT_SECS {
                run.enter(Phase::Warmup, t);
            }
        }
        Phase::Warmup => {
            if run.phase_frames >= WARMUP_FRAMES {
                run.frames.clear();
                run.enter(Phase::Measure, t);
            }
        }
        Phase::Measure => {
            let dt = time.delta_secs();
            run.frames.push(dt);
            if t - run.since < bench.secs {
                return;
            }
            let point = Point {
                name: bench.points[run.point].name.clone(),
                frames: FrameStats::from_secs(&run.frames),
                gpu_ms: timings.spans().into_iter().collect(),
                counts: counts.snapshot(),
            };
            println!(
                "bench: {} @ {}: p50 {:.2} ms p99 {:.2} low1 {:.2} gpu {:.3} ms",
                run.current.name,
                point.name,
                point.frames.p50_ms,
                point.frames.p99_ms,
                point.frames.low1_ms,
                point.gpu_total()
            );
            run.current.points.push(point);
            run.point += 1;
            if run.point < bench.points.len() {
                place(run.point);
                run.enter(Phase::Settling, t);
            } else {
                end_item(&mut commands, &mut run, t);
            }
        }
        Phase::Done => {}
    }
}

fn end_item(commands: &mut Commands, run: &mut BenchRun, t: f32) {
    if let Some(root) = run.root.take() {
        commands.entity(root).despawn();
    }
    let item = std::mem::take(&mut run.current);
    run.report.items.push(item);
    run.item += 1;
    run.enter(Phase::Spawn, t);
}

fn finish(
    run: &mut BenchRun,
    window: &Query<&Window, With<PrimaryWindow>>,
    bench: &Bench,
    t: f32,
    exit: &mut MessageWriter<AppExit>,
) {
    if let Ok(w) = window.single() {
        run.report.width = w.resolution.physical_width();
        run.report.height = w.resolution.physical_height();
    }
    run.report.gpu_timings = run
        .report
        .items
        .iter()
        .flat_map(|i| &i.points)
        .any(|p| !p.gpu_ms.is_empty());
    run.phase = Phase::Done;
    match run.report.write(&bench.out) {
        Ok(()) => {
            println!(
                "bench: {} items written to {} at {t:.1}s",
                run.report.items.len(),
                bench.out.display()
            );
            exit.write(AppExit::Success);
        }
        Err(e) => {
            error!("bench: {e}");
            exit.write(AppExit::error());
        }
    }
}
