//! Vanilla's post chain as data: which shader pass runs when, with which constants and textures
//! (`PostFXPass.Record` order; docs/client/POST.md). Bevy-free: shader-oracle compiles this
//! module in by path to check every step against D3D11.

mod bloom;
mod finish;

pub use bloom::Bloom;
pub use finish::{Fxaa, SharpenVignette};

/// Vanilla's post shaders, loose in `RustClient_Data`; [`Step::shader`] indexes this.
pub const SHADERS: [&str; 3] = [
    "Hidden/RustRenderPipeline/Post FX Stack",
    "Hidden/RustRenderPipeline/BRP_Bloom",
    "Hidden/RustRenderPipeline/SharpenAndVignette",
];
const POST_FX: usize = 0;
const BLOOM: usize = 1;
const SHARPEN_VIGNETTE: usize = 2;

/// `RustRenderPipelineSettings.colorLutResolution`.
pub const LUT_SIZE: u32 = 32;

pub type Value = (&'static str, [f32; 4]);

/// Our frames store the top row first; Unity's render textures store the bottom row first and
/// its fullscreen vertex shader flips V when `_ProjectionParams.x` < 0. With x = -1 every pass
/// maps texel to texel in our convention; constants that name a screen position or sample an
/// asset texture by screen UV flip V instead (vignette centre, dirt tiling).
pub const ROWS_TOP_DOWN: Value = ("_ProjectionParams", [-1.0, 0.0, 0.0, 0.0]);

/// A texture a step reads or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tex {
    /// The scene's linear HDR colour before exposure.
    Scene,
    /// The scene after rsf-game's own exposure, grading and tone curve (`lighting::post`).
    Graded,
    /// 1x1 auto-exposure multiplier.
    Exposure,
    /// HSVRemap's curves; neutral 0.5.
    Curves,
    /// The 3x1 red/green/blue chromatic-aberration spectrum.
    SpectralLut,
    White,
    /// BRP_Bloom's dirt texture (black without one).
    Dirt,
    Lut,
    BloomDown(u8),
    BloomUp(u8),
    Bloom,
    Uber,
    Fxaa,
    SharpenVignette,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PassRef {
    Name(&'static str),
    Index(usize),
}

/// One fullscreen draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub label: &'static str,
    pub shader: usize,
    pub pass: PassRef,
    pub keywords: Vec<&'static str>,
    pub globals: Vec<Value>,
    /// Unity texture name -> what is bound there.
    pub inputs: Vec<(&'static str, Tex)>,
    pub output: Tex,
    pub size: (u32, u32),
}

impl Step {
    /// What selects the step's compiled variant.
    pub fn key(&self) -> (usize, PassRef, Vec<&'static str>) {
        (self.shader, self.pass, self.keywords.clone())
    }
}

/// Unity's Mathf.GammaToLinearSpace: sRGB below 1, pow 2.2 above.
fn gamma_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else if v < 1.0 {
        ((v + 0.055) / 1.055).powf(2.4)
    } else {
        v.powf(2.2)
    }
}

fn texel_size((w, h): (u32, u32)) -> [f32; 4] {
    [1.0 / w as f32, 1.0 / h as f32, w as f32, h as f32]
}

/// The colour-grading globals of components rsf-game does not blend, at their neutral values
/// (`ColorLutPass.Configure*`). Split toning's grey uploads raw: docs/client/FIDELITY-REFERENCE.md.
pub const NEUTRAL_GRADING: [Value; 10] = [
    ("_ColorFilter", [1.0; 4]),
    ("_SMHShadows", [1.0; 4]),
    ("_SMHMidtones", [1.0; 4]),
    ("_SMHHighlights", [1.0; 4]),
    ("_SMHRange", [0.0, 0.3, 0.55, 1.0]),
    ("_SplitToningShadows", [0.5, 0.5, 0.5, 0.0]),
    ("_SplitToningHighlights", [0.5, 0.5, 0.5, 0.0]),
    ("_ChannelMixerRed", [1.0, 0.0, 0.0, 0.0]),
    ("_ChannelMixerGreen", [0.0, 1.0, 0.0, 0.0]),
    ("_ChannelMixerBlue", [0.0, 0.0, 1.0, 0.0]),
];

/// `Post FX Stack`'s LUT globals fed from `lighting::post::RustPost`, in its field order after
/// `exposure`.
const GRADING_FIELDS: [&str; 11] = [
    "_WhiteBalance",
    "_Lift",
    "_InvGamma",
    "_Gain",
    "_CustomToneCurve",
    "_ToeSegmentA",
    "_ToeSegmentB",
    "_MidSegmentA",
    "_MidSegmentB",
    "_ShoSegmentA",
    "_ShoSegmentB",
];

/// [`Chain::grading`] from `RustPost`'s twelve vectors (`exposure` first).
pub fn grading(post: &[[f32; 4]; 12]) -> Vec<Value> {
    let e = post[0];
    let mut out = vec![("_ColorAdjustments", [e[1], e[2], 0.0, e[3]])];
    out.extend(GRADING_FIELDS.into_iter().zip(post[1..].iter().copied()));
    out
}

/// What runs this frame. Every `Some` is an effect that is on.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Chain {
    pub bloom: Option<Bloom>,
    pub fxaa: Option<Fxaa>,
    pub sharpen_vignette: Option<SharpenVignette>,
    /// The blended grading as `Post FX Stack`'s LUT globals ([`grading`]); needed with bloom.
    pub grading: Vec<Value>,
}

