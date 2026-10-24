//! Core/Foliage and Core/Foliage Billboard: clipped albedo, normal, roughness/specular, vertex
//! occlusion and translucency. Wind, tint/biome variation, SH occlusion and billboard rotation
//! need vertex animation or world data and are left to the foliage pipeline.

use super::props::Props;
use super::standard::srgb_to_linear;
use super::state;
use super::surface::{Alpha, BackNormal, Family, Foliage, Surface, VertexApply, Workflow};
use rsf_assets::upload::Role;

/// Bevy diffuse transmission per unit of Rust translucency: light from behind thin leaves,
/// kept subtle (Bevy's transmission is not Rust's translucency model).
const TRANSMISSION_SCALE: f32 = 0.5;

pub fn map(p: &mut Props<'_, '_, '_>) -> Surface {
    let mut s = Surface::new(Family::Foliage);
    let [r, g, b, _] = p
        .color("_BaseColor")
        .map(|c| linear_to_srgb(base_color_multiplier(c)));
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
    s.translucency = (translucency.iter().sum::<f32>() / 3.0 * TRANSMISSION_SCALE).clamp(0.0, 1.0);
    s.foliage = Some(Foliage {
        translucency,
        map: p.texture("_TranslucencyMap", Role::Color).map(|t| t.image),
        transmission_scale: TRANSMISSION_SCALE,
    });
    p.keyword("_OPACITYMASK_ON");
    s.alpha = Alpha::Mask(p.float("_OpacityMaskClip"));
    s.cull = state::cull(p);
    if p.float("_TwoSided") > 0.0 {
        s.back_normal = BackNormal::FlipZ;
    }
    s.queue = state::queue(p);
    s
}

/// Linear albedo multiplier of Core/Foliage's serialized `_BaseColor`: the pixel shader applies
/// `max(1.055 * u^(1/2.4) - 0.055, 0)` to the uniform `u`, taken here as the serialized value.
/// Gotcha: a calibration, not the upload: the client uploads `u` linearised (multiplier = c,
/// about 0.11 vs 0.37 on ground plants), but that is ~3x darker than vanilla's frames; the
/// missing factor is unidentified (docs/client/FIDELITY.md § Colour uploads). Shared by prefab
/// foliage and the grass renderer.
pub fn base_color_multiplier(c: f32) -> f32 {
    (1.055 * c.max(0.0).powf(1.0 / 2.4) - 0.055).max(0.0)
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
    fn tint_linearises_to_the_shader_multiplier() {
        for c in [0.0, 0.02, 0.113, 0.5, 1.0] {
            let tint = linear_to_srgb(base_color_multiplier(c));
            assert!(
                (srgb_to_linear(tint) - base_color_multiplier(c)).abs() < 1e-5,
                "{c}"
            );
        }
        assert!((base_color_multiplier(0.113) - 0.371).abs() < 0.002);
    }
}
