//! `--replay-capture <run>[/<scene>]` (offline): renders the scene file's scenes with a vanilla
//! RenderDoc capture's inputs (`<run>/runtime.json`) instead of the director pose and our own
//! clock and adaptation: camera, sky/light/ambient globals, auto exposure, grading, animation
//! time. docs/client/FIDELITY.md § Capture replay.

pub mod camera;
mod capture;
mod post;
mod sky;

use super::offline::SceneLoop;
use super::{Fidelity, Outputs};
use crate::lighting::exposure::AutoExposure;
use crate::lighting::post::RustPost;
use crate::sky::SkyNow;
use crate::sky::state::SkyFrame;
use bevy::prelude::*;
use camera::CapturedCamera;
use capture::SceneValues;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug)]
pub struct ReplayScene {
    pub values: SceneValues,
    pub camera: CapturedCamera,
}

/// Every replayed scene of a run, by scene name.
#[derive(Debug)]
pub struct Captures(HashMap<String, Arc<ReplayScene>>);

/// The scene being rendered and its capture.
#[derive(Resource)]
pub struct Replay {
    captures: Arc<Captures>,
    active: Option<(String, Arc<ReplayScene>)>,
}

/// The run directory (holding runtime.json) and the scene a `<run>/<scene>` or
/// `<run>/export/<scene>` path names.
fn locate(path: &Path) -> Result<(PathBuf, Option<String>), String> {
    let scene = path.file_name().map(|n| n.to_string_lossy().into_owned());
    for (up, run) in path.ancestors().take(3).enumerate() {
        if run.join("runtime.json").is_file() {
            return Ok((run.to_path_buf(), scene.filter(|_| up > 0)));
        }
    }
    Err(format!("--replay-capture: no runtime.json in {} or its parents", path.display()))
}

/// `--replay-capture`: the run's scene file unless `--fidelity` names one, its scene unless
/// `--scenes` does.
pub fn set_cli(path: &str, outputs: &mut Outputs, scenes: &mut Option<PathBuf>) -> Result<(), String> {
    let (run, scene) = locate(Path::new(path))?;
    scenes.get_or_insert_with(|| run.join("scenes.toml"));
    if outputs.only.is_none() {
        outputs.only = scene;
    }
    outputs.capture_replay = Some(run);
    Ok(())
}

/// Reads the run's captures for `f`'s scenes; frame size and FOV become the capture's.
pub fn load(run: &Path, f: &mut Fidelity) -> Result<Captures, String> {
    let mut all = capture::load(&run.join("runtime.json"))?;
    let mut out = HashMap::new();
    for s in &f.scenes {
        let values = all
            .remove(&s.name)
            .ok_or_else(|| format!("{}: no capture of scene {}", run.display(), s.name))?;
        let camera = CapturedCamera::from_values(&values, f.fov.to_radians())
            .map_err(|e| format!("{} {}: {e}", run.display(), s.name))?;
        out.insert(s.name.clone(), Arc::new(ReplayScene { values, camera }));
    }
    if let Some(c) = f.scenes.first().and_then(|s| out.get(&s.name)).map(|r| r.camera) {
        if let Some([w, h]) = c.size {
            (f.run.width, f.run.height) = (w, h);
        }
        f.fov = c.fov.to_degrees();
        f.fov_source = "capture";
    }
    Ok(Captures(out))
}

pub fn add(app: &mut App, captures: Arc<Captures>) {
    app.insert_resource(Replay {
        captures,
        active: None,
    })
    .add_systems(
        Update,
        (
            follow_scene,
            apply_camera.after(follow_scene),
            apply_post
                .after(follow_scene)
                .after(crate::lighting::exposure::update_exposure)
                .after(crate::lighting::biome_post::follow_biome),
        ),
    );
}

/// Our sky frame with the active capture's globals (`sky::evaluate_sky`).
pub fn override_sky(replay: Option<&Replay>, frame: &mut SkyFrame) {
    if let Some((_, r)) = replay.and_then(|r| r.active.as_ref()) {
        sky::apply(&r.values, frame);
    }
}

/// Animation time = the capture's `_Time.y`, still paused (`pin_animation_clock`).
fn set_animation_clock(time: &mut Time<Virtual>, secs: f32) {
    let mut t = Time::<Virtual>::default();
    t.advance_to(Duration::from_secs_f32(secs.max(0.0)));
    t.pause();
    *time = t;
}

fn follow_scene(
    f: Res<Fidelity>,
    sl: Res<SceneLoop>,
    now: Option<Res<SkyNow>>,
    mut replay: ResMut<Replay>,
    mut time: ResMut<Time<Virtual>>,
) {
    let Some(name) = f.scenes.get(sl.index()).map(|s| &s.name) else { return };
    // Activation waits for the sky data, so the log below lists what the sky really took.
    let Some(now) = now.filter(|_| replay.active.as_ref().is_none_or(|(n, _)| n != name)) else {
        return;
    };
    let Some(r) = replay.captures.0.get(name).cloned() else { return };
    let t = r.values.get("_Time").map(|t| t[1]);
    if let Some(t) = t {
        set_animation_clock(&mut time, t);
    }
    let c = &r.camera;
    let sky = sky::apply(&r.values, &mut now.frame.clone());
    let grading = post::apply_grading(&r.values, &mut RustPost::default());
    println!(
        "replay: {name}: eye (bevy axes) {:.3} fov {:.3} near {} far {} (ours kept) size {:?}; exposure {:?}; \
         time {t:?}; sky {:?}; post {grading:?}",
        c.transform.translation,
        c.fov.to_degrees(),
        c.near,
        c.far,
        c.size,
        r.values.auto_exposure,
        sky,
    );
    replay.active = Some((name.clone(), r));
}

fn apply_camera(replay: Res<Replay>, mut cams: Query<(&mut Transform, &mut Projection), With<Camera3d>>) {
    let Some((_, r)) = &replay.active else { return };
    let c = &r.camera;
    for (mut t, mut proj) in &mut cams {
        t.set_if_neq(c.transform);
        if let Projection::Perspective(p) = &*proj
            && (p.fov != c.fov || p.near != c.near)
            && let Projection::Perspective(p) = &mut *proj
        {
            p.fov = c.fov;
            p.near = c.near;
        }
    }
}

fn apply_post(
    replay: Res<Replay>,
    ae: Option<ResMut<AutoExposure>>,
    mut cams: Query<&mut RustPost, With<Camera3d>>,
) {
    let Some((_, r)) = &replay.active else { return };
    let exposure = r.values.auto_exposure;
    if let (Some(mut ae), Some(e)) = (ae, exposure)
        && ae.exposure != e
    {
        ae.exposure = e;
    }
    for mut p in &mut cams {
        let mut next = *p;
        post::apply_grading(&r.values, &mut next);
        if let Some(e) = exposure {
            next.exposure.x = e;
        }
        if post_differs(&next, &p) {
            *p = next;
        }
    }
}

/// `RustPost` has no PartialEq; compare its vectors.
fn post_differs(a: &RustPost, b: &RustPost) -> bool {
    let v = |p: &RustPost| {
        [
            p.exposure, p.wb_lms, p.lift, p.inv_gamma, p.gain, p.curve, p.toe_a, p.toe_b, p.mid_a, p.mid_b,
            p.shoulder_a, p.shoulder_b,
        ]
    };
    v(a) != v(b)
}
