//! The passes after the uber: FXAA, then SharpenAndVignette.

use super::{POST_FX, PassRef, SHARPEN_VIGNETTE, Step, Tex, texel_size};

/// The `SharpenAndVignette` volume component with the client's two toggles applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SharpenVignette {
    pub sharpen: bool,
    pub strength: f32,
    pub clamp: f32,
    pub vignette: bool,
    pub color: [f32; 3],
    pub center: [f32; 2],
    pub intensity: f32,
    pub smoothness: f32,
    pub roundness: f32,
    pub rounded: bool,
}

impl Default for SharpenVignette {
    /// The component's parameter initialisers.
    fn default() -> Self {
        Self {
            sharpen: false,
            strength: 1.0,
            clamp: 1.0,
            vignette: false,
            color: [0.0; 3],
            center: [0.5; 2],
            intensity: 0.0,
            smoothness: 0.2,
            roundness: 1.0,
            rounded: false,
        }
    }
}

impl SharpenVignette {
    /// port: SharpenAndVignettePass.Record + ConfigureSharpenVignette
    pub(super) fn step(&self, from: Tex, screen: (u32, u32)) -> Option<Step> {
        let pass = match (self.sharpen, self.vignette) {
            (true, true) => 2,
            (true, false) => 0,
            (false, true) => 1,
            (false, false) => return None,
        };
        let (w, h) = (screen.0 as f32, screen.1 as f32);
        let one = |v: f32| [v, 0.0, 0.0, 0.0];
        let roundness = (1.0 - self.roundness) * 6.0 + self.roundness;
        Some(Step {
            label: "sharpen and vignette",
            shader: SHARPEN_VIGNETTE,
            pass: PassRef::Index(pass),
            keywords: Vec::new(),
            globals: vec![
                ("_px", one(1.0 / w)),
                ("_py", one(1.0 / h)),
                ("_strength", one(self.strength)),
                ("_clamp", one(self.clamp)),
                (
                    "_Vignette_Settings",
                    [self.intensity * 3.0, self.smoothness * 5.0, roundness, if self.rounded { w / h } else { 1.0 }],
                ),
                // See `ROWS_TOP_DOWN`.
                ("_Vignette_Center", [self.center[0], 1.0 - self.center[1], 0.0, 0.0]),
                ("_Vignette_Color", [self.color[0], self.color[1], self.color[2], 1.0]),
            ],
            inputs: vec![("_PostFXSource", from)],
            output: Tex::SharpenVignette,
            size: screen,
        })
    }
}

/// `CameraBufferSettings.FxaaSettings`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fxaa {
    /// 0 low, 1 medium, 2 high.
    pub quality: u8,
    pub fixed_threshold: f32,
    pub relative_threshold: f32,
    pub subpixel_blending: f32,
}

impl Default for Fxaa {
    /// `RustRenderPipelineSettings`' initialiser; the quality is unverified (POST.md § Open).
    fn default() -> Self {
        Self {
            quality: 2,
            fixed_threshold: 0.0833,
            relative_threshold: 0.166,
            subpixel_blending: 0.75,
        }
    }
}

impl Fxaa {
    /// port: PostFXPass.ConfigureFxaa + Render. `luma_in_alpha`: the source's alpha holds
    /// sqrt(luma) (vanilla's `keepAlpha` off), else the pass computes luma itself.
    pub(super) fn step(&self, from: Tex, luma_in_alpha: bool, screen: (u32, u32)) -> Step {
        Step {
            label: "fxaa",
            shader: POST_FX,
            pass: PassRef::Name(if luma_in_alpha { "FXAA With Luma" } else { "FXAA" }),
            keywords: match self.quality {
                0 => vec!["FXAA_QUALITY_LOW"],
                1 => vec!["FXAA_QUALITY_MEDIUM"],
                _ => Vec::new(),
            },
            globals: vec![
                ("_FXAAConfig", [self.fixed_threshold, self.relative_threshold, self.subpixel_blending, 0.0]),
                ("_PostFXSource_TexelSize", texel_size(screen)),
            ],
            inputs: vec![("_PostFXSource", from)],
            output: Tex::Fxaa,
            size: screen,
        }
    }
}
