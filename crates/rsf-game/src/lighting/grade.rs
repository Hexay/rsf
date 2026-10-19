//! The Rust Render Pipeline's colour chain settings, blended from the scene's global Volumes:
//! auto-exposure limits, post exposure, white balance, contrast (LogC around ACEScc mid grey),
//! lift/gamma/gain, saturation and the Hable "Custom" tone curve. `assets/shaders/rust_post.wgsl`
//! applies them per pixel in the order of Unity's colour-grading LUT bake (the pass shaders are
//! not in the bundles; see docs/client/SKY.md).

use super::hable::{Hable, HableInputs};
use rsf_assets::sky::post::{Param, Volume};
use std::collections::BTreeMap;

const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// Pipeline defaults under every volume (DefaultVolumeProfile's neutral values).
const DEFAULTS: [(&str, Param); 18] = [
    ("AutoExposure.minLuminance", [0.0; 4]),
    ("AutoExposure.maxLuminance", [0.0; 4]),
    ("AutoExposure.exposureCompensation", [1.0, 0.0, 0.0, 0.0]),
    ("AutoExposure.filtering", [50.0, 95.0, 0.0, 0.0]),
    ("ColorAdjustments.postExposure", [0.0; 4]),
    ("ColorAdjustments.contrast", [0.0; 4]),
    ("ColorAdjustments.saturation", [0.0; 4]),
    ("WhiteBalance.temperature", [0.0; 4]),
    ("WhiteBalance.tint", [0.0; 4]),
    ("LiftGammaGain.lift", [1.0, 1.0, 1.0, 0.0]),
    ("LiftGammaGain.gamma", [1.0, 1.0, 1.0, 0.0]),
    ("LiftGammaGain.gain", [1.0, 1.0, 1.0, 0.0]),
    ("ToneMapping.toeStrength", [0.0; 4]),
    ("ToneMapping.toeLength", [0.5, 0.0, 0.0, 0.0]),
    ("ToneMapping.shoulderStrength", [0.0; 4]),
    ("ToneMapping.shoulderLength", [0.5, 0.0, 0.0, 0.0]),
    ("ToneMapping.shoulderAngle", [0.0; 4]),
    ("ToneMapping.gamma", [1.0, 0.0, 0.0, 0.0]),
];

/// Volume parameters after blending the stack.
#[derive(Debug, Clone, PartialEq)]
pub struct PostSettings {
    pub exposure_min_ev: f32,
    pub exposure_max_ev: f32,
    pub exposure_compensation: f32,
    /// Histogram percentiles (0..1) the average luminance is taken between.
    pub filter: [f32; 2],
    pub post_exposure: f32,
    pub wb_lms: [f32; 3],
    pub contrast: f32,
    pub saturation: f32,
    pub lift: [f32; 3],
    pub inv_gamma: [f32; 3],
    pub gain: [f32; 3],
    pub curve: Hable,
}

fn luma(c: [f32; 3]) -> f32 {
    c[0] * LUMA[0] + c[1] * LUMA[1] + c[2] * LUMA[2]
}

/// Unity ColorUtils.ColorBalanceToLMSCoeffs.
pub fn white_balance(temperature: f32, tint: f32) -> [f32; 3] {
    let (t1, t2) = (temperature / 60.0, tint / 60.0);
    let x = 0.31271 - t1 * if t1 < 0.0 { 0.1 } else { 0.05 };
    let y = 2.87 * x - 3.0 * x * x - 0.275_095_08 + t2 * 0.05;
    let (cx, cy, cz) = (x / y, 1.0, (1.0 - x - y) / y);
    let lms = [
        0.7328 * cx + 0.4296 * cy - 0.1624 * cz,
        -0.7036 * cx + 1.6975 * cy + 0.0061 * cz,
        0.0030 * cx + 0.0136 * cy + 0.9834 * cz,
    ];
    let d65 = [0.949_237, 1.035_42, 1.087_28];
    [0, 1, 2].map(|i| d65[i] / lms[i])
}

/// Lift/gamma/gain trackball: the colour minus its luma plus the offset `w`, scaled.
fn trackball(v: Param, scale: f32, plus_one: bool) -> [f32; 3] {
    let l = luma([v[0], v[1], v[2]]);
    let base = if plus_one { 1.0 } else { 0.0 };
    [0, 1, 2].map(|i| (v[i] - l + v[3]) * scale + base)
}

impl PostSettings {
    /// Blends the Volumes in priority order, each overridden parameter lerped by the volume
    /// weight (Unity's VolumeStack), over the pipeline defaults.
    pub fn from_volumes(volumes: &[Volume]) -> Self {
        let mut p: BTreeMap<&str, Param> = DEFAULTS.into_iter().collect();
        for v in volumes.iter().filter(|v| v.weight > 0.0) {
            for c in v.components.iter().filter(|c| c.active) {
                for (name, val) in &c.params {
                    let key = format!("{}.{name}", c.kind);
                    if let Some(slot) = p.get_mut(key.as_str()) {
                        let w = v.weight.min(1.0);
                        *slot = [0, 1, 2, 3].map(|i| slot[i] + (val[i] - slot[i]) * w);
                    }
                }
            }
        }
        let g = |k: &str| p[k];
        let f = |k: &str| p[k][0];
        let filter = g("AutoExposure.filtering");
        Self {
            exposure_min_ev: f("AutoExposure.minLuminance"),
            exposure_max_ev: f("AutoExposure.maxLuminance"),
            exposure_compensation: f("AutoExposure.exposureCompensation"),
            filter: [filter[0] / 100.0, filter[1] / 100.0],
            post_exposure: f("ColorAdjustments.postExposure").exp2(),
            wb_lms: white_balance(f("WhiteBalance.temperature"), f("WhiteBalance.tint")),
            contrast: 1.0 + f("ColorAdjustments.contrast") / 100.0,
            saturation: 1.0 + f("ColorAdjustments.saturation") / 100.0,
            lift: trackball(g("LiftGammaGain.lift"), 0.2, false),
            inv_gamma: trackball(g("LiftGammaGain.gamma"), 0.8, true).map(|v| 1.0 / v.max(1e-3)),
            gain: trackball(g("LiftGammaGain.gain"), 0.8, true),
            curve: Hable::new(HableInputs {
                toe_strength: f("ToneMapping.toeStrength"),
                toe_length: f("ToneMapping.toeLength"),
                shoulder_strength: f("ToneMapping.shoulderStrength"),
                shoulder_length: f("ToneMapping.shoulderLength"),
                shoulder_angle: f("ToneMapping.shoulderAngle"),
                gamma: f("ToneMapping.gamma"),
            }),
        }
    }

    /// Display-linear luminance back to exposed scene luminance (curve and post exposure only).
    pub fn invert_luma(&self, display: f32) -> f32 {
        self.curve.invert(display) / self.post_exposure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_balance_matches_unity() {
        let wb = white_balance(9.0, 0.0);
        for (a, b) in wb.iter().zip([1.01326, 0.99903, 0.93817]) {
            assert!((a - b).abs() < 2e-4, "{wb:?}");
        }
    }

    #[test]
    fn defaults_are_neutral() {
        let p = PostSettings::from_volumes(&[]);
        assert_eq!(p.lift, [0.0; 3]);
        assert_eq!(p.inv_gamma, [1.0; 3]);
        assert_eq!(p.post_exposure, 1.0);
        assert!((p.invert_luma(p.curve.eval(0.3)) - 0.3).abs() < 1e-3);
    }
}
