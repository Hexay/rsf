//! Our equivalents of vanilla's C# graphics state, under the vanilla type and field names:
//! `TOD_Sky` (properties as TOD exposes them; zeniths in degrees, colours gamma as TOD holds
//! them), `Climate`, `QualitySettings`, `Camera`, `RenderSettings` and the TOD directional `Light`.

use crate::fidelity_mode::sun::SunClock;
use crate::sky::state::SkyFrame;
use fidelity::state::Light;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub type Fields = BTreeMap<String, Value>;

fn rgba(c: [f32; 3]) -> Value {
    json!([c[0], c[1], c[2], 1.0])
}

fn dir(d: [f32; 3]) -> Value {
    json!([d[0], d[1], d[2]])
}

fn fields(pairs: Vec<(&str, Value)>) -> Fields {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

pub fn tod_sky(f: &SkyFrame, clock: &SunClock) -> Fields {
    let sc = &f.scatter;
    let c = &f.clouds;
    fields(vec![
        ("Cycle.Hour", json!(clock.hours)),
        ("rsf:DayOfYear", json!(clock.day_of_year)),
        ("LerpValue", json!(f.lerp)),
        ("IsDay", json!(f.lerp > 0.1)),
        ("SunZenith", json!(f.celestial.sun_zenith.to_degrees())),
        ("MoonZenith", json!(f.celestial.moon_zenith.to_degrees())),
        ("SunDirection", dir(f.sun_dir)),
        ("MoonDirection", dir(f.moon_dir)),
        ("LightDirection", dir(f.light_dir)),
        ("LightColor", rgba(f.light_color)),
        ("LightIntensity", json!(f.light_intensity)),
        ("AmbientColor", rgba(f.ambient_color)),
        ("FogColor", rgba(f.fog_color)),
        ("CloudColor", rgba(f.cloud_color)),
        ("SunSkyColor", rgba(sc.sun_sky)),
        ("MoonSkyColor", rgba(sc.moon_sky)),
        ("GroundColor", rgba(sc.ground)),
        ("SunMeshColor", rgba(f.sun_mesh_color)),
        ("MoonHaloColor", rgba(sc.moon_halo)),
        ("Atmosphere.Fogginess", json!(sc.fogginess)),
        ("Atmosphere.Brightness", json!(sc.brightness)),
        ("Atmosphere.Contrast", json!(sc.contrast)),
        ("Night.Brightness", json!(sc.night_brightness)),
        ("Night.Contrast", json!(sc.night_contrast)),
        ("Clouds.Size", json!(c.size)),
        ("Clouds.Opacity", json!(c.opacity)),
        ("Clouds.Coverage", json!(c.coverage)),
        ("Clouds.Sharpness", json!(c.sharpness)),
        ("Clouds.Coloring", json!(c.coloring)),
        ("Clouds.Attenuation", json!(c.attenuation)),
        ("Clouds.Saturation", json!(c.saturation)),
        ("Clouds.Scattering", json!(c.scattering)),
        ("Clouds.Brightness", json!(c.brightness)),
    ])
}

/// TOD's ambient (Color mode) and reflection settings as RenderSettings holds them.
pub fn render_settings(f: &SkyFrame) -> Fields {
    fields(vec![
        ("ambientSkyColor", rgba(f.ambient_color)),
        ("ambientIntensity", json!(f.ambient_intensity)),
        ("reflectionIntensity", json!(f.reflection_intensity)),
    ])
}

/// Climate's weather fade (the cloud schedule's blend = `_LerpT`).
pub fn climate(weather_blend: f32) -> Fields {
    fields(vec![("WeatherStateBlend", json!(weather_blend))])
}

pub struct QualityState {
    pub shadow_distance: Option<f32>,
    pub shadow_cascades: Option<usize>,
    pub msaa: u32,
}

pub fn quality(q: &QualityState) -> Fields {
    let mut v = vec![("antiAliasing", json!(if q.msaa > 1 { q.msaa } else { 0 }))];
    if let Some(d) = q.shadow_distance {
        v.push(("shadowDistance", json!(d)));
    }
    if let Some(n) = q.shadow_cascades {
        v.push(("shadowCascades", json!(n)));
    }
    fields(v)
}

/// Unity space: position, rotation (x, y, z, w), vertical FOV in degrees.
pub struct CameraState {
    pub fov_v: f32,
    pub near: f32,
    pub far: f32,
    pub aspect: f32,
    pub size: [u32; 2],
    pub position: [f32; 3],
    pub rotation: [f32; 4],
}

pub fn camera(c: &CameraState) -> Fields {
    fields(vec![
        ("fieldOfView", json!(c.fov_v)),
        ("nearClipPlane", json!(c.near)),
        // Bevy renders reversed-Z with an infinite far plane; this is the sky dome's.
        ("farClipPlane", json!(c.far)),
        ("aspect", json!(c.aspect)),
        ("pixelWidth", json!(c.size[0])),
        ("pixelHeight", json!(c.size[1])),
        ("transform.position", dir(c.position)),
        ("transform.rotation", json!(c.rotation)),
    ])
}

/// TOD's directional light as Unity's Light holds it (gamma colour, TOD intensity); our Bevy
/// illuminance rides along as `rsf:illuminance`.
pub fn sun_light(f: &SkyFrame, rotation: [f32; 4], illuminance: f32) -> Light {
    Light {
        name: "rsf:Sun".into(),
        ty: "Directional".into(),
        fields: fields(vec![
            ("color", rgba(f.light_color)),
            ("intensity", json!(f.light_intensity)),
            ("rotation", json!(rotation)),
            ("shadowStrength", json!(f.shadow_strength)),
            ("rsf:illuminance", json!(illuminance)),
        ]),
    }
}
