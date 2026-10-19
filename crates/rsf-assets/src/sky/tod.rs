//! TOD_Sky ("Time of Day" asset) settings as serialized on the client's sky component. Field
//! names follow the C# classes (TOD_*Parameters); semantics live in rsf-game's sky module.

use super::gradient::{Gradient, Rgba, color};
use crate::object::Value;

/// Reads scalars out of one nested parameter block.
pub(super) struct Block<'v, 'a>(pub Option<&'v Value<'a>>);

impl<'v, 'a> Block<'v, 'a> {
    pub fn of(v: &'v Value<'a>, key: &str) -> Self {
        Self(v.get(key))
    }
    pub fn get(&self, key: &str) -> Option<&'v Value<'a>> {
        self.0.and_then(|v| v.get(key))
    }
    pub fn f(&self, key: &str) -> f32 {
        self.get(key)
            .or_else(|| self.get(&format!("<{key}>k__BackingField")))
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32
    }
    pub fn i(&self, key: &str) -> i64 {
        self.get(key).and_then(Value::as_i64).unwrap_or(0)
    }
    pub fn gradient(&self, key: &str) -> Gradient {
        Gradient::read(self.get(key))
    }
    pub fn color(&self, key: &str) -> Rgba {
        color(self.get(key))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Atmosphere {
    pub rayleigh: f32,
    pub mie: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub directionality: f32,
    pub fogginess: f32,
    pub night_brightness: f32,
    pub night_contrast: f32,
}

impl Atmosphere {
    pub(super) fn read(b: &Block<'_, '_>) -> Self {
        Self {
            rayleigh: b.f("RayleighMultiplier"),
            mie: b.f("MieMultiplier"),
            brightness: b.f("Brightness"),
            contrast: b.f("Contrast"),
            directionality: b.f("Directionality"),
            fogginess: b.f("Fogginess"),
            night_brightness: b.f("NightBrightness"),
            night_contrast: b.f("NightContrast"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clouds {
    pub size: f32,
    pub opacity: f32,
    pub coverage: f32,
    pub sharpness: f32,
    pub coloring: f32,
    pub attenuation: f32,
    pub saturation: f32,
    pub scattering: f32,
    pub brightness: f32,
}

impl Clouds {
    pub(super) fn read(b: &Block<'_, '_>) -> Self {
        Self {
            size: b.f("Size"),
            opacity: b.f("Opacity"),
            coverage: b.f("Coverage"),
            sharpness: b.f("Sharpness"),
            coloring: b.f("Coloring"),
            attenuation: b.f("Attenuation"),
            saturation: b.f("Saturation"),
            scattering: b.f("Scattering"),
            brightness: b.f("Brightness"),
        }
    }
}

/// TOD_DayParameters / TOD_NightParameters; `body` is the sun colour by day, the moon by night.
#[derive(Debug, Clone, PartialEq)]
pub struct Phase {
    pub body: Gradient,
    pub body_red: Option<Gradient>,
    pub light: Gradient,
    pub ray: Gradient,
    pub sky: Gradient,
    pub cloud: Gradient,
    pub fog: Gradient,
    pub ambient: Gradient,
    pub light_intensity: f32,
    pub ambient_multiplier: f32,
    pub reflection_multiplier: f32,
    pub shadow_strength: f32,
}

impl Phase {
    fn read(b: &Block<'_, '_>, body: &str) -> Self {
        Self {
            body: b.gradient(body),
            body_red: b
                .get(&format!("{body}Red"))
                .map(|v| Gradient::read(Some(v))),
            light: b.gradient("LightColor"),
            ray: b.gradient("RayColor"),
            sky: b.gradient("SkyColor"),
            cloud: b.gradient("CloudColor"),
            fog: b.gradient("FogColor"),
            ambient: b.gradient("AmbientColor"),
            light_intensity: b.f("LightIntensity"),
            ambient_multiplier: b.f("AmbientMultiplier"),
            reflection_multiplier: b.f("ReflectionMultiplier"),
            shadow_strength: b.f("ShadowStrength"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub mesh_size: f32,
    pub mesh_size_red: f32,
    pub mesh_brightness: f32,
    pub mesh_contrast: f32,
    pub halo_brightness: f32,
    pub halo_size: f32,
    /// Moon: 0 opposite to the sun, 1 realistic orbit.
    pub position: i64,
}

impl Body {
    fn read(b: &Block<'_, '_>) -> Self {
        Self {
            mesh_size: b.f("MeshSize"),
            mesh_size_red: b.f("MeshSizeRed"),
            mesh_brightness: b.f("MeshBrightness"),
            mesh_contrast: b.f("MeshContrast"),
            halo_brightness: b.f("HaloBrightness"),
            halo_size: b.f("HaloSize"),
            position: b.i("Position"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TodSky {
    pub latitude: f32,
    pub longitude: f32,
    pub utc: f32,
    /// Cycle defaults: year, month, day, hour.
    pub date: (i32, u32, u32, f32),
    pub atmosphere: Atmosphere,
    pub clouds: Clouds,
    pub day: Phase,
    pub night: Phase,
    pub sun: Body,
    pub moon: Body,
    pub star_size: f32,
    pub star_brightness: f32,
    pub star_color: Rgba,
    /// Light.MinimumHeight: the light never sinks below this fraction of 90 degrees.
    pub light_min_height: f32,
    /// TOD_FogType: 0 none, 1 atmosphere, 2 directional, 3 gradient.
    pub fog_mode: i64,
    pub fog_height_bias: f32,
    /// TOD_AmbientType: 0 none, 1 colour, 2 gradient, 3 spherical.
    pub ambient_mode: i64,
    pub ambient_saturation: f32,
    pub reflection_mode: i64,
    /// TOD_SkyQualityType: 0 per vertex, 1 per pixel.
    pub sky_quality: i64,
    pub cloud_quality: i64,
}

impl TodSky {
    pub fn read(v: &Value<'_>) -> Self {
        let world = Block::of(v, "World");
        let cycle = Block::of(v, "Cycle");
        let stars = Block::of(v, "Stars");
        Self {
            latitude: world.f("Latitude"),
            longitude: world.f("Longitude"),
            utc: world.f("UTC"),
            date: (
                cycle.i("Year") as i32,
                cycle.i("Month") as u32,
                cycle.i("Day") as u32,
                cycle.f("Hour"),
            ),
            atmosphere: Atmosphere::read(&Block::of(v, "Atmosphere")),
            clouds: Clouds::read(&Block::of(v, "Clouds")),
            day: Phase::read(&Block::of(v, "Day"), "SunColor"),
            night: Phase::read(&Block::of(v, "Night"), "MoonColor"),
            sun: Body::read(&Block::of(v, "Sun")),
            moon: Body::read(&Block::of(v, "Moon")),
            star_size: stars.f("Size"),
            star_brightness: stars.f("Brightness"),
            star_color: stars.color("ColorScale"),
            light_min_height: Block::of(v, "Light").f("MinimumHeight"),
            fog_mode: Block::of(v, "Fog").i("Mode"),
            fog_height_bias: Block::of(v, "Fog").f("HeightBias"),
            ambient_mode: Block::of(v, "Ambient").i("Mode"),
            ambient_saturation: Block::of(v, "Ambient").f("Saturation"),
            reflection_mode: Block::of(v, "Reflection").i("Mode"),
            sky_quality: Block(Some(v)).i("SkyQuality"),
            cloud_quality: Block(Some(v)).i("CloudQuality"),
        }
    }
}