impl Chain {
    /// port: ColorLutPass.Render + UberPostPass.Record/ExecuteOverlay
    fn grade_with_bloom(&self, bloom: &Bloom, screen: (u32, u32), out: &mut Vec<Step>) {
        let n = LUT_SIZE as f32;
        let mut grading = self.grading.clone();
        grading.extend(NEUTRAL_GRADING);
        grading.push(("_ColorGradingLUTInLogC", [1.0, 0.0, 0.0, 0.0]));
        let mut bake = grading.clone();
        bake.push(("_ColorGradingLUTParameters", [n, 0.5 / (n * n), 0.5 / n, n / (n - 1.0)]));
        out.push(Step {
            label: "colour lut",
            shader: POST_FX,
            // 7 + ToneMapping.Mode.Custom: the only mode rsf-game's grading models.
            pass: PassRef::Name("Color Grading Custom"),
            keywords: Vec::new(),
            globals: bake,
            inputs: vec![("_Curves", Tex::Curves)],
            output: Tex::Lut,
            size: (LUT_SIZE * LUT_SIZE, LUT_SIZE),
        });
        let plan = bloom.plan(screen);
        bloom.steps(&plan, screen, out);
        let mut globals = grading;
        globals.extend([
            ("_ColorGradingLUTParameters", [1.0 / (n * n), 1.0 / n, n - 1.0, 0.0]),
            ("_PostFXSource_TexelSize", texel_size(screen)),
            ("_greyScaleColor", [1.0; 4]),
            ("_MaskIntensity", [2.0, 0.0, 0.0, 0.0]),
        ]);
        globals.extend(bloom.uber_globals(&plan, screen));
        // ChromaticAberration is an active component at intensity 0: its keyword stays on.
        let mut keywords = vec!["_CHROMATIC_ABERRATION", "_BLOOM_ON"];
        if bloom.fast_mode {
            keywords.push("_BLOOM_LOW");
        }
        out.push(Step {
            label: "overlay uber",
            shader: POST_FX,
            pass: PassRef::Name("OverlayUber"),
            keywords,
            globals,
            inputs: vec![
                ("_PostFXSource", Tex::Scene),
                ("_ColorGradingLUT", Tex::Lut),
                ("_ChromaticAberration_SpectralLut", Tex::SpectralLut),
                ("_GrainTex", Tex::White),
                ("_AutoExposureTex", Tex::Exposure),
                ("_BloomTex", Tex::Bloom),
                ("_Bloom_DirtTex", Tex::Dirt),
            ],
            output: Tex::Uber,
            size: screen,
        });
    }

