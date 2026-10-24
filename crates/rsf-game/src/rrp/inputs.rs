//! What the RRP lighting pass is fed each frame, from the evaluated sky (`crate::sky::SkyNow`),
//! under the vanilla globals' meaning (`assets/shaders/rrp_bindings.wesl` `RrpParams`).

use crate::lighting::{SkyReflection, UNITY_TO_BEVY, ambient_linear, sun_linear};
use crate::sky::{SkyNow, envmap};
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResource;
use bevy::render::render_resource::ShaderType;

#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct RrpParams {
    pub sun_dir: Vec4,
    pub sun_color: Vec4,
    pub sh: [Vec4; 7],
    pub misc: Vec4,
    /// Per cascade (`shadow::write_params`): selection sphere (centre, (r - filter)²) and
    /// (1/(r - filter)², filter size, receiver normal offset, texel size).
    pub shadow_spheres: [Vec4; 4],
    pub shadow_data: [Vec4; 4],
    /// RRP's `_ShadowDistanceFade` xyz, w = TOD's shadow strength.
    pub shadow_fade: Vec4,
    /// x PCSS search radius (layer UV), y/z penumbra clamp, w receiver depth bias (m).
    pub shadow_pcss: Vec4,
}

/// Face size of the probe vanilla samples (TOD's 128 px reflection probe): the shaders' mip
/// numbers refer to it.
const VANILLA_PROBE_FACE: f32 = 128.0;

#[derive(Resource, Clone)]
pub struct RrpInputs {
    pub params: RrpParams,
    pub sky_cube: Option<Handle<Image>>,
    pub pfgd: Option<Handle<Image>>,
    pub env_brdf: Option<Handle<Image>>,
}

impl ExtractResource<bevy::render::RenderApp> for RrpInputs {
    type Source = Self;

    fn extract_resource(source: &Self) -> Self {
        source.clone()
    }
}

impl RrpInputs {
    pub fn new(sun_shadows: bool) -> Self {
        Self {
            params: RrpParams {
                sun_color: Vec4::new(0.0, 0.0, 0.0, if sun_shadows { 1.0 } else { 0.0 }),
                sun_dir: Vec4::Y,
                misc: Vec4::new(
                    UNITY_TO_BEVY,
                    (VANILLA_PROBE_FACE / envmap::FACE as f32).log2(),
                    0.0,
                    0.0,
                ),
                ..default()
            },
            sky_cube: None,
            pfgd: None,
            env_brdf: None,
        }
    }
}

/// RRP's light colour for our calibrated sun: its Lambert divides by pi, and `SUN_SCALE` was
/// calibrated under Unity's built-in convention (no pi), so the runtime light is pi x that —
/// the same pi the bevy_pbr path puts into the directional light's illuminance.
fn rrp_light(sun: [f32; 3]) -> Vec3 {
    Vec3::from_array(sun) * std::f32::consts::PI
}

pub fn update_inputs(
    now: Option<Res<SkyNow>>,
    reflection: Option<Res<SkyReflection>>,
    mut inputs: ResMut<RrpInputs>,
) {
    if let Some(r) = reflection.filter(|r| r.is_changed()) {
        inputs.sky_cube = Some(r.0.clone());
    }
    let Some(now) = now.filter(|n| n.is_changed()) else {
        return;
    };
    let f = &now.frame;
    let p = &mut inputs.params;
    let d = f.light_dir;
    p.sun_dir = Vec3::new(d[0], d[1], -d[2]).normalize_or_zero().extend(0.0);
    p.sun_color = rrp_light(sun_linear(f)).extend(p.sun_color.w);
    p.shadow_fade.w = f.shadow_strength;
    // A flat ambient is SH band 0 only: Unity's SHAr/g/b.w hold it.
    let a = ambient_linear(f);
    p.sh = [Vec4::ZERO; 7];
    for (i, v) in a.into_iter().enumerate() {
        p.sh[i].w = v;
    }
}
