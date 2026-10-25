//! Shader globals of a reference scene, by name: the camera's (Unity's render-texture
//! conventions, `camera`), rsf-game's lighting inputs from `inputs.json` (vanilla global names),
//! RRP's pipeline flags, and the oracle's fixed built-ins for the rest. Per-object matrices are
//! patched per draw (`gbuffer`).

use super::camera::{CameraMats, inverse};
use crate::values;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone)]
pub struct SceneGlobals {
    map: HashMap<String, Vec<[f32; 4]>>,
}

fn v(x: f32, y: f32, z: f32, w: f32) -> Vec<[f32; 4]> {
    vec![[x, y, z, w]]
}

impl SceneGlobals {
    pub fn new(cam: &CameraMats, inputs: &BTreeMap<String, [f32; 4]>) -> Self {
        let mut map = HashMap::new();
        let mut set = |k: &str, val: Vec<[f32; 4]>| {
            map.insert(k.to_string(), val);
        };
        for (k, val) in inputs.iter().filter(|(k, _)| !k.starts_with("rsf.")) {
            set(k, vec![*val]);
        }
        let (n, f) = (cam.near, cam.far);
        let (w, h) = (cam.width as f32, cam.height as f32);
        let [cx, cy, cz] = cam.pos;
        let inv_vp = values::mat(inverse(&cam.view_proj));
        set("unity_MatrixV", values::mat(cam.view));
        set("unity_MatrixInvV", values::mat(inverse(&cam.view)));
        set("unity_MatrixVP", values::mat(cam.view_proj));
        set("unity_MatrixP", values::mat(cam.proj));
        set("glstate_matrix_projection", values::mat(cam.proj));
        set("unity_CameraToWorld", values::mat(cam.camera_to_world));
        set(
            "unity_WorldToCamera",
            values::mat(inverse(&cam.camera_to_world)),
        );
        set("_InverseViewProj", inv_vp.clone());
        set("_InvViewProjection", inv_vp);
        set("_WorldSpaceCameraPos", v(cx, cy, cz, 1.0));
        set("_ActualWorldSpaceCameraPos", v(cx, cy, cz, 1.0));
        set("_ProjectionParams", v(-1.0, n, f, 1.0 / f));
        let zx = -1.0 + f / n;
        set("_ZBufferParams", v(zx, 1.0, zx / f, 1.0 / f));
        set("_ScreenParams", v(w, h, 1.0 + 1.0 / w, 1.0 + 1.0 / h));
        // The sun as rsf-game lit it: `_LightColor.w` = 1 makes RRP's
        // rgb / GammaToLinear(w) * w equal inputs.json's linear `_LightColor0`.
        let lc = inputs.get("_LightColor0").copied().unwrap_or([0.0; 4]);
        set("_LightColor", v(lc[0], lc[1], lc[2], 1.0));
        let ld = inputs
            .get("_WorldSpaceLightPos0")
            .copied()
            .unwrap_or([0.0, 1.0, 0.0, 0.0]);
        set(
            "_LightDirectionAndMask",
            v(ld[0], ld[1], ld[2], f32::from_bits(u32::MAX)),
        );
        set("_LightShadowData", v(0.0, 0.0, 0.0, 0.0));
        set(
            "global_DeferredIndirectLightingActive",
            v(1.0, 0.0, 0.0, 0.0),
        );
        if !inputs.contains_key("global_SkyReflection_HDR") {
            set("global_SkyReflection_HDR", v(1.0, 1.0, 0.0, 0.0));
        }
        Self { map }
    }

    pub fn set(&mut self, name: &str, val: Vec<[f32; 4]>) {
        self.map.insert(name.to_string(), val);
    }

    pub fn get(&self, name: &str) -> Option<Vec<[f32; 4]>> {
        if let Some(v) = self.map.get(name) {
            return Some(v.clone());
        }
        match name {
            "unity_WorldTransformParams"
            | "unity_SpecCube0_HDR"
            | "unity_SpecCube1_HDR"
            | "unity_RenderingLayer" => values::global(name, 1, 1),
            _ => None,
        }
    }
}
