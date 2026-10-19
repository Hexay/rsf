//! Core/Foliage and Core/Foliage Billboard: clipped albedo, normal, roughness/specular and
//! translucency. Wind, tint/biome variation, SH occlusion and billboard rotation need vertex
//! animation or world data and are left to the foliage pipeline.

use super::props::Props;
use super::state;
use super::surface::{Alpha, Family, Surface, Workflow};
use rsf_assets::upload::Role;

pub fn map(p: &mut Props<'_, '_, '_>) -> Surface {
    let mut s = Surface::new(Family::Foliage);
    // `_BaseColor` is not a tint (bluish/dark on green leaves, default 0.1 grey); left unread
    // until its role is known.
    s.albedo = p.texture("_BaseColorMap", Role::Color);
    if let Some(t) = s.albedo {
        s.main_st = t.st;
    }
    s.normal = p.texture("_NormalMap", Role::Normal).map(|t| t.image);
    s.normal_scale = p.float("_NormalScale");
    s.workflow = Workflow::Metallic {
        metallic: 0.0,
        smoothness: 1.0 - p.float("_Roughness"),
    };
    s.reflectance = p.float("_Specular");
    let [r, g, b, _] = p.color("_Translucency");
    // Bevy's diffuse transmission takes light from behind thin leaves; scaled to stay subtle.
    s.translucency = ((r + g + b) / 3.0 * 0.5).clamp(0.0, 1.0);
    p.keyword("_OPACITYMASK_ON");
    s.alpha = Alpha::Mask(p.float("_OpacityMaskClip"));
    s.cull = state::cull(p);
    p.mark(&["_TwoSided"]); // two-sided lighting: Bevy flips back-face normals when cull is off
    s.queue = state::queue(p);
    s
}
