//! The per-shader switch between the hand-ported WGSL path and the translated vanilla G-buffer
//! pass. Bevy-free: shader-oracle's `xlate-sweep` picks its shaders with the same rule.
//! docs/client/MATERIALS-XLATE.md § Switch.

use crate::material::family::family_of;
use crate::material::surface::Family;
use rsf_assets::shader::Shader;

/// `--materials auto|ported|xlate`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Force {
    /// Unported shaders with a DEFERRED pass translate, the rest stay hand-ported.
    #[default]
    Auto,
    Ported,
    /// Every shader with a DEFERRED pass translates, hand-ported families too (A/B).
    Xlate,
}

impl Force {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "auto" => Ok(Self::Auto),
            "ported" => Ok(Self::Ported),
            "xlate" => Ok(Self::Xlate),
            other => Err(format!("--materials: unknown path {other} (auto, ported, xlate)")),
        }
    }
}

/// Unported shaders with a DEFERRED pass that stay on the fallback mapping, and why.
pub const HELD: &[(&str, &str)] = &[
    ("Custom/CarvablePumpkin", "hull and domain stages"),
    ("Custom/CarvablePumpkinLOD", "the pixel stage reads an input the vertex stage does not write"),
    ("Developer/LocalCoord Diffuse (Metallic)", "projects on object-space position, which our meshes mirror"),
    ("Developer/LocalCoord Diffuse (Specular)", "projects on object-space position, which our meshes mirror"),
];

/// The first DEFERRED pass as (sub-shader, pass).
pub fn deferred_pass(sh: &Shader) -> Option<(usize, usize)> {
    sh.sub_shaders.iter().enumerate().find_map(|(si, s)| {
        s.passes
            .iter()
            .position(|p| p.tags.iter().any(|(k, v)| k.eq_ignore_ascii_case("LightMode") && v == "DEFERRED"))
            .map(|pi| (si, pi))
    })
}

pub fn held(shader: &str) -> Option<&'static str> {
    HELD.iter().find(|(name, _)| *name == shader).map(|(_, why)| *why)
}

/// Whether materials on `sh` draw through the translated pass.
pub fn translated(sh: &Shader, force: Force) -> bool {
    let capable = deferred_pass(sh).is_some();
    match force {
        Force::Ported => false,
        Force::Xlate => capable,
        Force::Auto => capable && family_of(&sh.name) == Family::Fallback && held(&sh.name).is_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_parses_the_three_paths() {
        assert_eq!(Force::parse("auto"), Ok(Force::Auto));
        assert_eq!(Force::parse("ported"), Ok(Force::Ported));
        assert_eq!(Force::parse("xlate"), Ok(Force::Xlate));
        assert!(Force::parse("vanilla").is_err());
    }
}
