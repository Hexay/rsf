//! `SingletonComponent<Climate>.Instance` as a port's `Option<&Climate>`: None when the vector's static
//! `Climate.Instance` is null, else the scalar fields it recorded under `Climate.Instance.` (`Weather`'s
//! chances, `WeatherOverrides`' preset). A recorded field with no slot here can't run.

use rsf_farm::climate_state::{Climate, WeatherParameters};
use rsf_farm::weather_preset::{BiomeFogMults, WeatherPreset};
use rsf_vectors::format::f32_of;
use rsf_vectors::reason;

use super::{Cx, FromProbe};

const PREFIX: &str = "Climate.Instance";

fn chance<'a>(w: &'a mut WeatherParameters, f: &str) -> Option<&'a mut f32> {
    Some(match f {
        "ClearChance" => &mut w.clear_chance,
        "DustChance" => &mut w.dust_chance,
        "FogChance" => &mut w.fog_chance,
        "OvercastChance" => &mut w.overcast_chance,
        "StormChance" => &mut w.storm_chance,
        "RainChance" => &mut w.rain_chance,
        _ => return None,
    })
}

fn fog<'a>(m: &'a mut BiomeFogMults, f: &str) -> Option<&'a mut f32> {
    Some(match f {
        "AmbientIntensityMult" => &mut m.ambient_intensity_mult,
        "LightBoostMult" => &mut m.light_boost_mult,
        "FogRampStartDist" => &mut m.fog_ramp_start_dist,
        "FogRampEndDist" => &mut m.fog_ramp_end_dist,
        _ => return None,
    })
}

/// `WeatherPreset`'s float at vanilla path `f` (`Wind`, `Atmosphere.MieMultiplier`, `AridFogMults.LightBoostMult`).
fn preset<'a>(p: &'a mut WeatherPreset, f: &str) -> Option<&'a mut f32> {
    if let Some((head, rest)) = f.split_once('.') {
        let (a, c) = (&mut p.atmosphere, &mut p.clouds);
        return match head {
            "AridFogMults" => fog(&mut p.arid_fog_mults, rest),
            "TemperateFogMults" => fog(&mut p.temperate_fog_mults, rest),
            "TundraFogMults" => fog(&mut p.tundra_fog_mults, rest),
            "ArcticFogMults" => fog(&mut p.arctic_fog_mults, rest),
            "JungleFogMults" => fog(&mut p.jungle_fog_mults, rest),
            "Atmosphere" => Some(match rest {
                "RayleighMultiplier" => &mut a.rayleigh_multiplier,
                "MieMultiplier" => &mut a.mie_multiplier,
                "Brightness" => &mut a.brightness,
                "Contrast" => &mut a.contrast,
                "Directionality" => &mut a.directionality,
                "Fogginess" => &mut a.fogginess,
                "NightContrast" => &mut a.night_contrast,
                "NightBrightness" => &mut a.night_brightness,
                _ => return None,
            }),
            "Clouds" => Some(match rest {
                "Size" => &mut c.size,
                "Opacity" => &mut c.opacity,
                "Coverage" => &mut c.coverage,
                "Sharpness" => &mut c.sharpness,
                "Coloring" => &mut c.coloring,
                "Attenuation" => &mut c.attenuation,
                "Saturation" => &mut c.saturation,
                "Scattering" => &mut c.scattering,
                "Brightness" => &mut c.brightness,
                _ => return None,
            }),
            _ => None,
        };
    }
    Some(match f {
        "Wind" => &mut p.wind,
        "Rain" => &mut p.rain,
        "Thunder" => &mut p.thunder,
        "Rainbow" => &mut p.rainbow,
        "AmbientLightMultiplier" => &mut p.ambient_light_multiplier,
        "DirectionalLightMultiplier" => &mut p.directional_light_multiplier,
        "ReflectionMultiplier" => &mut p.reflection_multiplier,
        "SunMeshBrightnessMultiplier" => &mut p.sun_mesh_brightness_multiplier,
        "MoonMeshBrightnessMultiplier" => &mut p.moon_mesh_brightness_multiplier,
        "FogMultiplier" => &mut p.fog_multiplier,
        "BiomeFogDistanceCurve" => &mut p.biome_fog_distance_curve,
        "BiomeFogAmbientSaturationMult" => &mut p.biome_fog_ambient_saturation_mult,
        "AtmosphereFogHeightFalloff" => &mut p.atmosphere_fog_height_falloff,
        "AtmosphereFogRampStartDistance" => &mut p.atmosphere_fog_ramp_start_distance,
        "AtmosphereFogRampEndDistance" => &mut p.atmosphere_fog_ramp_end_distance,
        "OceanScale" => &mut p.ocean_scale,
        "VolumeCloudsSunColorScale" => &mut p.volume_clouds_sun_color_scale,
        "VolumeCloudsMoonColorScale" => &mut p.volume_clouds_moon_color_scale,
        "VolumeCloudsAtmosphericHaze" => &mut p.volume_clouds_atmospheric_haze,
        "VolumeCloudsSkyOcclusion" => &mut p.volume_clouds_sky_occlusion,
        _ => return None,
    })
}

impl FromProbe for Option<Climate> {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        let statics = &cx.v.pre.s;
        match statics.get(PREFIX) {
            None => return Err(reason::unrecorded(PREFIX)),
            Some(v) if v.is_null() => return Ok(None),
            Some(_) => {}
        }
        let mut c = Climate::awake(WeatherParameters::default(), Vec::new());
        for (k, v) in statics.iter().filter_map(|(k, v)| Some((k.strip_prefix(PREFIX)?.strip_prefix('.')?, v))) {
            let slot = match k.split_once('.') {
                Some(("Weather", f)) => chance(&mut c.weather, f),
                Some(("WeatherOverrides", f)) => preset(c.weather_overrides_mut(), f),
                _ => None,
            };
            let slot = slot.ok_or_else(|| reason::unmapped(format!("{PREFIX}.{k}")))?;
            *slot = f32_of(v).ok_or_else(|| format!("{PREFIX}.{k}: not a float: {v}"))?;
        }
        Ok(Some(c))
    }
}
