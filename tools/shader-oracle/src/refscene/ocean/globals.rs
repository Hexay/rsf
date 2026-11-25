//! What the client's water code sets as globals for the ocean draws (traced:
//! docs/archive/il2cpp/water.md): the dumped look and settings (`Ocean::globals`), the camera
//! matrices the water passes use, the lights, and features an offline frame has not (fog,
//! volumetric fog, cloud shadows, tropical shore, culling volumes, interaction map) switched off.

use super::super::camera::{CameraMats, inverse};
use super::super::globals::SceneGlobals;
use crate::values::mat;
use fidelity::drawlist::Ocean;
use std::collections::HashMap;

pub type Overrides = HashMap<String, Vec<[f32; 4]>>;

fn one(v: [f32; 4]) -> Vec<[f32; 4]> {
    vec![v]
}

/// Fields that win over the material and shader defaults in every ocean pass.
pub fn overrides(o: &Ocean, base: &SceneGlobals, cam: &CameraMats) -> Overrides {
    let mut g: Overrides = o.globals.iter().map(|(k, v)| (k.clone(), one(*v))).collect();
    let mut set = |k: &str, v: Vec<[f32; 4]>| {
        g.insert(k.into(), v);
    };
    // The grid is built in world space.
    set("unity_ObjectToWorld", mat(crate::scene::IDENTITY));
    set("unity_WorldToObject", mat(crate::scene::IDENTITY));
    set("_Water_CameraViewProj", mat(cam.view_proj));
    set("_CameraInvViewProj", mat(inverse(&cam.view_proj)));
    let t = o.time;
    set("_Time", one([t / 20.0, t, 2.0 * t, 3.0 * t]));
    // The sun as the deferred pass gets it (`_LightColor`, already x --sun-scale, w = 1 so the
    // shader's rgb / GammaToLinear(w) * w keeps rgb).
    let sun = base.get("_LightColor").map_or([0.0; 4], |v| v[0]);
    set("_LightColor0", one([sun[0], sun[1], sun[2], 1.0]));
    set("_Water_PrimaryLighting", one([sun[0], sun[1], sun[2], 1.0]));
    // TODO: the client uploads TOD's linear ambient colour, not SH band 0; read only for back
    // faces and underwater, so above-water pixels don't depend on it.
    let l0 = |n: &str| base.get(n).map_or(0.0, |v| v[0][3]);
    let ambient = [l0("ambient_SHAr"), l0("ambient_SHAg"), l0("ambient_SHAb"), 1.0];
    set("_Water_AmbientLighting", one(ambient));
    set(
        "_Water_CombinedLighting",
        one([ambient[0] + sun[0], ambient[1] + sun[1], ambient[2] + sun[2], 1.0]),
    );
    set("_Water_ReflProbe_HDR", one([1.0, 1.0, 0.0, 0.0]));
    if let Some(d) = base.get("TOD_LightDirection") {
        set("TOD_LocalLightDirection", d);
    }
    let (w, h) = (cam.width as f32, cam.height as f32);
    set("_BackgroundColorTexture_TexelSize", one([1.0 / w, 1.0 / h, w, h]));
    // No client code sets the ranges (shader default); multipliers = WaterSystem's per-quality
    // table at water.quality 1. Tessellates rsf-game's grid, not vanilla's base mesh.
    set("_TessellationLODRanges", one([50.0, 100.0, 200.0, 300.0]));
    set("_TessellationLODMultipliers", one([16.0, 5.0, 3.0, 2.0]));
    // Cloud shadow projection maps everything outside [0, 1]: unshadowed.
    set("_CloudShadowViewProj", mat([
        [0.0, 0.0, 0.0, 2.0],
        [0.0, 0.0, 0.0, 2.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]));
    for off in [
        "_HasVFog",
        "_SceneFogMode",
        "_TropShore_Enabled",
        "_Water_CullingVolumeCount",
        "_WaterClipOffset",
        "_WaterInteractionMap_Desc",
    ] {
        set(off, one([0.0; 4]));
    }
    g
}
