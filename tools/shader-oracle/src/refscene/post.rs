//! RRP's post chain for the main camera as tier 1 runs it (out/fidelity/post/SPEC.md, untracked):
//! `Hidden/RustRenderPipeline/Post FX Stack` "Color Grading Custom" bakes the 32³ grading LUT
//! (strip 1024x32, LogC input, Hable "Custom" curve), then "OverlayUber" applies auto exposure,
//! post exposure and the LUT to the HDR frame; the back-buffer blit is a plain copy into an sRGB
//! target. Exposure and the grading values are rsf-game's (`inputs.json`), so the maths is
//! compared, not the volume blend. Bloom, AA, vignette, grain: off for tier 1.

use super::bind::{self, View};
use super::globals::SceneGlobals;
use super::program::{self, PassProgram};
use crate::assets::{FullShader, Res};
use crate::d3d::device::Dx;
use crate::d3d::pipeline::Bindings;
use crate::d3d::readback::RtFormat;
use crate::d3d::resources::texture_view;
use crate::d3d::scene::SceneTargets;
use crate::scene::{Image, ImageKind, Target};
use crate::values;
use rsf_assets::shader::params::{CBuffer, Layout, TextureSlot};
use rsf_assets::typed::TextureSettings;
use rsf_assets::upload::GpuFormat;
use std::collections::HashMap;

pub const SHADER: &str = "Hidden/RustRenderPipeline/Post FX Stack";
const LUT: f32 = 32.0;
/// The chromatic-aberration component is active at intensity 0: its keyword stays on.
const UBER_KEYWORDS: [&str; 1] = ["_CHROMATIC_ABERRATION"];
const LINEAR_CLAMP: TextureSettings = TextureSettings {
    filter_mode: 1,
    aniso: 1,
    mip_bias: 0.0,
    wrap_u: 1,
    wrap_v: 1,
    wrap_w: 1,
};

type Views = HashMap<String, (View, Option<TextureSettings>)>;

fn float_image(name: &str, w: u32, h: u32, px: &[[f32; 4]]) -> Image {
    Image {
        name: name.into(),
        kind: ImageKind::D2,
        width: w,
        height: h,
        layers: 1,
        mips: 1,
        format: GpuFormat::Rgba32f,
        srgb: false,
        data: px.iter().flatten().flat_map(|f| f.to_le_bytes()).collect(),
        settings: Some(LINEAR_CLAMP),
    }
}

fn bindings(dx: &Dx, pp: &PassProgram, g: &SceneGlobals, views: &Views) -> Res<Bindings> {
    let fill = |cb: &CBuffer| values::fill_globals(cb, &|n| g.get(n));
    let tex = |t: &TextureSlot| views.get(&t.name).cloned();
    let default_name = |t: &TextureSlot| if t.dim == 4 { "black" } else { "white" }.to_string();
    let stage = |l: &Layout| bind::stage(dx, l, &fill, &tex, &default_name);
    Ok(Bindings {
        vs: stage(&pp.vs_layout)?,
        ps: stage(&pp.ps_layout)?,
    })
}

fn pass(dx: &Dx, sh: &FullShader<'_>, name: &str, keywords: &[&str]) -> Res<PassProgram> {
    let at = program::find_pass(&sh.meta, name)
        .ok_or_else(|| format!("{}: no pass {name:?}", sh.meta.name))?;
    program::load(dx, &sh.full, at, keywords)
}

