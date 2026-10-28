//! `--fidelity <scenes.toml>`: renders a tools/fidelity scene file's viewpoints, one PNG per
//! scene in `--shot-dir`, with the preset's render settings. Offline (`--map`): the camera is
//! placed directly (map prefabs only, no network entities). Live (`--connect`): a server running
//! `+rsf.director` moves the player and we capture on its signal. docs/client/FIDELITY.md.

mod live;
mod offline;
pub mod passdump;
pub mod perturb;
pub mod pipelines;
pub mod ready;
pub mod capture_replay;
mod shot;
mod signals;
pub mod statedump;
pub mod sun;
mod watch;

use crate::view::spawn_camera_and_lights;
use bevy::camera::Exposure;
use bevy::camera_controller::free_camera::FreeCamera;
use bevy::prelude::*;
use bevy::render::view::{Msaa, Tonemapping};
use fidelity::meta::{FrameMeta, PlayerPose, Pose};
use fidelity::preset::{self, GameSettings};
use fidelity::scenes::{Run, Scene, SceneFile};
use perturb::Perturb;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use sun::{SunClock, apply_sun_clock};

#[derive(Resource, Debug, Clone)]
pub struct Fidelity {
    pub run: Run,
    pub scenes: Vec<Scene>,
    pub game: GameSettings,
    pub perturb: Perturb,
    pub out: PathBuf,
    /// Vertical FOV before perturbation: `--fov` when given, else the scene file's.
    pub fov: f32,
    pub fov_source: &'static str,
    /// `--dump-passes`: pass targets beside each frame (`passdump`).
    pub dump_passes: bool,
    /// `--dump-state <dir>`: our render state per frame as a state file (`statedump`).
    pub dump_state: Option<PathBuf>,
    /// `--signals` (offline): write the director's signal file (`signals`).
    pub signals: bool,
    /// `--watch` (offline): stay up and re-render on shader changes (`watch`).
    pub watch: bool,
    /// `--replay-capture`: the scenes' vanilla capture inputs (`capture_replay`).
    pub capture_replay: Option<std::sync::Arc<capture_replay::Captures>>,
}

/// Optional outputs and modes of a fidelity run.
#[derive(Debug, Clone, Default)]
pub struct Outputs {
    pub dump_passes: bool,
    pub dump_state: Option<PathBuf>,
    pub signals: bool,
    pub watch: bool,
    /// `--scenes a,b`: render only these scenes of the file.
    pub only: Option<String>,
    /// `--replay-capture`: the vanilla run whose runtime.json drives the scenes (`capture_replay`).
    pub capture_replay: Option<PathBuf>,
    /// `--settle-ms`: every scene's settle instead of the file's. The file's settle is sized for
    /// vanilla's easing; offline we only wait for exposure and the temporal history (readiness
    /// still gates loading and streaming).
    pub settle_ms: Option<u64>,
}

impl Fidelity {
    /// Where a scene's pass dump goes.
    pub fn pass_dir(&self, scene: &str) -> PathBuf {
        self.out.join("passes").join(scene)
    }

    /// The vertical FOV frames are rendered with.
    pub fn rendered_fov(&self) -> f32 {
        self.fov + self.perturb.fov
    }

    /// Writes `<scene>.json` beside the frame: configured FOV, size, our pose, the server's poses.
    pub fn write_frame_meta(&self, scene: &str, pose: Option<Pose>, server_poses: Vec<PlayerPose>) {
        // The configured FOV, not `rendered_fov`: a perturbation stands in for a bug, which
        // compare must detect rather than compensate.
        let m = FrameMeta {
            source: "rsf-game".into(),
            fov_v: Some(self.fov),
            fov_source: self.fov_source.into(),
            width: self.run.width,
            height: self.run.height,
            pose,
            server_poses,
        };
        if let Err(e) = fidelity::meta::write(&self.out, scene, &m) {
            warn!("fidelity: {scene}.json: {e}");
        }
    }
}

