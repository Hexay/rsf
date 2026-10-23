//! `--fidelity <scenes.toml>`: renders a tools/fidelity scene file's viewpoints, one PNG per
//! scene in `--shot-dir`, with the preset's render settings. Offline (`--map`): the camera is
//! placed directly (map prefabs only, no network entities). Live (`--connect`): a server running
//! `+rsf.director` moves the player and we capture on its signal. docs/client/FIDELITY.md.

mod live;
mod offline;
pub mod perturb;
mod ready;
mod shot;
pub mod sun;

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
}

impl Fidelity {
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
    scenes: &Path,
    presets: &Path,
    perturb: Perturb,
    out: PathBuf,
    fov: Option<f32>,
) -> Result<Fidelity, String> {
    let file = SceneFile::load(scenes)?;
    let presets = preset::load(presets)?;
    let game = preset::pick(&presets, &file.run.preset)?.game.clone();
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(Fidelity {
        scenes: file.resolve(),
        fov: fov.unwrap_or(file.run.fov),
        fov_source: if fov.is_some() { "--fov" } else { "scene file" },
        run: file.run,
        game,
        perturb,
        out,
    })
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
        let first = &f.scenes[0];
        app.insert_resource(SunClock {
            hours: first.time,
            day_of_year: day_of_year(first.date),
        })
        .insert_resource(f)
        .add_systems(
            Startup,
            configure_fidelity_camera.after(spawn_camera_and_lights),
        )
        .add_systems(Update, apply_sun_clock);
        if self.live {
            live::add_live_capture(app);
        } else {
            offline::add_offline_scenes(app);
        }
    }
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