/// The grading globals: rsf-game's (inputs.json) plus the neutral RRP components.
/// Split toning's grey goes through SetGlobalColor: linearised unless `--raw-color` names it.
fn grading(base: &SceneGlobals) -> Res<SceneGlobals> {
    let mut g = base.clone();
    if g.get("_ColorAdjustments").is_none() {
        return Err("inputs.json has no grading globals (rsf-game older than the post row)".into());
    }
    let grey = |name: &str| {
        let v = if values::is_raw_color(name) { 0.5 } else { values::srgb_to_linear(0.5) };
        vec![[v, v, v, 0.0]]
    };
    let one = vec![[1.0f32; 4]];
    for (k, v) in [
        ("_ColorFilter", one.clone()),
        ("_SMHShadows", one.clone()),
        ("_SMHMidtones", one.clone()),
        ("_SMHHighlights", one.clone()),
        ("_greyScaleColor", one),
        ("_SplitToningShadows", grey("_SplitToningShadows")),
        ("_SplitToningHighlights", grey("_SplitToningHighlights")),
        ("_ChannelMixerRed", vec![[1.0, 0.0, 0.0, 0.0]]),
        ("_ChannelMixerGreen", vec![[0.0, 1.0, 0.0, 0.0]]),
        ("_ChannelMixerBlue", vec![[0.0, 0.0, 1.0, 0.0]]),
        ("_SMHRange", vec![[0.0, 0.3, 0.55, 1.0]]),
        ("_ColorGradingLUTInLogC", vec![[1.0, 0.0, 0.0, 0.0]]),
        ("_MaskIntensity", vec![[2.0, 0.0, 0.0, 0.0]]),
    ] {
        g.set(k, v);
    }
    Ok(g)
}

/// Runs the chain on `frame` (linear HDR, render-texture row order) at the auto-exposure
/// multiplier `exposure`; returns the uber output (linear, before the sRGB blit) and the LUT.
pub fn run(
    dx: &Dx,
    sh: &FullShader<'_>,
    base: &SceneGlobals,
    frame: &Target,
    exposure: f32,
) -> Res<(Target, Target)> {
    let mut g = grading(base)?;
    let n = LUT;
    g.set("_ColorGradingLUTParameters", vec![[n, 0.5 / (n * n), 0.5 / n, n / (n - 1.0)]]);
    let mut views = Views::new();
    // HSVRemap with empty curves: 0.5 everywhere is neutral hue/saturation.
    let curves = float_image("_Curves", 1, 1, &[[0.5; 4]]);
    views.insert("_Curves".into(), (texture_view(&dx.device, &curves)?, Some(LINEAR_CLAMP)));
    let lut_rt = SceneTargets::new(dx, (n * n) as u32, n as u32, &[RtFormat::Rgba16f])?;
    let bake = pass(dx, sh, "Color Grading Custom", &[])?;
    lut_rt.fullscreen(dx, &bake.program, &bindings(dx, &bake, &g, &views)?, None, &[0], false);

    let (w, h) = (frame.width, frame.height);
    let src = float_image("_PostFXSource", w, h, &frame.pixels);
    let ae = float_image("_AutoExposureTex", 1, 1, &[[exposure, exposure, exposure, 1.0]]);
    let mut spectral = Image::solid("_ChromaticAberration_SpectralLut", [0; 4], false);
    spectral.width = 3;
    spectral.data = vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255];
    spectral.settings = Some(LINEAR_CLAMP);
    for (name, img) in [("_PostFXSource", &src), ("_AutoExposureTex", &ae), ("_ChromaticAberration_SpectralLut", &spectral)] {
        views.insert(name.into(), (texture_view(&dx.device, img)?, img.settings));
    }
    views.insert("_ColorGradingLUT".into(), (lut_rt.rts[0].srv.clone(), Some(LINEAR_CLAMP)));
    g.set("_ColorGradingLUTParameters", vec![[1.0 / (n * n), 1.0 / n, n - 1.0, 0.0]]);
    g.set("_PostFXSource_TexelSize", vec![[1.0 / w as f32, 1.0 / h as f32, w as f32, h as f32]]);
    let out = SceneTargets::new(dx, w, h, &[RtFormat::Rgba16f])?;
    let uber = pass(dx, sh, "OverlayUber", &UBER_KEYWORDS)?;
    out.fullscreen(dx, &uber.program, &bindings(dx, &uber, &g, &views)?, None, &[0], false);
    Ok((out.read(dx, 0)?, lut_rt.read(dx, 0)?))
}

/// The back buffer: `t` through an 8-bit sRGB target, as stored values (sRGB-encoded 0..1).
pub fn present(t: &Target) -> Target {
    let enc = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0).round() / 255.0
    };
    Target {
        width: t.width,
        height: t.height,
        pixels: t.pixels.iter().map(|p| [enc(p[0]), enc(p[1]), enc(p[2]), 1.0]).collect(),
    }
}
