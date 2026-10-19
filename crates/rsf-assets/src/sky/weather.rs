//! Rust's `WeatherPreset` ScriptableObjects and the `Climate` component (weather chances, preset
//! list, per-biome fog parameters), read generically.

use super::gradient::Rgba;
use super::tod::{Atmosphere, Block, Clouds};
use crate::object::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct WeatherPreset {
    pub name: String,
    /// WeatherPresetType: 0 clear, 1 overcast, 2 storm, 3 dust, 4 fog, 5 rain, 6 cinematic.
    pub kind: i64,
    pub wind: f32,
    pub rain: f32,
    pub thunder: f32,
    pub rainbow: f32,
    pub atmosphere: Atmosphere,
    pub clouds: Clouds,
    pub ambient_light_multiplier: f32,
    pub directional_light_multiplier: f32,
    pub reflection_multiplier: f32,
    pub sun_mesh_brightness_multiplier: f32,
    pub moon_mesh_brightness_multiplier: f32,
    pub fog_multiplier: f32,
    pub atmosphere_fog_height_falloff: f32,
    pub atmosphere_fog_ramp_start: f32,
    pub atmosphere_fog_ramp_end: f32,
}

impl WeatherPreset {
    pub fn read(v: &Value<'_>) -> Self {
        let b = Block(Some(v));
        Self {
            name: v
                .get("m_Name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            kind: b.i("Type"),
            wind: b.f("Wind"),
            rain: b.f("Rain"),
            thunder: b.f("Thunder"),
            rainbow: b.f("Rainbow"),
            atmosphere: Atmosphere::read(&Block::of(v, "Atmosphere")),
            clouds: Clouds::read(&Block::of(v, "Clouds")),
            ambient_light_multiplier: b.f("AmbientLightMultiplier"),
            directional_light_multiplier: b.f("DirectionalLightMultiplier"),
            reflection_multiplier: b.f("ReflectionMultiplier"),
            sun_mesh_brightness_multiplier: b.f("SunMeshBrightnessMultiplier"),
            moon_mesh_brightness_multiplier: b.f("MoonMeshBrightnessMultiplier"),
            fog_multiplier: b.f("FogMultiplier"),
            atmosphere_fog_height_falloff: b.f("AtmosphereFogHeightFalloff"),
            atmosphere_fog_ramp_start: b.f("AtmosphereFogRampStartDistance"),
            atmosphere_fog_ramp_end: b.f("AtmosphereFogRampEndDistance"),
        }
    }
}

/// Climate.Value4: one value per part of the day.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Four<T> {
    pub dawn: T,
    pub noon: T,
    pub dusk: T,
    pub night: T,
}

fn four_f(b: &Block<'_, '_>, key: &str) -> Four<f32> {
    let f = Block(b.get(key));
    Four {
        dawn: f.f("Dawn"),
        noon: f.f("Noon"),
        dusk: f.f("Dusk"),
        night: f.f("Night"),
    }
}

fn four_c(b: &Block<'_, '_>, key: &str) -> Four<Rgba> {
    let f = Block(b.get(key));
    Four {
        dawn: f.color("Dawn"),
        noon: f.color("Noon"),
        dusk: f.color("Dusk"),
        night: f.color("Night"),
    }
}

/// Climate.ClimateParameters for one biome.
#[derive(Debug, Clone, PartialEq)]
pub struct BiomeClimate {
    pub aerial_density: Four<f32>,
    pub fog_density: Four<f32>,
    pub fog_color: Four<Rgba>,
    pub fog_ambient_intensity: Four<f32>,
    pub fog_ambient_saturation: Four<f32>,
    pub fog_light_boost: Four<f32>,
    pub fog_height_falloff: f32,
}

impl BiomeClimate {
    fn read(b: &Block<'_, '_>) -> Self {
        Self {
            aerial_density: four_f(b, "AerialDensity"),
            fog_density: four_f(b, "FogDensity"),
            fog_color: four_c(b, "FogColorGrad"),
            fog_ambient_intensity: four_f(b, "FogAmbientIntensity"),
            fog_ambient_saturation: four_f(b, "FogAmbientSaturation"),
            fog_light_boost: four_f(b, "FogLightBoost"),
            fog_height_falloff: b.f("FogHeightFalloff"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Climate {
    /// Clear, dust, fog, overcast, storm, rain chances (Climate.WeatherParameters).
    pub chances: [f32; 6],
    pub arid: BiomeClimate,
    pub temperate: BiomeClimate,
    pub tundra: BiomeClimate,
    pub arctic: BiomeClimate,
    pub jungle: BiomeClimate,
}

impl Climate {
    pub fn read(v: &Value<'_>) -> Self {
        let w = Block::of(v, "Weather");
        Self {
            chances: [
                "ClearChance",
                "DustChance",
                "FogChance",
                "OvercastChance",
                "StormChance",
                "RainChance",
            ]
            .map(|k| w.f(k)),
            arid: BiomeClimate::read(&Block::of(v, "Arid")),
            temperate: BiomeClimate::read(&Block::of(v, "Temperate")),
            tundra: BiomeClimate::read(&Block::of(v, "Tundra")),
            arctic: BiomeClimate::read(&Block::of(v, "Arctic")),
            jungle: BiomeClimate::read(&Block::of(v, "Jungle")),
        }
    }
}