    /// The frame's draws in vanilla's order; the last step's output is the frame. With bloom the
    /// uber pass grades the scene itself; without it the chain continues from [`Tex::Graded`].
    pub fn steps(&self, screen: (u32, u32)) -> Vec<Step> {
        let mut out = Vec::new();
        let mut frame = Tex::Graded;
        if let Some(bloom) = self.bloom.filter(Bloom::is_active) {
            self.grade_with_bloom(&bloom, screen, &mut out);
            frame = Tex::Uber;
        }
        if let Some(fxaa) = self.fxaa {
            // Vanilla's uber pass leaves alpha alone (`_colorGradeLumaEnabled` is never set:
            // POST.md § Open), and so does ours: FXAA computes luma itself.
            out.push(fxaa.step(frame, false, screen));
            frame = Tex::Fxaa;
        }
        out.extend(self.sharpen_vignette.and_then(|s| s.step(frame, screen)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_chain_is_in_vanilla_order() {
        let chain = Chain {
            bloom: Some(bloom::vanilla()),
            fxaa: Some(Fxaa::default()),
            sharpen_vignette: Some(SharpenVignette {
                sharpen: true,
                vignette: true,
                ..SharpenVignette::default()
            }),
            grading: Vec::new(),
        };
        let steps = chain.steps((1920, 1080));
        let labels: Vec<&str> = steps.iter().map(|s| s.label).collect();
        let mut want = vec!["colour lut", "bloom prefilter"];
        want.extend(["bloom downsample"; 4]);
        want.extend(["bloom upsample"; 4]);
        want.extend(["overlay uber", "fxaa", "sharpen and vignette"]);
        assert_eq!(labels, want);
        // Fast mode: Prefilter4 / Downsample4 / UpsampleBox.
        assert_eq!((steps[1].pass, steps[2].pass, steps[6].pass), (PassRef::Index(1), PassRef::Index(3), PassRef::Index(5)));
        // The last upsample writes the result at the first level's size, reading that level.
        let up = &steps[9];
        assert_eq!((up.output, up.size), (Tex::Bloom, (960, 600)));
        assert!(up.inputs.contains(&("_BloomTex", Tex::BloomDown(0))) && up.inputs.contains(&("_PostFXSource", Tex::BloomUp(1))));
        let uber = &steps[10];
        assert_eq!(uber.keywords, vec!["_CHROMATIC_ABERRATION", "_BLOOM_ON", "_BLOOM_LOW"]);
        assert_eq!(steps[11].inputs, vec![("_PostFXSource", Tex::Uber)]);
        assert_eq!((steps[12].pass, steps[12].inputs[0].1), (PassRef::Index(2), Tex::Fxaa));
    }

    #[test]
    fn without_bloom_the_chain_starts_from_our_graded_frame() {
        let chain = Chain {
            sharpen_vignette: Some(SharpenVignette {
                vignette: true,
                ..SharpenVignette::default()
            }),
            ..Chain::default()
        };
        let steps = chain.steps((1280, 720));
        assert_eq!(steps.len(), 1);
        assert_eq!((steps[0].pass, steps[0].inputs[0].1), (PassRef::Index(1), Tex::Graded));
        assert!(Chain::default().steps((1280, 720)).is_empty());
        let off = Chain {
            bloom: Some(Bloom::default()),
            ..Chain::default()
        };
        assert!(off.steps((1280, 720)).is_empty());
    }

    #[test]
    fn grading_names_follow_the_post_uniform() {
        let mut rows = [[0.0; 4]; 12];
        rows[0] = [0.7, 1.5, 1.1, 0.9];
        rows[11] = [3.0; 4];
        let g = grading(&rows);
        assert_eq!(g[0], ("_ColorAdjustments", [1.5, 1.1, 0.0, 0.9]));
        assert_eq!((g.len(), g[11]), (12, ("_ShoSegmentB", [3.0; 4])));
    }
}
