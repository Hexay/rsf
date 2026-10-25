//! `--bench <scene>`: Facepunch's client benchmark scenes (`BuildPlayer-*Benchmark` in
//! maps.bundle), read from the install and run with no server. Each run writes one JSON report
//! (`tools/bench` schema; `bench compare` diffs two). See docs/client/BENCH.md.

mod monument;
mod run;

use crate::assets::AssetDb;
use crate::fidelity_mode::sun::{SceneWeather, SunClock, apply_sun_clock};
use crate::view::spawn_camera_and_lights;
use bevy::camera_controller::free_camera::FreeCamera;
use bevy::prelude::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const SCENES: &[&str] = &["monument"];

#[derive(Debug, Clone, Default)]
pub struct BenchArgs {
    pub scene: Option<String>,
    /// Seconds measured per camera point; default: the scene's own.
    pub secs: Option<f32>,
    /// Only items whose path contains this.
    pub only: Option<String>,
    /// Only these camera points (comma-separated names, e.g. `10m,250m`).
    pub points: Option<String>,
    pub out: Option<PathBuf>,
}

/// A camera point: Unity name and Bevy pose.
#[derive(Debug, Clone)]
pub struct Point {
    pub name: String,
    pub camera: Transform,
}

/// A loaded benchmark scene.
#[derive(Resource, Debug, Clone)]
pub struct Bench {
    pub scene: String,
    /// Prefab paths spawned one at a time at the origin.
    pub items: Vec<String>,
    pub points: Vec<Point>,
    pub secs: f32,
    pub clock: SunClock,
    pub out: PathBuf,
}

/// The scene and the terrain it stands on (a map built from the scene's TerrainMeta).
pub fn load(db: &AssetDb, args: &BenchArgs) -> Result<(Bench, Arc<rustmap_format::Map>), String> {
    let scene = args.scene.as_deref().unwrap_or_default();
    let (mut bench, map) = match scene {
        "monument" => monument::load(db, args)?,
        other => return Err(format!("--bench {other}: scenes are {}", SCENES.join(", "))),
    };
    if bench.items.is_empty() {
        return Err(format!("--bench {scene}: nothing matches --bench-only"));
    }
    if let Some(want) = &args.points {
        let names: Vec<&str> = bench.points.iter().map(|p| p.name.as_str()).collect();
        let all = names.join(", ");
        bench
            .points
            .retain(|p| want.split(',').any(|w| w.trim() == p.name));
        if bench.points.is_empty() {
            return Err(format!("--bench-points {want}: the scene's points are {all}"));
        }
    }
    if let Some(s) = args.secs {
        bench.secs = s;
    }
    bench.out = args
        .out
        .clone()
        .unwrap_or_else(|| default_out(scene, run::unix_now()));
    Ok((bench, map))
}

/// Report path when `--bench-out` is absent: `out/bench/<build>/<scene>-<unix secs>.json`.
fn default_out(scene: &str, started: u64) -> PathBuf {
    let build = rsf_assets::install::client_build().unwrap_or_else(|| "unknown".into());
    PathBuf::from(format!("out/bench/{build}/{scene}-{started}.json"))
}

pub struct BenchPlugin(Mutex<Option<Bench>>);

impl BenchPlugin {
    pub fn new(bench: Bench) -> Self {
        Self(Mutex::new(Some(bench)))
    }
}

impl Plugin for BenchPlugin {
    fn build(&self, app: &mut App) {
        let Some(bench) = self.0.lock().ok().and_then(|mut b| b.take()) else {
            return;
        };
        crate::fidelity_mode::pipelines::add_pipeline_tracking(app);
        // Bevy's default caps an unfocused window at 60 Hz: measured frames would be the cap.
        app.insert_resource(bevy::winit::WinitSettings::continuous())
            .insert_resource(bench.clock)
            .insert_resource(clear_weather())
            .insert_resource(run::BenchRun::new(&bench))
            .insert_resource(bench)
            .add_systems(
                Startup,
                (
                    take_camera.after(spawn_camera_and_lights),
                    crate::fidelity_mode::pin_animation_clock,
                ),
            )
            .add_systems(
                Update,
                (apply_sun_clock, run::run_bench.after(crate::perf::track_frames)),
            );
    }
}

/// Every weather override pinned and every random chance 0 except clear, as fidelity scenes do.
fn clear_weather() -> SceneWeather {
    let pinned = [
        ("rain", "0"),
        ("fog", "0"),
        ("wind", "0"),
        ("thunder", "0"),
        ("rainbow", "0"),
        ("cloud_coverage", "0"),
        ("clear_chance", "1"),
        ("dust_chance", "0"),
        ("fog_chance", "0"),
        ("overcast_chance", "0"),
        ("storm_chance", "0"),
        ("rain_chance", "0"),
    ];
    SceneWeather(
        pinned
            .iter()
            .map(|(k, v)| (format!("weather.{k}"), v.to_string()))
            .collect(),
    )
}

/// The run moves the camera; no fly controls.
fn take_camera(mut commands: Commands, cams: Query<Entity, With<Camera3d>>) {
    for e in &cams {
        commands.entity(e).remove::<FreeCamera>();
    }
}
