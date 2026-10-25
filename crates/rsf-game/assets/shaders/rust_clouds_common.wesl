// rsf-game volumetric clouds (our own code): the shared uniform of the cloud kernels and the
// sky composite. Every field stands for one of the shader globals Rust's VolumeClouds sets, named
// in snake case; src/sky/clouds/uniform.rs fills it from the same name -> value map the fidelity
// pass dump writes for the shader oracle. Unity world axes (y up, left-handed), metres.

struct Clouds {
    // _CamProjInv: clip -> world direction (Unity render-texture convention: row 0 = bottom)
    cam_proj_inv: mat4x4<f32>,
    // TOD_World2Sky
    world2sky: mat4x4<f32>,
    // _CameraInvViewProj (far-field atmosphere)
    camera_inv_view_proj: mat4x4<f32>,
    // _ShadowInvViewProjMatrix (cloud shadow march)
    shadow_inv_view_proj: mat4x4<f32>,
    // _CloudShadowViewProj (far-field atmosphere looks the shadow map up)
    cloud_shadow_view_proj: mat4x4<f32>,
    // xyz _CamPos, w _Time.y
    cam_pos: vec4<f32>,
    // xyz TOD_LocalLightDirection
    light_dir: vec4<f32>,
    // _VolumeCloudsGroundRadius, _VolumeCloudsWeatherMapScale, _VolumeCloudsWindVector.xy
    ground: vec4<f32>,
    // _VolumeCloudsWeatherScrollOffset.xy, _DetailScrollOffset.xy
    scroll: vec4<f32>,
    // _DetailScale, _Billows, _BillowsGamma, _Wisps
    detail: vec4<f32>,
    // _WispsGamma, _BillowsFrequencyCurve, _WispsFrequencyCurve, _DetailTypeDensityCurve
    detail2: vec4<f32>,
    // _DetailTypeHeightTransition, _Coverage, _DensityScale, _DensityCurve
    density: vec4<f32>,
    // _VerticalProfileTopOffset, _VerticalProfileTopScale, _VerticalProfileBottomOffset,
    // _VerticalProfileBottomScale
    profile: vec4<f32>,
    // _WispsDensitySoftening, _CloudTypeTop, _WindShear, _HorizonBuffer
    shape: vec4<f32>,
    // _CirrusWeatherMapScale, _CirrusOpaqueness, _CirrusAbsorption, _CirrusEccentricity
    cirrus: vec4<f32>,
    // _MSIntensity, _MSAbsorption, _MSMinDepth, _Absorption
    ms: vec4<f32>,
    // _Eccentricity
    eccentricity: vec4<f32>,
    // _ScatterBrightnessContrast
    scatter_bc: vec4<f32>,
    // _CloudHazeDensity, _CloudHazeHeightFalloff, _AmbientScatteringFalloff, _MipDistance
    haze: vec4<f32>,
    // _OutputImageSize.xy, _BlueNoiseOffset.xy
    output: vec4<f32>,
    // _TOD_LerpValue, _VolumeCloudsAtmosphereShadowDensityScale, _CloudShadowNearFar.xy
    atmos: vec4<f32>,
    // _VolumeCloudsSunColorScale, _VolumeCloudsMoonColorScale, _VolumeCloudsMoonSaturation,
    // _VolumeCloudsAmbientColorScale
    color_scale: vec4<f32>,
    // _VolumeCloudsAmbientSaturation, _VCloudsSunContrast, _VCloudsSunFogginess,
    // _VolumeCloudsShadowDensityScale
    color_misc: vec4<f32>,
    // _RenderType, _StepCount, _StepCountLow, _SizeDivisor
    steps: vec4<i32>,
    // _CurrBlockOffsetX, _CurrBlockOffsetY, shadow _StepCount, unused
    block: vec4<i32>,
}

// TOD's scattering inputs, linear colours (as `Shader.SetGlobalColor` uploads them).
struct Tod {
    sun_sky_color: vec4<f32>,
    moon_sky_color: vec4<f32>,
    fog_color: vec4<f32>,
    ground_color: vec4<f32>,
    local_sun_direction: vec4<f32>,
    local_moon_direction: vec4<f32>,
    // TOD_Contrast, TOD_Brightness, TOD_Fogginess, TOD_NightContrast
    params: vec4<f32>,
    // TOD_NightBrightness, TOD_MoonHaloPower
    params2: vec4<f32>,
    moon_halo_color: vec4<f32>,
    k_beta_mie: vec4<f32>,
    k_sun: vec4<f32>,
    k_4pi: vec4<f32>,
    k_radius: vec4<f32>,
    k_scale: vec4<f32>,
}

// One VolumeCloudsNoiseLayerConfig as the weather kernel reads it:
// p0 = floor, ceiling, frequency.xy; p1 = exponent, octaves, ..; p2 = offset.xyz.
// The Worley layer has two vectors: p0 as above, p1 = exponent, offset.xyz.
struct NoiseLayer {
    p0: vec4<f32>,
    p1: vec4<f32>,
    p2: vec4<f32>,
}

struct Weather {
    instability: NoiseLayer,
    coverage_base: NoiseLayer,
    coverage_detail: NoiseLayer,
    // p0, p1 only (p2 unused)
    coverage_detail_w: NoiseLayer,
}
