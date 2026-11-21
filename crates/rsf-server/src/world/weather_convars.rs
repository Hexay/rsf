//! `ConVar.Weather`'s replicated property getters (ConVar/Weather.cs:29-1230): each reads
//! `SingletonComponent<Climate>.Instance` (`None` here = no instance → the `[ReplicatedVar]`
//! default). Chances come from `Climate.Weather`, the rest from `Climate.WeatherOverrides`.
//! Breadth pass: unwired; the live server serves these from `ReplicatedVars` strings.
//! Biome fog and the remaining getters: `weather_convars_fog.rs`.

use rsf_farm::climate_state::Climate;
use rsf_farm::weather_preset::WeatherPreset;

/// The getters' shared shape: an override field, or -1 without a Climate.
pub(crate) fn overrides(c: Option<&Climate>, f: impl Fn(&WeatherPreset) -> f32) -> f32 {
    c.map_or(-1.0, |c| f(c.weather_overrides()))
}

/// port: ConVar.Weather.get_clear_chance
#[crate::probe::hit]
pub fn clear_chance(c: Option<&Climate>) -> f32 {
    c.map_or(1.0, |c| c.weather.clear_chance)
}

/// port: ConVar.Weather.get_dust_chance
#[crate::probe::hit]
pub fn dust_chance(c: Option<&Climate>) -> f32 {
    c.map_or(0.0, |c| c.weather.dust_chance)
}

/// port: ConVar.Weather.get_fog_chance
#[crate::probe::hit]
pub fn fog_chance(c: Option<&Climate>) -> f32 {
    c.map_or(0.0, |c| c.weather.fog_chance)
}

/// port: ConVar.Weather.get_overcast_chance
#[crate::probe::hit]
pub fn overcast_chance(c: Option<&Climate>) -> f32 {
    c.map_or(0.0, |c| c.weather.overcast_chance)
}

/// port: ConVar.Weather.get_storm_chance
#[crate::probe::hit]
pub fn storm_chance(c: Option<&Climate>) -> f32 {
    c.map_or(0.0, |c| c.weather.storm_chance)
}

/// port: ConVar.Weather.get_rain_chance
#[crate::probe::hit]
pub fn rain_chance(c: Option<&Climate>) -> f32 {
    c.map_or(0.0, |c| c.weather.rain_chance)
}

/// port: ConVar.Weather.get_rain
#[crate::probe::hit]
pub fn rain(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.rain)
}

/// port: ConVar.Weather.get_wind
#[crate::probe::hit]
pub fn wind(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.wind)
}

/// port: ConVar.Weather.get_thunder
#[crate::probe::hit]
pub fn thunder(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.thunder)
}

/// port: ConVar.Weather.get_rainbow
#[crate::probe::hit]
pub fn rainbow(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.rainbow)
}

/// port: ConVar.Weather.get_fog
#[crate::probe::hit]
pub fn fog(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.atmosphere.fogginess)
}

/// port: ConVar.Weather.get_atmosphere_rayleigh
#[crate::probe::hit]
pub fn atmosphere_rayleigh(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.atmosphere.rayleigh_multiplier)
}

/// port: ConVar.Weather.get_atmosphere_mie
#[crate::probe::hit]
pub fn atmosphere_mie(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.atmosphere.mie_multiplier)
}

/// port: ConVar.Weather.get_atmosphere_brightness
#[crate::probe::hit]
pub fn atmosphere_brightness(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.atmosphere.brightness)
}

/// port: ConVar.Weather.get_atmosphere_contrast
#[crate::probe::hit]
pub fn atmosphere_contrast(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.atmosphere.contrast)
}

/// port: ConVar.Weather.get_atmosphere_directionality
#[crate::probe::hit]
pub fn atmosphere_directionality(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.atmosphere.directionality)
}

/// port: ConVar.Weather.get_cloud_size
#[crate::probe::hit]
pub fn cloud_size(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.clouds.size)
}

/// port: ConVar.Weather.get_cloud_opacity
#[crate::probe::hit]
pub fn cloud_opacity(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.clouds.opacity)
}

/// port: ConVar.Weather.get_cloud_coverage
#[crate::probe::hit]
pub fn cloud_coverage(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.clouds.coverage)
}

/// port: ConVar.Weather.get_cloud_sharpness
#[crate::probe::hit]
pub fn cloud_sharpness(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.clouds.sharpness)
}

/// port: ConVar.Weather.get_cloud_coloring
#[crate::probe::hit]
pub fn cloud_coloring(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.clouds.coloring)
}

/// port: ConVar.Weather.get_cloud_attenuation
#[crate::probe::hit]
pub fn cloud_attenuation(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.clouds.attenuation)
}

/// port: ConVar.Weather.get_cloud_saturation
#[crate::probe::hit]
pub fn cloud_saturation(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.clouds.saturation)
}

/// port: ConVar.Weather.get_cloud_scattering
#[crate::probe::hit]
pub fn cloud_scattering(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.clouds.scattering)
}

/// port: ConVar.Weather.get_cloud_brightness
#[crate::probe::hit]
pub fn cloud_brightness(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.clouds.brightness)
}

/// port: ConVar.Weather.get_cloud_config
#[crate::probe::hit]
pub fn cloud_config(c: Option<&Climate>) -> i32 {
    c.map_or(-1, |c| c.weather_overrides().override_cloud_config)
}

/// port: ConVar.Weather.get_ambient_light_multiplier
#[crate::probe::hit]
pub fn ambient_light_multiplier(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.ambient_light_multiplier)
}

/// port: ConVar.Weather.get_directional_light_multiplier
#[crate::probe::hit]
pub fn directional_light_multiplier(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.directional_light_multiplier)
}

/// port: ConVar.Weather.get_reflection_multiplier
#[crate::probe::hit]
pub fn reflection_multiplier(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.reflection_multiplier)
}

/// port: ConVar.Weather.get_sun_mesh_brightness_multiplier
#[crate::probe::hit]
pub fn sun_mesh_brightness_multiplier(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.sun_mesh_brightness_multiplier)
}

/// port: ConVar.Weather.get_moon_mesh_brightness_multiplier
#[crate::probe::hit]
pub fn moon_mesh_brightness_multiplier(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.moon_mesh_brightness_multiplier)
}

/// port: ConVar.Weather.get_fog_multiplier
#[crate::probe::hit]
pub fn fog_multiplier(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.fog_multiplier)
}
