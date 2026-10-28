//! Shaders without a family: albedo, normal, tint, cutout/transparency and emission by the
//! property names most shaders share.

use super::props::Props;
use super::standard::emission_color;
use super::state;
use super::surface::{Alpha, Family, Surface, Workflow};
use rsf_assets::material::{ALBEDO_SLOTS, NORMAL_SLOTS, TINT_SLOTS};
use rsf_assets::upload::Role;

/// Unity's AlphaTest queue; cutout shaders without `_ALPHATEST_ON` sit here.
const QUEUE_ALPHA_TEST: i32 = 2450;
const QUEUE_TRANSPARENT: i32 = 3000;

pub fn map(p: &mut Props<'_, '_, '_>) -> Surface {
    let mut s = Surface::new(Family::Fallback);
    s.albedo = p.first_texture(ALBEDO_SLOTS, Role::Color);
    if let Some(t) = s.albedo {
        s.main_st = t.st;
    }
    s.normal = p.first_texture(NORMAL_SLOTS, Role::Normal).map(|t| t.image);
    if let Some(tint) = TINT_SLOTS
        .iter()
        .find(|n| p.declared(n) && p.m.color(n).is_some())
    {
        s.tint = p.color(tint);
    }
    if p.declared("_Glossiness") || p.declared("_Metallic") {
        let workflow = Workflow::Metallic {
            metallic: if p.declared("_Metallic") { p.float("_Metallic") } else { 0.0 },
            smoothness: if p.declared("_Glossiness") { p.float("_Glossiness") } else { 0.5 },
        };
        s.workflow = workflow;
    }
    if p.m.valid_keywords.iter().any(|k| k == "_EMISSION") {
        p.mark(&["_EMISSION"]);
        emission_color(p, &mut s);
        s.emission_map = p
            .texture("_EmissionMap", Role::Color)
            .map(|t| super::surface::Tex { st: s.main_st, ..t });
    }
    s.queue = state::queue(p);
    s.cull = state::cull(p);
    s.alpha = alpha(p, s.queue);
    s
}

fn alpha(p: &mut Props<'_, '_, '_>, queue: i32) -> Alpha {
    let render_type = p.sh.and_then(|s| s.tag("RenderType")).unwrap_or_default();
    let cutout = render_type.eq_ignore_ascii_case("TransparentCutout")
        || (QUEUE_ALPHA_TEST..QUEUE_TRANSPARENT).contains(&queue);
    let has_cutoff = p.sh.and_then(|s| s.prop("_Cutoff")).is_some();
    match state::alpha(p) {
        Alpha::Opaque if cutout && has_cutoff => Alpha::Mask(p.float("_Cutoff")),
        Alpha::Opaque if cutout => Alpha::Mask(0.5),
        Alpha::Opaque if queue >= QUEUE_TRANSPARENT => {
            let name =
                p.sh.map(|s| s.name.to_ascii_lowercase())
                    .unwrap_or_default();
            if name.contains("additive") {
                Alpha::Additive
            } else {
                Alpha::Blend
            }
        }
        a => a,
    }
}
