//! Offline scenes: for each scene place the camera at its eye, set the sun, wait until loading
//! is idle, streaming settled and the settle time passed, save the frame (and the pass dump),
//! hold the scene for the run's `hold_ms` when writing signals, go on; exit after the last.

use super::passdump::{FrameInputs, PassDump, SceneDraws, write_inputs};
use super::ready::Readiness;
use super::shot::Grab;
use super::signals::OfflineSignals;
use super::statedump::StateDump;
use super::sun::{SceneEngineTime, SceneWeather, SunClock};
use super::{Fidelity, day_of_year};
use crate::convert;
use crate::terrain::WorldMap;
use bevy::prelude::*;
use fidelity::meta::Pose;
use fidelity::scenes::Scene;
use fidelity::signal::Event;

#[derive(Resource, Default)]
pub(super) struct SceneLoop {
    index: usize,
    placed_at: Option<f32>,
    shot: Option<Grab>,
    hold_until: f32,
    pub finished: bool,
    /// Completed passes over the scene list (`--watch` starts more).
    pub runs: u32,
}

impl SceneLoop {
    /// The scene being placed or rendered (past the last when done).
    pub(super) fn index(&self) -> usize {
        self.index
    }

    /// Starts another pass over every scene (`watch`).
    pub fn restart(&mut self) {
        *self = Self {
            runs: self.runs,
            ..Self::default()
        };
    }

    /// Scene settle time: a rerun's assets, LODs and exposure are already in place, so only the
    /// pipeline recompile and a little exposure adaptation remain.
    fn settle_secs(&self, scene: &Scene) -> f32 {
        let ms = if self.runs > 0 {
            scene.settle_ms.min(super::watch::RERUN_SETTLE_MS)
        } else {
            scene.settle_ms
        };
        ms as f32 / 1000.0
    }
}

pub fn add_offline_scenes(app: &mut App) {
    let f = app.world().resource::<Fidelity>();
    let signals = OfflineSignals::new(f.signals, &f.run.signal_file);
    let watch = f.watch;
    app.init_resource::<SceneLoop>()
        .init_resource::<SceneWeather>()
        .insert_resource(signals)
        .add_systems(Update, run_offline_scenes.after(crate::perf::track_frames));
    if watch {
        super::watch::add_watch(app);
    }
}

/// The scene's feet in Unity space, on the terrain when its y is unset.
fn scene_feet(s: &Scene, world: &WorldMap) -> [f32; 3] {
    let [x, y, z] = s.pos;
    let y = if y.is_nan() {
        world.heights.mesh_height(x, z)
    } else {
        y
    };
    [x, y, z]
}

/// Eye (feet plus eye height, plus the perturbation's sideways offset) and rotation of a scene,
/// in Bevy space.
fn scene_camera(s: &Scene, world: &WorldMap, side: f32) -> Transform {
    let [x, feet, z] = scene_feet(s, world);
    let eye = [x, feet + rsf_client::movement::EYE_HEIGHT, z];
    let rotation = convert::euler_degrees([s.pitch, s.yaw, 0.0]);
    let at = Vec3::from_array(convert::position(eye)) + rotation * Vec3::X * side;
    Transform::from_translation(at).with_rotation(rotation)
}

#[allow(clippy::too_many_arguments)]
fn run_offline_scenes(
    mut commands: Commands,
    time: Res<Time<Real>>,
    f: Res<Fidelity>,
    mut sl: ResMut<SceneLoop>,
    mut clock: ResMut<SunClock>,
    mut weather: ResMut<SceneWeather>,
    mut signals: ResMut<OfflineSignals>,
    world: Option<Res<WorldMap>>,
    readiness: Readiness,
    (dump, state): (Option<Res<PassDump>>, StateDump),
    inputs: FrameInputs,
    draws: SceneDraws,
    perf: Res<crate::perf::Perf>,
    timings: crate::gpu_timings::Timings,
    mut camera: Query<&mut Transform, With<Camera3d>>,
    mut exit: MessageWriter<AppExit>,
) {
    let t = time.elapsed_secs();
    if sl.finished {
        return;
    }
    if let Some(shot) = &mut sl.shot {
        let dumping = dump.as_ref().is_some_and(|d| d.busy());
        if !shot.poll(&mut commands, t) || dumping || t < sl.hold_until {
            return;
        }
        sl.shot = None;
        sl.index += 1;
        sl.placed_at = None;
    }
    let Some(scene) = f.scenes.get(sl.index) else {
        // A frame debugger may still be writing the last capture: hold once more before exiting.
        if signals.enabled() && sl.hold_until < t && sl.index == f.scenes.len() {
            signals.emit(Event::Done, "", 0);
            sl.hold_until = t + f.run.hold_ms as f32 / 1000.0;
            sl.index += 1;
            return;
        }
        if t < sl.hold_until {
            return;
        }
        sl.runs += 1;
        sl.finished = true;
        println!(
            "fidelity: {} scenes written to {} (run {})",
            f.scenes.len(),
            f.out.display(),
            sl.runs
        );
        if f.watch {
            super::watch::write_stamp(&f.out, sl.runs);
        } else {
            exit.write(AppExit::Success);
        }
        return;
    };
    let Some(world) = world else { return };
    let Some(placed) = sl.placed_at else {
        if let Ok(mut cam) = camera.single_mut() {
            *cam = scene_camera(scene, &world, f.perturb.cam);
        }
        let want = SunClock {
            hours: scene.time,
            day_of_year: day_of_year(scene.date),
        };
        if *clock != want {
            *clock = want;
        }
        weather.set_if_neq(SceneWeather::of(scene));
        commands.insert_resource(SceneEngineTime(scene.engine_time));
        info!("fidelity: scene {} placed", scene.name);
        signals.emit(Event::Scene, &scene.name, 0);
        sl.placed_at = Some(t);
        return;
    };
    if t - placed < sl.settle_secs(scene) || !readiness.ready() {
        return;
    }
    let pose = Pose {
        pos: scene_feet(scene, &world),
        yaw: scene.yaw,
        pitch: scene.pitch,
    };
    f.write_frame_meta(&scene.name, Some(pose), Vec::new());
    let (mean, p50, n) = perf.recent_ms(120);
    println!("fidelity: {} frame mean {mean:.2} ms p50 {p50:.2} (last {n} frames)", scene.name);
    let gpu = timings.line();
    if !gpu.is_empty() {
        println!("fidelity: {} gpu ms: {gpu}", scene.name);
    }
    if let Some(d) = &dump {
        let dir = f.pass_dir(&scene.name);
        write_inputs(&dir, &inputs, &clock);
        draws.write(&dir);
        d.request(dir);
    }
    state.write(&scene.name, &inputs, &clock);
    signals.emit(Event::Capture, &scene.name, f.run.hold_ms);
    if signals.enabled() {
        sl.hold_until = t + f.run.hold_ms as f32 / 1000.0;
    }
    let path = f.out.join(format!("{}.png", scene.name));
    sl.shot = Some(Grab::send(&mut commands, path, t));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_matches_unity_forward() {
        let r = convert::euler_degrees([10.0, 90.0, 0.0]);
        let fwd = r * Vec3::NEG_Z;
        let unity = fidelity::angles::forward(90.0, 10.0);
        let want = Vec3::from_array(convert::position(unity));
        assert!(fwd.distance(want) < 1e-4, "{fwd} vs {want}");
    }
}
