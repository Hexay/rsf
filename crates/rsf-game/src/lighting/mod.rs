//! Applies the evaluated sky (`crate::sky::SkyNow`) to Bevy: the TOD directional light, Rust's
//! flat ambient, the sky reflection cubemap, and the Rust Render Pipeline's post chain (auto
//! exposure, grading, Hable curve) from the scene's post Volumes. docs/client/SKY.md.
//!
//! Units: Unity radiance x `UNITY_TO_BEVY` = Bevy's pre-exposure radiance, so at Bevy's default
//! camera exposure (`Exposure::EV100_BLENDER`) the HDR target holds Unity's values.

pub mod biome_post;
pub mod envlight;
pub mod exposure;
pub mod grade;
pub mod hable;
pub mod metering;
pub mod post;

use crate::sky::{SkyAssets, SkyNow, envmap};
use crate::view::Sun;
use bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin;
use bevy::light::{EnvironmentMapLight, GlobalAmbientLight};
use bevy::prelude::*;
use exposure::AutoExposure;
use grade::PostSettings;
use post::RustPost;

/// 1 / Bevy's exposure at EV100_BLENDER.
pub const UNITY_TO_BEVY: f32 = 998.12; // 1.2 * 2^9.7
/// Re-render the reflection cubemap when the sun has moved this much (radians).
const ENV_REFRESH_ANGLE: f32 = 0.005;

/// Unity's Mathf.GammaToLinearSpace: sRGB below 1, pow 2.2 above.
pub fn gamma_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else if v < 1.0 {
        ((v + 0.055) / 1.055).powf(2.4)
    } else {
        v.powf(2.2)
    }
}

/// The directional light in Unity's built-in convention (Lambert without 1/pi); RRP's deferred
/// PS (Lambert / pi) gets pi x this. RRP's light = Unity's finalColor (`lightsUseLinearIntensity`
/// off: GammaToLinearSpace(colour x intensity)) / GammaToLinearSpace(intensity) x intensity
/// (`_LightColor.w`), i.e. linear intensity. Captures: `_LightColor0` = (51.5, 47.7, 44.5, 6) at
/// clear noon, which this reproduces from intensity 6 (tundra noon's fog floor, `sky::climate`).
pub fn sun_linear(f: &crate::sky::state::SkyFrame) -> [f32; 3] {
    let i = f.light_intensity;
    let k = i / gamma_to_linear(i).max(1e-5) / std::f32::consts::PI;
    f.light_color.map(|c| gamma_to_linear(c * i) * k)
}

/// TOD's flat ambient (Ambient mode Color) as linear Unity radiance: RRP's flat SH is
/// `ambientSkyColor.linear x ambientIntensity` (IndirectLighting.UpdateAmbientProbe).
pub fn ambient_linear(f: &crate::sky::state::SkyFrame) -> [f32; 3] {
    crate::sky::state::to_linear(f.ambient_color).map(|v| v * f.ambient_intensity)
}

/// The current sky reflection cubemap (box-filtered mips, `envmap::FACE` px, Bevy axes).
#[derive(Resource, Clone)]
pub struct SkyReflection(pub Handle<Image>);

pub struct LightingPlugin;

impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        post::insert_post_shader(&mut app.world_mut().resource_mut::<Assets<Shader>>());
        app.add_plugins((
            FullscreenMaterialPlugin::<RustPost>::default(),
            metering::MeteringPlugin,
        ))
            .add_systems(
                Update,
                (
                    setup_post,
                    biome_post::follow_biome.after(setup_post),
                    apply_light,
                    apply_reflections,
                    exposure::update_exposure,
                )
                    .after(crate::sky::dome::update_material)
                    // fidelity's fixed-model sun writes the same light; ours wins.
                    .after(crate::fidelity_mode::sun::apply_sun_clock),
            );
    }
}

/// Once the sky data is in: post settings from the Volumes, the post pass on the camera.
fn setup_post(
    mut commands: Commands,
    sky: Option<Res<SkyAssets>>,
    ae: Option<Res<AutoExposure>>,
    cams: Query<Entity, (With<Camera3d>, Without<RustPost>)>,
) {
    let Some(sky) = sky else { return };
    let settings = match &ae {
        Some(ae) => ae.settings.clone(),
        None => {
            let s = PostSettings::from_volumes(&sky.0.volumes);
            commands.insert_resource(AutoExposure::new(s.clone()));
            s
        }
    };
    let e = ae.map_or(1.0, |a| a.exposure);
    for cam in &cams {
        commands.entity(cam).insert((
            RustPost::new(&settings, e),
            bevy::camera::Hdr,
            bevy::render::view::Tonemapping::None,
        ));
    }
}

fn apply_light(
    now: Option<Res<SkyNow>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun: Query<(&mut Transform, &mut DirectionalLight), With<Sun>>,
) {
    let Some(now) = now.filter(|n| n.is_changed()) else {
        return;
    };
    let f = &now.frame;
    let lin = sun_linear(f);
    let peak = lin.iter().copied().fold(0.0f32, f32::max);
    for (mut t, mut light) in &mut sun {
        let d = f.light_dir;
        let towards = Vec3::new(d[0], d[1], -d[2]);
        *t = Transform::from_translation(towards).looking_at(Vec3::ZERO, Vec3::Y);
        // Bevy's Lambert divides by pi where Unity's does not.
        light.illuminance = std::f32::consts::PI * peak * UNITY_TO_BEVY;
        light.color = if peak > 0.0 {
            Color::linear_rgb(lin[0] / peak, lin[1] / peak, lin[2] / peak)
        } else {
            Color::BLACK
        };
    }
    let a = ambient_linear(f);
    let peak = a.iter().copied().fold(1e-6f32, f32::max);
    ambient.color = Color::linear_rgb(a[0] / peak, a[1] / peak, a[2] / peak);
    ambient.brightness = peak * UNITY_TO_BEVY;
}

/// Rebuilds the sky reflection cubemap when the sun has moved or the weather changed.
fn apply_reflections(
    mut commands: Commands,
    now: Option<Res<SkyNow>>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<Option<crate::sky::state::SkyFrame>>,
    cams: Query<Entity, With<Camera3d>>,
) {
    let Some(now) = now else { return };
    let f = &now.frame;
    let moved = last.as_ref().is_none_or(|l| {
        let d: f32 = (0..3).map(|i| (l.sun_dir[i] - f.sun_dir[i]).abs()).sum();
        d > ENV_REFRESH_ANGLE
            || l.scatter.k != f.scatter.k
            || l.scatter.fogginess != f.scatter.fogginess
            || l.reflection_intensity != f.reflection_intensity
    });
    if !moved {
        return;
    }
    *last = Some(f.clone());
    let texels = envmap::texels(f);
    let specular = images.add(envlight::specular(&texels));
    let diffuse = images.add(envlight::diffuse(&texels));
    commands.insert_resource(SkyReflection(specular.clone()));
    for cam in &cams {
        commands
            .entity(cam)
            .remove::<bevy::light::GeneratedEnvironmentMapLight>()
            .insert(EnvironmentMapLight {
                diffuse_map: diffuse.clone(),
                specular_map: specular.clone(),
                intensity: UNITY_TO_BEVY * gamma_to_linear(f.reflection_intensity),
                ..default()
            });
    }
}
