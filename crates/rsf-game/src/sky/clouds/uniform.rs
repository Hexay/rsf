//! The cloud kernels' uniforms (`rust_clouds_common.wesl` structs) filled from the frame's
//! globals map (`globals`), so both read exactly the values the oracle gets.

use super::globals::Globals;
use crate::sky::state::SkyFrame;
use bevy::math::{IVec4, Mat4, Vec4};
use bevy::render::render_resource::ShaderType;

#[derive(Clone, Copy, Default, ShaderType)]
pub struct CloudsUniform {
    pub cam_proj_inv: Mat4,
    pub world2sky: Mat4,
    pub camera_inv_view_proj: Mat4,
    pub shadow_inv_view_proj: Mat4,
    pub cloud_shadow_view_proj: Mat4,
    pub cam_pos: Vec4,
    pub light_dir: Vec4,
    pub ground: Vec4,
    pub scroll: Vec4,
    pub detail: Vec4,
    pub detail2: Vec4,
    pub density: Vec4,
    pub profile: Vec4,
    pub shape: Vec4,
    pub cirrus: Vec4,
    pub ms: Vec4,
    pub eccentricity: Vec4,
    pub scatter_bc: Vec4,
    pub haze: Vec4,
    pub output: Vec4,
    pub atmos: Vec4,
    pub color_scale: Vec4,
    pub color_misc: Vec4,
    pub steps: IVec4,
    pub block: IVec4,
}

/// `rust_clouds_upscale.wesl`'s uniform.
#[derive(Clone, Copy, Default, ShaderType)]
pub struct UpscaleUniform {
    pub reprojection: Mat4,
    /// The upscale's `_CamProjInv`: inverse GPU projection only (the march's includes the view).
    pub cam_proj_inv: Mat4,
    pub cam_inv_view: Mat4,
    /// _OutputImageSize.xy
    pub size: Vec4,
    /// _SizeDivisor, _CurrBlockOffsetX, _CurrBlockOffsetY, _FirstFrame
    pub block: IVec4,
}

pub fn upscale(g: &Globals, proj: Mat4) -> UpscaleUniform {
    let i = |k: &str| x(g, k) as i32;
    UpscaleUniform {
        reprojection: matrix(g, "_ReprojectionMatrix"),
        cam_proj_inv: proj.inverse(),
        cam_inv_view: matrix(g, "_CamInvViewMatrix"),
        size: Vec4::from_array(get(g, "_OutputImageSize")),
        block: IVec4::new(i("_SizeDivisor"), i("_CurrBlockOffsetX"), i("_CurrBlockOffsetY"), i("_FirstFrame")),
    }
}

#[derive(Clone, Copy, Default, ShaderType)]
pub struct TodUniform {
    pub sun_sky_color: Vec4,
    pub moon_sky_color: Vec4,
    pub fog_color: Vec4,
    pub ground_color: Vec4,
    pub local_sun_direction: Vec4,
    pub local_moon_direction: Vec4,
    pub params: Vec4,
    pub params2: Vec4,
    pub moon_halo_color: Vec4,
    pub k_beta_mie: Vec4,
    pub k_sun: Vec4,
    pub k_4pi: Vec4,
    pub k_radius: Vec4,
    pub k_scale: Vec4,
}

#[derive(Clone, Copy, Default, ShaderType)]
pub struct NoiseLayerUniform {
    pub p0: Vec4,
    pub p1: Vec4,
    pub p2: Vec4,
}

#[derive(Clone, Copy, Default, ShaderType)]
pub struct WeatherUniform {
    pub instability: NoiseLayerUniform,
    pub coverage_base: NoiseLayerUniform,
    pub coverage_detail: NoiseLayerUniform,
    pub coverage_detail_w: NoiseLayerUniform,
}

fn get(g: &Globals, k: &str) -> [f32; 4] {
    g.get(k).copied().unwrap_or([0.0; 4])
}

fn x(g: &Globals, k: &str) -> f32 {
    get(g, k)[0]
}

/// Four scalar globals as one vector.
fn pack(g: &Globals, k: [&str; 4]) -> Vec4 {
    Vec4::from_array(k.map(|k| x(g, k)))
}

fn matrix(g: &Globals, k: &str) -> Mat4 {
    Mat4::from_cols_array_2d(&[0, 1, 2, 3].map(|i| get(g, &format!("{k}#{i}"))))
}

