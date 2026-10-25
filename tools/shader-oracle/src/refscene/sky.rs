//! The sky: `Hidden/Time of Day/Scattering` (TOD_OUTPUT_HDR TOD_OUTPUT_LINEAR
//! TOD_SCATTERING_SINGLE_PASS) as `AtmosphereRendererFeature` blits it over the lit colour. Sky
//! pixels (far plane) get scattering added; with volumetric fog "on" and a (0,0,0,1) sky fog
//! texture that is all it does there. Its geometry branch needs the 3D fog volume, which an
//! offline frame has not, so non-sky pixels keep the lit colour (`compose`).

use super::camera::CameraMats;
use super::globals::SceneGlobals;
use super::lighting::pass_bindings;
use super::program;
use crate::assets::{FullShader, Res};
use crate::d3d::device::Dx;
use crate::d3d::pipeline::Geometry;
use crate::d3d::resources::texture_view;
use crate::d3d::scene::SceneTargets;
use crate::scene::{Image, Target, Vertex};
use std::collections::HashMap;

pub const SHADER: &str = "Hidden/Time of Day/Scattering";
const KEYWORDS: [&str; 3] = [
    "TOD_OUTPUT_HDR",
    "TOD_OUTPUT_LINEAR",
    "TOD_SCATTERING_SINGLE_PASS",
];

/// Unity's blit quad: positions and UVs (0,0)..(1,1).
fn quad() -> (Vec<Vertex>, Vec<u32>) {
    let v = |x: f32, y: f32| Vertex {
        pos: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        tangent: [1.0, 0.0, 0.0, 1.0],
        uv: [[x, y, 0.0, 0.0]; 4],
        color: [1.0; 4],
    };
    (
        vec![v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)],
        vec![0, 1, 2, 0, 2, 3],
    )
}

/// World rays from the camera to the far plane's corners: BL, BR, TL, TR (TOD_ImageEffect).
fn frustum_corners(cam: &CameraMats, fov_v: f32) -> [[f32; 4]; 4] {
    let c = &cam.camera_to_world;
    let col = |i: usize| [c[0][i], c[1][i], c[2][i]];
    let (right, up, fwd) = (col(0), col(1), col(2));
    let hh = (fov_v.to_radians() * 0.5).tan() * cam.far;
    let hw = hh * cam.width as f32 / cam.height as f32;
    let ray = |sx: f32, sy: f32| {
        let v: [f32; 3] =
            std::array::from_fn(|k| fwd[k] * cam.far + right[k] * sx * hw + up[k] * sy * hh);
        [v[0], v[1], v[2], 0.0]
    };
    [
        ray(-1.0, -1.0),
        ray(1.0, -1.0),
        ray(-1.0, 1.0),
        ray(1.0, 1.0),
    ]
}

/// Draws the scattering pass into RT `out` from the lit colour in RT 3; `clouds` composites the
/// volumetric clouds (`_HasVClouds`).
#[expect(clippy::too_many_arguments, reason = "the pass's scene inputs")]
pub fn run(
    dx: &Dx,
    t: &SceneTargets,
    sh: &FullShader<'_>,
    base: &SceneGlobals,
    cam: &CameraMats,
    fov_v: f32,
    out: usize,
    clouds: Option<&super::clouds::CloudFrame>,
) -> Res<()> {
    let pp = program::load(dx, &sh.full, (0, 0), &KEYWORDS)?;
    let mut g = base.clone();
    let id = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    // Blit ortho with the render-texture flip: uv (0,0) lands on row 0 (the scene's bottom).
    let blit = [
        [2.0, 0.0, 0.0, -1.0],
        [0.0, -2.0, 0.0, 1.0],
        [0.0, 0.0, 0.0, 0.5],
        [0.0, 0.0, 0.0, 1.0],
    ];
    g.set("unity_ObjectToWorld", crate::values::mat(id));
    g.set("unity_MatrixVP", crate::values::mat(blit));
    g.set(
        "_FrustumCornersWS",
        crate::values::mat(frustum_corners(cam, fov_v)),
    );
    let (w, h) = (t.width as f32, t.height as f32);
    g.set("_MainTex_TexelSize", vec![[1.0 / w, 1.0 / h, w, h]]);
    g.set("_MainTex_ST", vec![[1.0, 1.0, 0.0, 0.0]]);
    g.set("_CameraDepthTexture_ST", vec![[1.0, 1.0, 0.0, 0.0]]);
    g.set("_HasVFog", vec![[1.0, 0.0, 0.0, 0.0]]);
    let mut views = HashMap::new();
    match clouds {
        Some(c) => {
            let (cw, ch) = (c.tex_size.0 as f32, c.tex_size.1 as f32);
            g.set("_HasVClouds", vec![[1.0, 0.0, 0.0, 0.0]]);
            g.set("_CloudTexSize", vec![[cw, ch, cw, ch]]);
            views.extend(c.views.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        None => g.set("_HasVClouds", vec![[0.0; 4]]),
    }
    views.insert("_MainTex".to_string(), t.rts[3].srv.clone());
    views.insert("_CameraDepthTexture".to_string(), t.depth_srv.clone());
    let fog = Image::solid("sky fog", [0, 0, 0, 255], false);
    views.insert(
        "_SkyFogTexture".to_string(),
        texture_view(&dx.device, &fog)?,
    );
    let b = pass_bindings(dx, &pp, &g, &views)?;
    let (v, i) = quad();
    let geo = Geometry::new(dx, &v, &i)?;
    t.fullscreen(dx, &pp.program, &b, Some(&geo), &[out], false);
    Ok(())
}

/// The frame after the sky: scattering on far-plane pixels, the lit colour elsewhere.
pub fn compose(lit: &Target, sky: &Target, depth: &Target) -> Target {
    let pixels = lit
        .pixels
        .iter()
        .zip(&sky.pixels)
        .zip(&depth.pixels)
        .map(|((l, s), d)| if d[0] <= 0.0 { *s } else { *l })
        .collect();
    Target {
        width: lit.width,
        height: lit.height,
        pixels,
    }
}
