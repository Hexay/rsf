//! Core/Foliage and Core/Foliage Billboard: clipped albedo, normal, roughness/specular, vertex
//! occlusion and translucency. Wind, tint/biome variation, SH occlusion and billboard rotation
//! need vertex animation or world data and are left to the foliage pipeline.

use super::props::Props;
use super::standard::srgb_to_linear;
use super::state;
use super::surface::{Alpha, Family, Foliage, Surface, VertexApply, Workflow};
use rsf_assets::upload::Role;

/// Bevy diffuse transmission per unit of Rust translucency: light from behind thin leaves,
/// kept subtle (Bevy's transmission is not Rust's translucency model).
const TRANSMISSION_SCALE: f32 = 0.5;

pub fn map(p: &mut Props<'_, '_, '_>) -> Surface {
    let mut s = Surface::new(Family::Foliage);
    let [r, g, b, _] = p.color("_BaseColor").map(gamma_tint);
    s.tint = [r, g, b, 1.0];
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
    // F0 = 0.08 * _Specular; Bevy's F0 = 0.16 * reflectance^2.
    s.reflectance = (p.float("_Specular").max(0.0) / 2.0).sqrt();
    s.vertex_alpha = VertexApply::Occlusion(p.float("_VertexOcclusionStrength"));
    let [r, g, b, _] = p.color("_Translucency");
    let translucency = [r, g, b].map(srgb_to_linear);
    s.translucency =
        (translucency.iter().sum::<f32>() / 3.0 * TRANSMISSION_SCALE).clamp(0.0, 1.0);
    s.foliage = Some(Foliage {
        translucency,
        map: p.texture("_TranslucencyMap", Role::Color).map(|t| t.image),
        transmission_scale: TRANSMISSION_SCALE,
    });
    p.keyword("_OPACITYMASK_ON");
    s.alpha = Alpha::Mask(p.float("_OpacityMaskClip"));
    s.cull = state::cull(p);
    p.mark(&["_TwoSided"]); // two-sided lighting: Bevy flips back-face normals when cull is off
    s.queue = state::queue(p);
    s
}

/// The sRGB value whose linearisation is Unity's `LinearToGammaSpace(_BaseColor)`: the shader
/// multiplies the albedo by the colour as authored (approximately), not by its linear upload.
fn gamma_tint(c: f32) -> f32 {
    let gamma = (1.055 * srgb_to_linear(c).max(0.0).powf(1.0 / 2.4) - 0.055).max(0.0);
    linear_to_srgb(gamma)
}

fn linear_to_srgb(l: f32) -> f32 {
    if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamma_tint_linearises_to_the_authored_colour() {
        for c in [0.0, 0.02, 0.1, 0.5, 1.0] {
            let authored = (1.055 * srgb_to_linear(c).powf(1.0 / 2.4) - 0.055).max(0.0);
            assert!((srgb_to_linear(gamma_tint(c)) - authored).abs() < 1e-5, "{c}");
        }
    }
}
