//! The per-shader switch between the hand-ported WGSL path and the translated vanilla G-buffer
//! pass. Bevy-free: shader-oracle's `xlate-sweep` picks its shaders with the same rule.
//! docs/client/MATERIALS-XLATE.md § Switch.

use crate::material::family::family_of;
use crate::material::surface::Family;
use rsf_assets::shader::{Pass, Shader};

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

const NOT_FORWARD: [&str; 5] = ["SHADOWCASTER", "META", "MOTIONVECTORS", "DEFERRED", "PREPASSBASE"];
/// LightModes of the forward passes drawn so far: unlit and legacy vertex-lit.
const FORWARD_DRAWN: [&str; 2] = ["ALWAYS", "VERTEX"];

fn light_mode(p: &Pass) -> &str {
    let tag = p.tags.iter().find(|(k, _)| k.eq_ignore_ascii_case("LightMode"));
    tag.map_or("ALWAYS", |(_, v)| v.as_str())
}

/// The first pass Unity's forward path would draw, as (sub-shader, pass).
pub fn forward_pass(sh: &Shader) -> Option<(usize, usize)> {
    let sub = sh.sub_shaders.first()?;
    let at = sub.passes.iter().position(|p| p.kind == 0 && !NOT_FORWARD.iter().any(|m| m.eq_ignore_ascii_case(light_mode(p))))?;
    Some((0, at))
}

/// Whether materials on `sh` draw through their translated forward pass: an unported shader
/// without a DEFERRED pass whose forward pass is in [`FORWARD_DRAWN`] and which grabs no copy
/// of the screen.
pub fn forward(sh: &Shader, force: Force) -> Option<(usize, usize)> {
    let pass = forward_pass(sh)?;
    let passes = &sh.sub_shaders[pass.0].passes;
    let drawn = FORWARD_DRAWN.iter().any(|m| m.eq_ignore_ascii_case(light_mode(&passes[pass.1])));
    let grabs = passes.iter().any(|p| p.kind == 2);
    let unported = family_of(&sh.name) == Family::Fallback && deferred_pass(sh).is_none();
    (force != Force::Ported && unported && drawn && !grabs).then_some(pass)
}

pub fn held(shader: &str) -> Option<&'static str> {
    HELD.iter().find(|(name, _)| *name == shader).map(|(_, why)| *why)
}

/// Hand-ported shaders whose port lacks a layer: (shader, keyword that turns the layer on, what
/// it is). Their materials with the keyword translate.
pub const PORT_GAPS: &[(&str, &str, &str)] = &[
    ("Rust/Standard Cloth", "_MICROFIBERFUZZLAYER_ON", "microfiber fuzz layer"),
    ("Rust/Standard Cloth (Specular setup)", "_MICROFIBERFUZZLAYER_ON", "microfiber fuzz layer"),
];

/// The keyword whose materials on `shader` leave its hand port.
pub fn port_gap(shader: &str) -> Option<&'static str> {
    PORT_GAPS.iter().find(|(name, ..)| *name == shader).map(|(_, keyword, _)| *keyword)
}

/// Whether a material on `sh` with `keywords` enabled draws through the translated pass.
pub fn translated(sh: &Shader, keywords: &[&str], force: Force) -> bool {
    let capable = deferred_pass(sh).is_some();
    let unported = family_of(&sh.name) == Family::Fallback && held(&sh.name).is_none();
    let gap = port_gap(&sh.name).is_some_and(|k| keywords.contains(&k));
    match force {
        Force::Ported => false,
        Force::Xlate => capable,
        Force::Auto => capable && (unported || gap),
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
