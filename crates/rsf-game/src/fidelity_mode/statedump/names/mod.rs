//! The one place that says which vanilla name, section and Unity type each of our uploaded values
//! has in the state dump (docs/client/STATE-DUMP.md). Producers (`collect`) hand over our values;
//! everything about naming lives here: globals and compute parameters (this file), material
//! properties (`material`), C# objects, lights and RenderSettings (`objects`). A value with no
//! vanilla name keeps ours under an `rsf:` prefix, so the diff lists it as ours-only.

pub mod material;
pub mod objects;

use fidelity::state::{Entry, StateFile};
use std::collections::BTreeMap;

/// Where a global map came from: its default Unity type differs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `passdump::inputs` (TOD, lighting, grading) and the ocean look: vectors unless listed.
    Frame,
    /// `sky::clouds::globals`: floats unless listed.
    Clouds,
}

/// Floats among the frame globals (`rsf.*` scalars are floats too).
const FRAME_FLOATS: &[&str] = &[
    "TOD_SunMeshBrightness", "TOD_Fogginess", "TOD_Brightness", "TOD_Contrast",
    "TOD_NightBrightness", "TOD_NightContrast", "TOD_MoonHaloPower",
    "_Water_OceanSmoothness", "_FoamAmount", "_FoamScale", "_DeepOceanDistanceAtten",
    "_DeepOceanDepthAtten", "_OceanWaterLevel",
];

/// Vectors among the cloud globals (weather-map `*ParamsA*` keys are vectors too).
const CLOUD_VECTORS: &[&str] = &[
    "_Eccentricity", "_ScatterBrightnessContrast", "_VolumeCloudsWindVector",
    "_VolumeCloudsWeatherScrollOffset", "_DetailScrollOffset", "TOD_LocalLightDirection",
    "_BlueNoiseOffset", "_OutputImageSize", "_Time", "_CloudShadowNearFar",
];

/// SetComputeInt parameters.
const CLOUD_INTS: &[&str] = &["_StepCount", "_StepCountLow", "_RenderType", "_SizeDivisor", "_NumRadialLayers"];

/// Cloud values VolumeClouds sets as shader globals (docs/archive/il2cpp/clouds.md § Per-frame
/// globals, shadow pass); the rest are compute parameters of our kernels.
const CLOUD_GLOBALS: &[&str] = &[
    "_VolumeCloudsGroundRadius", "_VolumeCloudsSunColorScale", "_VolumeCloudsMoonColorScale",
    "_VolumeCloudsAmbientColorScale", "_VolumeCloudsMoonSaturation", "_VolumeCloudsAmbientSaturation",
    "_VolumeCloudsWindVector", "_TOD_LerpValue", "_VCloudsSunContrast", "_VCloudsSunFogginess",
    "_VolumeCloudsWeatherScrollOffset", "_VolumeCloudsWeatherMapScale",
    "_VolumeCloudsShadowDensityScale", "_VolumeCloudsAtmosphereShadowDensityScale",
    "TOD_LocalLightDirection", "_Time", "_CloudShadowViewProj", "_CloudShadowNearFar",
];

/// Our cloud kernels keyed by vanilla's ComputeShader names (live dump: VolumeClouds' MarchShader,
/// WeatherGenShader, ShadowMapShader); the weather lerp is a CloudWeatherGen kernel.
const KERNEL_MARCH: &str = "CloudMarch";
const KERNEL_WEATHER: &str = "CloudWeatherGen";
const KERNEL_SHADOW: &str = "CloudShadowMarch";
const KERNEL_LERP: &str = "CloudWeatherGen";
const WEATHER_PREFIXES: [&str; 3] = ["cirrus_prev:", "cirrus:", "prev:"];

/// `rsf.near` / `rsfCloudShadowSize` -> `rsf:near` / `rsf:CloudShadowSize`.
pub fn rsf_name(k: &str) -> Option<String> {
    k.strip_prefix("rsf.").or_else(|| k.strip_prefix("rsf")).map(|r| format!("rsf:{r}"))
}

fn typed(name: &str, v: [f32; 4], src: Source) -> Entry {
    let float = match src {
        Source::Frame => FRAME_FLOATS.contains(&name) || name.starts_with("rsf"),
        Source::Clouds => !(CLOUD_VECTORS.contains(&name) || name.contains("ParamsA")),
    };
    if src == Source::Clouds && CLOUD_INTS.contains(&name) {
        Entry::int(v[0] as i64) // as-ok: render
    } else if float {
        Entry::float(v[0])
    } else {
        Entry::vector(v)
    }
}

fn cloud_kernel(name: &str) -> &'static str {
    match name {
        n if n.contains("ParamsA") || n == "_NumRadialLayers" => KERNEL_WEATHER,
        "_ShadowInvViewProjMatrix" => KERNEL_SHADOW,
        "_LerpT" => KERNEL_LERP,
        _ => KERNEL_MARCH,
    }
}

