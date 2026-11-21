//! `ConVar.Weather` getters over `Climate.WeatherOverrides`' fog, ocean and volume-cloud fields;
//! see `weather_convars.rs`.

use rsf_farm::climate_state::Climate;

use super::weather_convars::overrides;

/// port: ConVar.Weather.get_ocean_scale
#[crate::probe::hit]
pub fn ocean_scale(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.ocean_scale)
}

/// port: ConVar.Weather.get_biome_fog_distance_curve
#[crate::probe::hit]
pub fn biome_fog_distance_curve(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.biome_fog_distance_curve)
}

/// port: ConVar.Weather.get_biome_fog_ambient_saturation_mult
#[crate::probe::hit]
pub fn biome_fog_ambient_saturation_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.biome_fog_ambient_saturation_mult)
}

/// port: ConVar.Weather.get_atmosphere_fog_height_falloff
#[crate::probe::hit]
pub fn atmosphere_fog_height_falloff(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.atmosphere_fog_height_falloff)
}

/// port: ConVar.Weather.get_atmosphere_fog_ramp_start_distance
#[crate::probe::hit]
pub fn atmosphere_fog_ramp_start_distance(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.atmosphere_fog_ramp_start_distance)
}

/// port: ConVar.Weather.get_atmosphere_fog_ramp_end_distance
#[crate::probe::hit]
pub fn atmosphere_fog_ramp_end_distance(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.atmosphere_fog_ramp_end_distance)
}

/// port: ConVar.Weather.get_vclouds_sun_color_scale
#[crate::probe::hit]
pub fn vclouds_sun_color_scale(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.volume_clouds_sun_color_scale)
}

/// port: ConVar.Weather.get_vclouds_moon_color_scale
#[crate::probe::hit]
pub fn vclouds_moon_color_scale(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.volume_clouds_moon_color_scale)
}

/// port: ConVar.Weather.get_arid_fog_ambient_intensity_mult
#[crate::probe::hit]
pub fn arid_fog_ambient_intensity_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.arid_fog_mults.ambient_intensity_mult)
}

/// port: ConVar.Weather.get_arid_fog_light_boost_mult
#[crate::probe::hit]
pub fn arid_fog_light_boost_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.arid_fog_mults.light_boost_mult)
}

/// port: ConVar.Weather.get_arid_fog_ramp_start
#[crate::probe::hit]
pub fn arid_fog_ramp_start(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.arid_fog_mults.fog_ramp_start_dist)
}

/// port: ConVar.Weather.get_arid_fog_ramp_end
#[crate::probe::hit]
pub fn arid_fog_ramp_end(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.arid_fog_mults.fog_ramp_end_dist)
}

/// port: ConVar.Weather.get_temperate_fog_ambient_intensity_mult
#[crate::probe::hit]
pub fn temperate_fog_ambient_intensity_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.temperate_fog_mults.ambient_intensity_mult)
}

/// port: ConVar.Weather.get_temperate_fog_light_boost_mult
#[crate::probe::hit]
pub fn temperate_fog_light_boost_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.temperate_fog_mults.light_boost_mult)
}

/// port: ConVar.Weather.get_temperate_fog_ramp_start
#[crate::probe::hit]
pub fn temperate_fog_ramp_start(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.temperate_fog_mults.fog_ramp_start_dist)
}

/// port: ConVar.Weather.get_temperate_fog_ramp_end
#[crate::probe::hit]
pub fn temperate_fog_ramp_end(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.temperate_fog_mults.fog_ramp_end_dist)
}

/// port: ConVar.Weather.get_tundra_fog_ambient_intensity_mult
#[crate::probe::hit]
pub fn tundra_fog_ambient_intensity_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.tundra_fog_mults.ambient_intensity_mult)
}

/// port: ConVar.Weather.get_tundra_fog_light_boost_mult
#[crate::probe::hit]
pub fn tundra_fog_light_boost_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.tundra_fog_mults.light_boost_mult)
}

/// port: ConVar.Weather.get_tundra_fog_ramp_start
#[crate::probe::hit]
pub fn tundra_fog_ramp_start(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.tundra_fog_mults.fog_ramp_start_dist)
}

/// port: ConVar.Weather.get_tundra_fog_ramp_end
#[crate::probe::hit]
pub fn tundra_fog_ramp_end(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.tundra_fog_mults.fog_ramp_end_dist)
}

/// port: ConVar.Weather.get_arctic_fog_ambient_intensity_mult
#[crate::probe::hit]
pub fn arctic_fog_ambient_intensity_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.arctic_fog_mults.ambient_intensity_mult)
}

/// port: ConVar.Weather.get_arctic_fog_light_boost_mult
#[crate::probe::hit]
pub fn arctic_fog_light_boost_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.arctic_fog_mults.light_boost_mult)
}

/// port: ConVar.Weather.get_arctic_fog_ramp_start
#[crate::probe::hit]
pub fn arctic_fog_ramp_start(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.arctic_fog_mults.fog_ramp_start_dist)
}

/// port: ConVar.Weather.get_arctic_fog_ramp_end
#[crate::probe::hit]
pub fn arctic_fog_ramp_end(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.arctic_fog_mults.fog_ramp_end_dist)
}

/// port: ConVar.Weather.get_jungle_fog_ambient_intensity_mult
#[crate::probe::hit]
pub fn jungle_fog_ambient_intensity_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.jungle_fog_mults.ambient_intensity_mult)
}

/// port: ConVar.Weather.get_jungle_fog_light_boost_mult
#[crate::probe::hit]
pub fn jungle_fog_light_boost_mult(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.jungle_fog_mults.light_boost_mult)
}

/// port: ConVar.Weather.get_jungle_fog_ramp_start
#[crate::probe::hit]
pub fn jungle_fog_ramp_start(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.jungle_fog_mults.fog_ramp_start_dist)
}

/// port: ConVar.Weather.get_jungle_fog_ramp_end
#[crate::probe::hit]
pub fn jungle_fog_ramp_end(c: Option<&Climate>) -> f32 {
    overrides(c, |p| p.jungle_fog_mults.fog_ramp_end_dist)
}
