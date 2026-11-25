//! Rust's volumetric clouds (VolumeClouds) on our own compute pipelines: the faded weather
//! presets' cloud configs and the scene component's settings (`rsf_assets::sky::clouds`), the
//! noise volumes from the player's install, ports of the client's compute kernels
//! (`rust_clouds_*.wesl`) and the TOD Scattering composite in the sky dome
//! (`sky::cloud_composite`). As vanilla, the march covers one texel per 4x4 block per frame and
//! an upscale reprojects the rest (`temporal`). docs/client/SKY.md § Volumetric clouds.

mod camera;
mod composite;
mod dump;
pub mod globals;
mod images;
mod render;
mod scroll;
mod shaders;
mod temporal;
mod uniform;
mod weather_params;

pub use globals::Globals;

use crate::assets::AssetDb;
use crate::fidelity_mode::sun::{SceneEngineTime, SceneWeather};
use crate::net::entities::EntityFeed;
use crate::sky::clock::SkyClock;
use crate::sky::{SkyAssets, SkyNow};
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use rsf_assets::sky::clouds::{CloudConfig, CloudData};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Weather and cirrus maps (the kernels' texel size is 1/512; the client's are 512x512).
pub const WEATHER_SIZE: u32 = 512;
/// The client's "Volume Clouds Shadow Map" and far-field scattering sizes.
pub const SHADOW_SIZE: u32 = 256;
pub const FAR_FIELD_SIZE: u32 = 128;
/// The march's `_StepCount` / `_StepCountLow` the vanilla client uploaded in the 2026-10-25
/// runtime trace (QualityLevel Low: 64/64; High/Ultra would be 100/64).
pub const STEP_COUNT: i32 = 64;
pub const STEP_COUNT_LOW: i32 = 64;
/// The client's shadow-map pass `_StepCount` (docs/archive/il2cpp/clouds.md).
pub const SHADOW_STEPS: i32 = 8;

/// One end of the weather fade: its preset's configs and colour-scale overrides.
#[derive(Clone)]
pub struct CloudSettings {
    pub config: CloudConfig,
    pub cirrus: CloudConfig,
    pub component: Arc<BTreeMap<String, f32>>,
    pub sun_override: f32,
    pub moon_override: f32,
}

impl CloudSettings {
    pub fn component(&self, k: &str) -> f32 {
        self.component.get(k).copied().unwrap_or(0.0)
    }
}

/// Climate's fade: previous and target settings, their weather seeds, WeatherStateBlend.
pub struct CloudSchedule {
    pub prev: CloudSettings,
    pub target: CloudSettings,
    pub prev_seed: u32,
    pub target_seed: u32,
    pub blend: f32,
    /// `weather.vclouds_sun/moon_color_scale` (-1 = none), applied after the lerp.
    pub sun_convar: f32,
    pub moon_convar: f32,
}

#[derive(Resource)]
struct CloudAssets(Arc<CloudData>);

/// This frame's cloud globals (vanilla names), for the fidelity pass dump's inputs.json.
#[derive(Resource, Default, Clone)]
pub struct CloudGlobals(pub Globals);

pub struct CloudsPlugin {
    pub seed: u32,
}

#[derive(Resource)]
struct CloudSeed(u32);

impl Plugin for CloudsPlugin {
    fn build(&self, app: &mut App) {
        shaders::insert(&mut app.world_mut().resource_mut::<Assets<Shader>>());
        app.insert_resource(CloudSeed(self.seed))
            .init_resource::<CloudGlobals>()
            .add_plugins(ExtractResourcePlugin::<render::CloudGpu>::default())
            .add_systems(Startup, load_clouds)
            .add_systems(
                Update,
                (images::fit_images, update_clouds, composite::update_material, dump::dump)
                    .chain()
                    .after(super::dome::update_material),
            );
        render::add_render_systems(app);
    }
}

fn load_clouds(mut commands: Commands, db: Res<AssetDb>, mut images: ResMut<Assets<Image>>) {
    let data = match rsf_assets::sky::clouds::load(db.res) {
        Ok(d) => d,
        Err(e) => {
            warn!("clouds: no VolumeClouds data ({e}); no clouds");
            return;
        }
    };
    match images::load_images(db.res, &data, &mut images) {
        Ok(set) => commands.insert_resource(set),
        Err(e) => {
            warn!("clouds: noise textures ({e}); no clouds");
            return;
        }
    }
    info!("clouds: {} configs, {} cirrus, {} presets", data.configs.len(), data.cirrus.len(), data.presets.len());
    commands.insert_resource(CloudAssets(Arc::new(data)));
}

