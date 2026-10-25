//! The captured post inputs: `_AutoExposureTex` as a fixed exposure and RRP's colour-grading
//! globals (the names `passdump::inputs::grading` reports ours under) over our `RustPost`.

use super::capture::SceneValues;
use crate::lighting::post::RustPost;
use bevy::math::Vec4;

/// Captured components where finite; the rest (3-wide fields' w) stays ours.
fn set(slot: &mut Vec4, v: [f32; 4]) {
    for (i, c) in v.into_iter().enumerate() {
        if c.is_finite() {
            slot[i] = c;
        }
    }
}

/// Writes the captured grading into `p`; returns the global names applied.
pub fn apply_grading(s: &SceneValues, p: &mut RustPost) -> Vec<&'static str> {
    let mut used = Vec::new();
    if let Some(c) = s.get("_ColorAdjustments") {
        set(&mut p.exposure, [f32::NAN, c[0], c[1], c[3]]);
        used.push("_ColorAdjustments");
    }
    for (name, slot) in [
        ("_WhiteBalance", &mut p.wb_lms),
        ("_Lift", &mut p.lift),
        ("_InvGamma", &mut p.inv_gamma),
        ("_Gain", &mut p.gain),
        ("_CustomToneCurve", &mut p.curve),
        ("_ToeSegmentA", &mut p.toe_a),
        ("_ToeSegmentB", &mut p.toe_b),
        ("_MidSegmentA", &mut p.mid_a),
        ("_MidSegmentB", &mut p.mid_b),
        ("_ShoSegmentA", &mut p.shoulder_a),
        ("_ShoSegmentB", &mut p.shoulder_b),
    ] {
        if let Some(v) = s.get(name) {
            set(slot, v);
            used.push(name);
        }
    }
    used
}
