//! Offline scenes: for each scene place the camera at its eye, set the sun, wait until loading
//! is idle, streaming settled and the settle time passed, save the frame, go on; exit after the
//! last.

use super::ready::Readiness;
use super::sun::SunClock;
use super::{Fidelity, day_of_year};
use crate::convert;
use crate::terrain::WorldMap;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use fidelity::meta::Pose;
use fidelity::scenes::Scene;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Resource, Default)]
struct SceneLoop {
    index: usize,
    placed_at: Option<f32>,
    /// Set by the screenshot observer once the file is written.
    shot: Option<Arc<AtomicBool>>,
}

pub fn add_offline_scenes(app: &mut App) {
    app.init_resource::<SceneLoop>()
        .add_systems(Update, run_offline_scenes.after(crate::perf::track_frames));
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
    world: Option<Res<WorldMap>>,
    readiness: Readiness,
    mut camera: Query<&mut Transform, With<Camera3d>>,
    mut exit: MessageWriter<AppExit>,
) {
    let t = time.elapsed_secs();
    if let Some(done) = &sl.shot {
        if !done.load(Ordering::SeqCst) {
            return;
        }
        sl.shot = None;
        sl.index += 1;
        sl.placed_at = None;
    }
    let Some(scene) = f.scenes.get(sl.index) else {
        println!(
            "fidelity: {} scenes written to {}",
            f.scenes.len(),
            f.out.display()
        );
        exit.write(AppExit::Success);
        sl.shot = Some(Arc::new(AtomicBool::new(false)));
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
        info!("fidelity: scene {} placed", scene.name);
        sl.placed_at = Some(t);
        return;
    };
    if t - placed < scene.settle_ms as f32 / 1000.0 || !readiness.ready() {
        return;
    }
    let pose = Pose {
        pos: scene_feet(scene, &world),
        yaw: scene.yaw,
        pitch: scene.pitch,
    };
    f.write_frame_meta(&scene.name, Some(pose), Vec::new());
    let path = f.out.join(format!("{}.png", scene.name));
    let done = Arc::new(AtomicBool::new(false));
    sl.shot = Some(done.clone());
    let mut save = save_to_disk(path.clone());
    let name = scene.name.clone();
    commands
        .spawn(Screenshot::primary_window())
        .observe(move |shot: On<ScreenshotCaptured>| {
            save(shot);
            println!("fidelity: {name} -> {}", path.display());
            done.store(true, Ordering::SeqCst);
        });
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