/// Splits `<name>#<column>` matrix keys out of `values` into column-major matrices.
fn matrices(values: &BTreeMap<String, [f32; 4]>) -> BTreeMap<String, [[f32; 4]; 4]> {
    let mut m: BTreeMap<String, [[f32; 4]; 4]> = BTreeMap::new();
    for (k, v) in values {
        if let Some((name, col)) = k.split_once('#')
            && let Ok(c @ 0..=3) = col.parse::<usize>()
        {
            m.entry(name.to_string()).or_default()[c] = *v;
        }
    }
    m
}

/// inputs.json keys whose vanilla meaning lives under another key: vanilla's `_LightColor0` is
/// Unity's finalColor (w = intensity) = our `rsf.light_final`; inputs.json's `_LightColor0` is
/// our normalized sun (`lighting::sun_linear`, the shader-oracle feeds it with w = 1).
const FRAME_RENAMES: &[(&str, &str)] = &[("rsf.light_final", "_LightColor0"), ("_LightColor0", "rsf:sun_linear")];

/// Frame or cloud globals into `globals` / `compute`, typed and renamed.
pub fn place(f: &mut StateFile, values: &BTreeMap<String, [f32; 4]>, src: Source) {
    let renamed = |k: &str| (src == Source::Frame).then(|| FRAME_RENAMES.iter().find(|(from, _)| *from == k)).flatten();
    for (k, v) in values {
        if let Some((_, to)) = renamed(k) {
            f.globals.insert((*to).to_string(), Entry::vector(*v));
        }
    }
    let values: BTreeMap<String, [f32; 4]> =
        values.iter().filter(|(k, _)| renamed(k).is_none()).map(|(k, v)| (k.clone(), *v)).collect();
    let values = &values;
    for (name, cols) in matrices(values) {
        let e = Entry::matrix(cols);
        match src {
            Source::Clouds if !CLOUD_GLOBALS.contains(&name.as_str()) => {
                f.compute.entry(cloud_kernel(&name).into()).or_default().insert(name, e);
            }
            _ => _ = f.globals.insert(name, e),
        }
    }
    for (k, v) in values.iter().filter(|(k, _)| !k.contains('#')) {
        let (prefix, name) = WEATHER_PREFIXES
            .iter()
            .find_map(|p| k.strip_prefix(p).map(|n| (*p, n)))
            .unwrap_or(("", k.as_str()));
        let e = typed(name, *v, src);
        let ours = rsf_name(name);
        match (src, ours) {
            (_, Some(r)) => _ = f.globals.insert(r, e),
            (Source::Clouds, None) if !prefix.is_empty() => {
                f.compute.entry(KERNEL_WEATHER.into()).or_default().insert(format!("rsf:{prefix}{name}"), e);
            }
            (Source::Clouds, None) if !CLOUD_GLOBALS.contains(&name) => {
                f.compute.entry(cloud_kernel(name).into()).or_default().insert(name.to_string(), e);
            }
            (_, None) => _ = f.globals.insert(name.to_string(), e),
        }
    }
}

/// The RRP lighting uniform (`rrp::inputs::RrpParams`): Bevy-axis lanes with no single vanilla
/// global; `_LightColor0` and the SH already come from the frame globals.
pub fn rrp(f: &mut StateFile, sun_dir: [f32; 4], sun_color: [f32; 4], misc: [f32; 4], shadow_fade: [f32; 4]) {
    for (k, v) in [
        ("rsf:rrp_sun_dir", sun_dir),
        ("rsf:rrp_sun_color", sun_color),
        ("rsf:rrp_misc", misc),
        ("rsf:rrp_shadow_fade", shadow_fade),
    ] {
        f.globals.insert(k.into(), Entry::vector(v));
    }
}

/// What translated passes get for the globals no pass of ours has (`mat_xlate::globals`), for a
/// view of `size` pixels. `_VolumeWorldToLocal` (three rows in a capture) is left out.
pub fn xlate(f: &mut StateFile, size: (f32, f32)) {
    use crate::mat_xlate::globals;
    const FLOATS: [&str; 2] = ["global_MainLightingAtten", "_VolumeAttenuationDecay"];
    f.globals.insert("unity_OrthoParams".into(), Entry::vector(globals::ortho_params(size)));
    let fixed = globals::SCENE_FOG_OFF.iter().copied().chain(["global_MainLightingAtten"]);
    for name in fixed.filter(|n| *n != "_VolumeWorldToLocal") {
        let Some(v) = globals::fixed_value(name).and_then(|v| v.first().copied()) else { continue };
        let entry = if FLOATS.contains(&name) { Entry::float(v[0]) } else { Entry::vector(v) };
        f.globals.insert(name.into(), entry);
    }
}
