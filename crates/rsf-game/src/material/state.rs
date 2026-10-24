//! Alpha mode, culling and queue from a material's keywords and its shader's pass state.

use super::props::Props;
use super::surface::{Alpha, BackNormal, Cull};
use rsf_assets::shader::{blend, cull};

/// Unity's blend keywords first (they pick the shader variant), then the main pass's blend
/// factors as the material drives them.
pub fn alpha(p: &mut Props<'_, '_, '_>) -> Alpha {
    p.mark(&["_Mode"]); // editor-only: it only chooses the keywords and factors read below
    if p.keyword("_ALPHATEST_ON") {
        // The pass blends too when its factors say so; only an opaque blend state is honoured.
        if pass_blend(p).is_some_and(|(_, dst)| dst == blend::ZERO) {
            p.mark(&["_SrcBlend", "_DstBlend", "_ZWrite"]);
        }
        return Alpha::Mask(p.float("_Cutoff"));
    }
    p.mark(&["_Cutoff"]); // only the alpha-test variant reads it
    if p.keyword("_ALPHAPREMULTIPLY_ON") {
        p.mark(&["_SrcBlend", "_DstBlend", "_ZWrite"]);
        return Alpha::Premultiplied;
    }
    if p.keyword("_ALPHABLEND_ON") {
        p.mark(&["_SrcBlend", "_DstBlend", "_ZWrite"]);
        return Alpha::Blend;
    }
    let Some((src, dst)) = pass_blend(p) else {
        return Alpha::Opaque;
    };
    if let Some(state) =
        p.sh.and_then(|s| s.main_pass())
            .map(|pass| pass.state.clone())
    {
        for d in [&state.src_blend, &state.dst_blend, &state.z_write] {
            if let Some(name) = &d.property {
                p.mark(&[name.as_str()]);
            }
        }
    }
    match (src, dst) {
        (_, blend::ZERO) => Alpha::Opaque,
        (blend::SRC_ALPHA, blend::ONE_MINUS_SRC_ALPHA) => Alpha::Blend,
        (blend::ONE, blend::ONE_MINUS_SRC_ALPHA) => Alpha::Premultiplied,
        (_, blend::ONE) => Alpha::Additive,
        _ => Alpha::Blend,
    }
}

/// The main pass's (src, dst) blend factors as this material drives them.
fn pass_blend(p: &Props<'_, '_, '_>) -> Option<(f32, f32)> {
    let state = &p.sh?.main_pass()?.state;
    let get = |n: &str| Some(p.peek_float(n));
    Some((state.src_blend.resolve(get), state.dst_blend.resolve(get)))
}

/// `Cull [_Cull]` from the main pass, overridden by Rust's `_DoubleSided` toggle.
pub fn cull(p: &mut Props<'_, '_, '_>) -> Cull {
    let declared = |p: &Props<'_, '_, '_>, n: &str| p.sh.and_then(|s| s.prop(n)).is_some();
    if declared(p, "_DoubleSided") && p.flag("_DoubleSided") {
        p.mark(&["_Cull"]);
        return Cull::Off;
    }
    let state =
        p.sh.and_then(|s| s.main_pass())
            .map(|pass| pass.state.cull.clone());
    let mode = match state {
        Some(d) => {
            if let Some(name) = &d.property {
                p.mark(&[name.as_str()]);
            }
            d.resolve(|n| Some(p.peek_float(n)))
        }
        None => cull::BACK,
    };
    match mode {
        cull::OFF => Cull::Off,
        cull::FRONT => Cull::Front,
        _ => Cull::Back,
    }
}

/// Rust/Standard's `_DoubleSided`: its back faces negate the whole normal.
pub fn double_sided(p: &mut Props<'_, '_, '_>) -> BackNormal {
    let declared = p.sh.and_then(|s| s.prop("_DoubleSided")).is_some();
    if declared && p.flag("_DoubleSided") {
        BackNormal::Flip
    } else {
        BackNormal::Keep
    }
}

/// The material's custom queue, else the shader's.
pub fn queue(p: &Props<'_, '_, '_>) -> i32 {
    match p.m.custom_render_queue {
        q if q >= 0 => q,
        _ => p.sh.map_or(2000, |s| s.queue()),
    }
}