/// Reads the scene file and its preset; creates the output directory. `fov` (`--fov`) wins over
/// the scene file's, since Rust's FOV is the player's own setting.
pub fn load_fidelity(
    scenes_path: &Path,
    presets: &Path,
    perturb: Perturb,
    out: PathBuf,
    fov: Option<f32>,
    outputs: Outputs,
) -> Result<Fidelity, String> {
    let file = SceneFile::load(scenes_path)?;
    let presets = preset::load(presets)?;
    let game = preset::pick(&presets, &file.run.preset)?.game.clone();
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut scenes = file.resolve();
    if let Some(only) = &outputs.only {
        let names: Vec<&str> = only.split(',').map(str::trim).collect();
        if let Some(missing) = names.iter().find(|n| !scenes.iter().any(|s| s.name == **n)) {
            return Err(format!("--scenes: no scene {missing} in {}", scenes_path.display()));
        }
        scenes.retain(|s| names.contains(&s.name.as_str()));
    }
    if let Some(ms) = outputs.settle_ms {
        scenes.iter_mut().for_each(|s| s.settle_ms = ms);
    }
    let mut f = Fidelity {
        scenes,
        fov: fov.unwrap_or(file.run.fov),
        fov_source: if fov.is_some() { "--fov" } else { "scene file" },
        run: file.run,
        game,
        perturb,
        out,
        dump_passes: outputs.dump_passes,
        dump_state: outputs.dump_state.clone(),
        signals: outputs.signals,
        watch: outputs.watch,
        capture_replay: None,
    };
    if let Some(run) = &outputs.capture_replay {
        f.capture_replay = Some(std::sync::Arc::new(capture_replay::load(run, &mut f)?));
    }
    Ok(f)
}

/// The day of year of a scene's date.
pub fn day_of_year(date: [u32; 3]) -> u32 {
    fidelity::clock::day_of_year(fidelity::clock::to_binary(date, 0.0, 0))
}

pub struct FidelityPlugin {
    fidelity: Mutex<Option<Fidelity>>,
    live: bool,
}

impl FidelityPlugin {
    pub fn new(fidelity: Fidelity, live: bool) -> Self {
        Self {
            fidelity: Mutex::new(Some(fidelity)),
            live,
        }
    }
}

impl Plugin for FidelityPlugin {
    fn build(&self, app: &mut App) {
        let Some(f) = self.fidelity.lock().ok().and_then(|mut f| f.take()) else {
            return;
        };
        if f.game.post {
            warn!(
                "preset {} wants post-processing; rsf-game has none, rendering without",
                f.run.preset
            );
        }
        pipelines::add_pipeline_tracking(app);
        if f.dump_passes {
            app.add_plugins(passdump::PassDumpPlugin);
        }
        if f.signals && self.live {
            warn!("--signals is for offline runs; the live director writes the signal file");
        }
        if f.watch {
            app.add_plugins(crate::shader_reload::ShaderReloadPlugin);
            if self.live {
                warn!("--watch reruns offline scenes only; live captures follow the director");
            }
        }
        let first = &f.scenes[0];
        app.insert_resource(SunClock {
            hours: first.time,
            day_of_year: day_of_year(first.date),
        })
        .insert_resource(f)
        .add_systems(
            Startup,
            (
                configure_fidelity_camera.after(spawn_camera_and_lights),
                pin_animation_clock,
            ),
        )
        .add_systems(Update, apply_sun_clock);
        if self.live {
            live::add_live_capture(app);
        } else {
            offline::add_offline_scenes(app);
        }
        let replay = app.world().resource::<Fidelity>().capture_replay.clone();
        match replay {
            Some(_) if self.live => warn!("--replay-capture is offline only; ignored with --connect"),
            Some(r) => capture_replay::add(app, r),
            None => {}
        }
    }
}

/// Freezes `Time<Virtual>` (the default `Time`, and bevy's shader `globals.time`) at 0, so ocean
/// waves, foam and grass wind show the same instant in every frame whatever the load time was.
/// Frame pacing, settle and exposure adaptation stay on `Time<Real>`.
pub fn pin_animation_clock(mut time: ResMut<Time<Virtual>>) {
    time.pause();
}

/// FOV, MSAA, tonemapping and exposure from the run and preset; no fly controls.
fn configure_fidelity_camera(
    mut commands: Commands,
    f: Res<Fidelity>,
    mut cams: Query<(Entity, &mut Projection), With<Camera3d>>,
) {
    for (e, mut proj) in &mut cams {
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = f.rendered_fov().to_radians();
        }
        let mut ec = commands.entity(e);
        ec.remove::<FreeCamera>().insert((
            Msaa::from_samples(f.game.msaa),
            Exposure {
                ev100: Exposure::EV100_BLENDER - f.perturb.exposure.log2(),
            },
        ));
        if !f.game.tonemapping {
            ec.insert(Tonemapping::None);
        }
    }
}
