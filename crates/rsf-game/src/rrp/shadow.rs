//! RRP's sun shadow, our side: bevy renders the casters into its directional depth array, but
//! with our cascades (`cascades::fit`) written over bevy's own each frame; `rrp_shadow.wesl`
//! samples them the way RRP's Directional Lighting pass does (High filter, soft cascade blend).
//! Values from the client's RustRenderPipelineAsset and the sun's Light / NGSS_Directional:
//! docs/client/FIDELITY.md § RRP shadows.

use super::caster_cull::{self, CascadeSphere, CascadeSpheres};
use super::cascades::{self, CASCADES, CameraPose, CascadeFit, MAX_DISTANCE, TILE};
use super::inputs::RrpInputs;
use super::RrpCamera;
use crate::view::Sun;
use bevy::light::cascade::Cascade;
use bevy::light::{
    CascadeShadowConfig, Cascades, DirectionalLightShadowMap, SimulationLightSystems,
};
use bevy::prelude::*;

/// `shadows.distanceFade`: the shadow fades out over the last 10 % of `MAX_DISTANCE`.
const DISTANCE_FADE: f32 = 0.1;
/// `directional.cascadeFade`: inner cascades blend into the next over their outer part.
const CASCADE_FADE: f32 = 0.497;
/// `filterSize` = texel x (filterQuality High 2 + 2); the selection sphere shrinks by it.
const FILTER_TEXELS: f32 = 4.0;
/// NGSS_Directional's PCSS globals (scene values): softness (+0.001 as the shader adds) in atlas
/// UV, penumbra clamp in depth units.
const PCSS_SOFTNESS: f32 = 0.011;
const PCSS_MIN: f32 = 0.07;
const PCSS_MAX: f32 = 0.30;
/// Atlas tiles per side: RRP's radii are in 4096² atlas UV, ours in one 2048² layer.
const ATLAS_SPLIT: f32 = 2.0;

pub fn add_shadow_systems(app: &mut App) {
    caster_cull::add_caster_cull(app);
    app.insert_resource(DirectionalLightShadowMap {
        size: TILE as usize,
    })
    .add_systems(PostStartup, configure_sun)
    .add_systems(
        PostUpdate,
        fit_cascades
            .after(SimulationLightSystems::UpdateDirectionalLightCascades)
            .before(SimulationLightSystems::UpdateLightFrusta),
    );
}

/// Bevy's cascade bounds = RRP's slices, so its forward shading (water, transparents) picks the
/// same cascade as our deferred pass.
fn configure_sun(mut sun: Query<&mut CascadeShadowConfig, With<Sun>>) {
    let b = cascades::slice_bounds(0.0, f32::MAX);
    for mut c in &mut sun {
        c.bounds = b[1..].to_vec();
        c.overlap_proportion = 0.0;
    }
}

fn fit_cascades(
    cams: Query<(Entity, &GlobalTransform, &Projection), With<RrpCamera>>,
    mut sun: Query<(&GlobalTransform, &mut Cascades), With<Sun>>,
    mut inputs: ResMut<RrpInputs>,
    mut cull: ResMut<CascadeSpheres>,
) {
    cull.0.clear();
    let Ok((light, mut cascades)) = sun.single_mut() else {
        return;
    };
    for (e, t, proj) in &cams {
        let Projection::Perspective(p) = proj else {
            continue;
        };
        let pose = CameraPose {
            position: t.translation(),
            forward: t.forward().as_vec3(),
            vfov: p.fov,
            aspect: p.aspect_ratio,
            near: p.near,
            far: p.far,
        };
        let fits = cascades::fit(&pose, light.rotation());
        let list = fits
            .iter()
            .map(|f| Cascade {
                world_from_cascade: f.world_from_cascade,
                clip_from_cascade: f.clip_from_cascade,
                clip_from_world: f.clip_from_world,
                texel_size: f.texel,
            })
            .collect();
        cascades.cascades.insert(e, list);
        cull.0.push((
            e,
            fits.map(|f| CascadeSphere {
                centre: f.centre,
                radius: f.radius,
                texel: f.texel,
                origin: f.world_from_cascade.w_axis.truncate(),
                range: f.range,
            }),
        ));
        write_params(&mut inputs, &fits);
    }
}

/// RRP's `_DirectionalShadowCascades` and `_ShadowDistanceFade` in our uniform.
fn write_params(inputs: &mut RrpInputs, fits: &[CascadeFit; CASCADES]) {
    let p = &mut inputs.params;
    for (i, f) in fits.iter().enumerate() {
        let filter = f.texel * FILTER_TEXELS;
        let r = f.radius - filter;
        p.shadow_spheres[i] = f.centre.extend(r * r);
        p.shadow_data[i] = Vec4::new(1.0 / (r * r), filter, 0.0, 0.0);
    }
    let strength = p.shadow_fade.w;
    p.shadow_fade = Vec4::new(
        1.0 / MAX_DISTANCE,
        1.0 / DISTANCE_FADE,
        1.0 / (1.0 - (1.0 - CASCADE_FADE).powi(2)),
        strength,
    );
    p.shadow_pcss = Vec4::new(PCSS_SOFTNESS * ATLAS_SPLIT, PCSS_MIN, PCSS_MAX, 0.0);
}