/// port: Climate.GetPresetVCloudConfigs: per array, one xorshift32 step of the preset's weather
/// seed mod the length; Climate's defaults when the preset lists none.
fn settings(data: &CloudData, preset: &str, seed: u32) -> Option<CloudSettings> {
    let p = data.presets.iter().find(|p| p.preset == preset);
    let mut x = seed;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    let pick = |own: Option<&Vec<usize>>, defaults: &[usize], all: &[CloudConfig]| {
        let list = own.filter(|v| !v.is_empty()).map_or(defaults, Vec::as_slice);
        list.get((x as usize).checked_rem(list.len())?)
            .and_then(|&i| all.get(i))
            .cloned()
    };
    Some(CloudSettings {
        config: pick(p.map(|p| &p.configs), &data.default_configs, &data.configs)?,
        cirrus: pick(p.map(|p| &p.cirrus), &data.default_cirrus, &data.cirrus)?,
        component: Arc::new(data.component.clone()),
        sun_override: p.map_or(-1.0, |p| p.sun_color_scale),
        moon_override: p.map_or(-1.0, |p| p.moon_color_scale),
    })
}

fn schedule(data: &CloudData, sky: &SkyAssets, ticks: i64, seed: u32, vars: &HashMap<String, String>) -> Option<CloudSchedule> {
    let (a, b, blend) = super::weather::schedule(&sky.0.presets, ticks, seed, vars)?;
    Some(CloudSchedule {
        prev: settings(data, &a.preset.name, a.seed)?,
        target: settings(data, &b.preset.name, b.seed)?,
        prev_seed: a.seed,
        target_seed: b.seed,
        blend,
        sun_convar: convar(vars, "weather.vclouds_sun_color_scale"),
        moon_convar: convar(vars, "weather.vclouds_moon_color_scale"),
    })
}

fn convar(vars: &HashMap<String, String>, key: &str) -> f32 {
    vars.get(key).and_then(|v| v.trim().parse().ok()).unwrap_or(-1.0)
}

/// Weather maps are regenerated only when what they depend on changes.
fn weather_key(s: &CloudSchedule) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&s.prev.config.name, &s.target.config.name, &s.prev.cirrus.name, &s.target.cirrus.name).hash(&mut h);
    (s.prev_seed, s.target_seed, s.blend.to_bits()).hash(&mut h);
    h.finish()
}

/// The server feed, else the offline scene's weather and engine time.
type ServerInputs<'w> = (Option<Res<'w, EntityFeed>>, Option<Res<'w, SceneWeather>>, Option<Res<'w, SceneEngineTime>>);

#[expect(clippy::too_many_arguments, reason = "per-frame system with many inputs")]
fn update_clouds(
    mut commands: Commands,
    data: Option<Res<CloudAssets>>,
    sky: Option<Res<SkyAssets>>,
    now: Option<Res<SkyNow>>,
    (clock, seed, time, real): (Res<SkyClock>, Res<CloudSeed>, Res<Time>, Res<Time<Real>>),
    (feed, scene_weather, pin): ServerInputs,
    imgs: Option<Res<images::CloudImageSet>>,
    cams: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    mut scroll: Local<scroll::ScrollState>,
    mut history: Local<Option<temporal::Temporal>>,
    mut out: ResMut<CloudGlobals>,
) {
    let (Some(data), Some(sky), Some(now), Some(imgs)) = (data, sky, now, imgs) else { return };
    let Ok((t, Projection::Perspective(p))) = cams.single() else { return };
    let empty = HashMap::new();
    let vars = match (&feed, &scene_weather) {
        (Some(f), _) => &f.convars,
        (None, Some(w)) => &w.0,
        (None, None) => &empty,
    };
    let Some(sch) = schedule(&data.0, &sky, clock.ticks, seed.0, vars) else { return };
    let wind = [0, 1].map(|i| {
        let (a, b) = (sch.prev.config.wind_vector[i], sch.target.config.wind_vector[i]);
        a + (b - a) * sch.blend
    });
    let clocks = (real.elapsed_secs(), time.elapsed_secs());
    let scroll = scroll.advance(feed.as_deref(), pin.map(|p| p.0), clocks, wind);
    let cam = camera::UnityCamera::new(t, p.fov, p.aspect_ratio);
    let full = imgs.full;
    let frame = history.get_or_insert_with(|| temporal::Temporal::new(seed.0)).frame(full, cam.view_proj);
    let g = globals::evaluate(&sch, &now.frame, &cam, ((full.x, full.y), &frame), time.elapsed_secs(), scroll);
    commands.insert_resource(render::CloudGpu {
        clouds: uniform::clouds(&g, cam.pos.to_array(), cam.clip_to_world(), SHADOW_STEPS),
        tod: uniform::tod(&now.frame),
        maps: ["", "prev:", "cirrus:", "cirrus_prev:"].map(|p| uniform::weather(&g, p)),
        lerp_t: sch.blend,
        weather_key: weather_key(&sch),
        images: imgs.handles.clone(),
        ambient: imgs.ambient.clone(),
        upscale: uniform::upscale(&g, cam.proj),
        size: imgs.size,
        full,
    });
    out.0 = g;
}