pub fn clouds(g: &Globals, cam_pos: [f32; 3], clip_to_world: Mat4, shadow_steps: i32) -> CloudsUniform {
    let v = |k: &str| Vec4::from_array(get(g, k));
    let [wx, wy, ..] = get(g, "_VolumeCloudsWindVector");
    let [sx, sy, ..] = get(g, "_VolumeCloudsWeatherScrollOffset");
    let [dx, dy, ..] = get(g, "_DetailScrollOffset");
    let [ow, oh, ..] = get(g, "_OutputImageSize");
    let [bx, by, ..] = get(g, "_BlueNoiseOffset");
    let [near, far, ..] = get(g, "_CloudShadowNearFar");
    let i = |k: &str| x(g, k) as i32;
    CloudsUniform {
        cam_proj_inv: clip_to_world,
        world2sky: Mat4::IDENTITY,
        camera_inv_view_proj: clip_to_world,
        shadow_inv_view_proj: matrix(g, "_ShadowInvViewProjMatrix"),
        cloud_shadow_view_proj: matrix(g, "_CloudShadowViewProj"),
        cam_pos: Vec4::new(cam_pos[0], cam_pos[1], cam_pos[2], get(g, "_Time")[1]),
        light_dir: v("TOD_LocalLightDirection"),
        ground: Vec4::new(x(g, "_VolumeCloudsGroundRadius"), x(g, "_VolumeCloudsWeatherMapScale"), wx, wy),
        scroll: Vec4::new(sx, sy, dx, dy),
        detail: pack(g, ["_DetailScale", "_Billows", "_BillowsGamma", "_Wisps"]),
        detail2: pack(g, ["_WispsGamma", "_BillowsFrequencyCurve", "_WispsFrequencyCurve", "_DetailTypeDensityCurve"]),
        density: pack(g, ["_DetailTypeHeightTransition", "_Coverage", "_DensityScale", "_DensityCurve"]),
        profile: pack(
            g,
            ["_VerticalProfileTopOffset", "_VerticalProfileTopScale", "_VerticalProfileBottomOffset", "_VerticalProfileBottomScale"],
        ),
        shape: pack(g, ["_WispsDensitySoftening", "_CloudTypeTop", "_WindShear", "_HorizonBuffer"]),
        cirrus: pack(g, ["_CirrusWeatherMapScale", "_CirrusOpaqueness", "_CirrusAbsorption", "_CirrusEccentricity"]),
        ms: pack(g, ["_MSIntensity", "_MSAbsorption", "_MSMinDepth", "_Absorption"]),
        eccentricity: v("_Eccentricity"),
        scatter_bc: v("_ScatterBrightnessContrast"),
        haze: pack(g, ["_CloudHazeDensity", "_CloudHazeHeightFalloff", "_AmbientScatteringFalloff", "_MipDistance"]),
        output: Vec4::new(ow, oh, bx, by),
        atmos: Vec4::new(x(g, "_TOD_LerpValue"), x(g, "_VolumeCloudsAtmosphereShadowDensityScale"), near, far),
        color_scale: pack(
            g,
            ["_VolumeCloudsSunColorScale", "_VolumeCloudsMoonColorScale", "_VolumeCloudsMoonSaturation", "_VolumeCloudsAmbientColorScale"],
        ),
        color_misc: pack(
            g,
            ["_VolumeCloudsAmbientSaturation", "_VCloudsSunContrast", "_VCloudsSunFogginess", "_VolumeCloudsShadowDensityScale"],
        ),
        steps: IVec4::new(i("_RenderType"), i("_StepCount"), i("_StepCountLow"), i("_SizeDivisor")),
        block: IVec4::new(i("_CurrBlockOffsetX"), i("_CurrBlockOffsetY"), shadow_steps, 0),
    }
}

/// TOD's scattering inputs as inputs.json writes them (passdump/inputs.rs).
pub fn tod(f: &SkyFrame) -> TodUniform {
    let s = &f.scatter;
    let v3 = |v: [f32; 3]| Vec4::new(v[0], v[1], v[2], 0.0);
    TodUniform {
        sun_sky_color: v3(s.sun_sky),
        moon_sky_color: v3(s.moon_sky),
        fog_color: v3(f.fog_color),
        ground_color: v3(s.ground),
        local_sun_direction: v3(s.sun),
        local_moon_direction: v3(s.moon),
        params: Vec4::new(s.contrast, s.brightness, s.fogginess, s.night_contrast),
        params2: Vec4::new(s.night_brightness, s.moon_halo_power, 0.0, 0.0),
        moon_halo_color: v3(s.moon_halo),
        k_beta_mie: v3(s.k.beta_mie),
        k_sun: Vec4::from_array(s.k.k_sun),
        k_4pi: Vec4::from_array(s.k.k_4pi),
        k_radius: Vec4::from_array(crate::sky::scatter::RADIUS),
        k_scale: Vec4::from_array(crate::sky::scatter::SCALE),
    }
}

pub fn weather(g: &Globals, prefix: &str) -> WeatherUniform {
    let layer = |name: &str, n: usize| {
        let p = |i: usize| {
            if i < n {
                Vec4::from_array(get(g, &format!("{prefix}_{name}ParamsA{i}")))
            } else {
                Vec4::ZERO
            }
        };
        NoiseLayerUniform { p0: p(0), p1: p(1), p2: p(2) }
    };
    WeatherUniform {
        instability: layer("Instability", 3),
        coverage_base: layer("CoverageBase", 3),
        coverage_detail: layer("CoverageDetail", 3),
        coverage_detail_w: layer("CoverageDetailW", 2),
    }
}
