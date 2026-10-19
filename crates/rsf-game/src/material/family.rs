//! Shader name -> family mapping, and what a mapping left unconsumed (`--material-report`).

use super::props::{LoadTexture, Props};
use super::surface::{Family, Surface};
use super::{blend, fallback, foliage, standard};
use rsf_assets::shader::{Shader, usage};
use rsf_assets::typed::Material;
use std::collections::BTreeSet;

pub fn family_of(shader: &str) -> Family {
    if shader.starts_with("Core/Foliage") {
        return Family::Foliage;
    }
    if !shader.starts_with("Rust/Standard") {
        return Family::Fallback;
    }
    if shader.contains("Blend 4-Way") {
        Family::Blend4Way
    } else if shader.contains("Blend Layer") {
        Family::BlendLayer
    } else if shader.contains("Terrain Blend") {
        Family::TerrainBlend
    } else if shader.contains("Packed Mask Blend") || shader == "Rust/Standard Terrain" {
        Family::Fallback
    } else {
        Family::Standard
    }
}

pub struct Mapped {
    pub surface: Surface,
    /// Active properties and enabled keywords the mapping did not consume.
    pub unconsumed: Vec<String>,
}

/// Maps a material onto a [`Surface`]; `load` turns texture slots into image indices.
pub fn map(m: &Material<'_>, sh: Option<&Shader>, load: &mut LoadTexture<'_>) -> Mapped {
    let mut p = Props::new(m, sh, load);
    let name = sh.map_or("", |s| s.name.as_str());
    let spec = name.contains("(Specular setup)");
    let surface = match family_of(name) {
        Family::Standard => standard::map(&mut p, spec),
        Family::Blend4Way => blend::four_way(&mut p, spec),
        Family::BlendLayer => blend::blend_layer(&mut p, spec),
        Family::TerrainBlend => blend::terrain_blend(&mut p, spec),
        Family::Foliage => foliage::map(&mut p),
        Family::Fallback => fallback::map(&mut p),
    };
    let unconsumed = sh.map_or_else(Vec::new, |sh| unconsumed(m, sh, &p.consumed));
    Mapped {
        surface,
        unconsumed,
    }
}

/// `[Toggle]`/`[KeywordEnum]` properties only pick keywords: they count as consumed when the
/// mapping branched on any keyword they drive. Values under a switched-off feature are inert.
fn unconsumed(m: &Material<'_>, sh: &Shader, consumed: &BTreeSet<String>) -> Vec<String> {
    let off = disabled_prefixes(m, sh);
    let inert = |name: &str| {
        let upper = name.to_ascii_uppercase();
        off.iter()
            .any(|(prop, kw)| name.starts_with(prop.as_str()) || upper.starts_with(kw.as_str()))
    };
    let is_consumed = |name: &str| {
        consumed.contains(name)
            || inert(name)
            || sh
                .prop(name)
                .is_some_and(|p| p.keywords().iter().any(|k| consumed.contains(k)))
    };
    let props = usage::active_properties(m, sh)
        .into_iter()
        .map(|(n, _)| n)
        .filter(|n| !is_consumed(n));
    let keywords = usage::active_keywords(m, sh)
        .into_iter()
        .filter(|k| !consumed.contains(*k) && !inert(k));
    props.chain(keywords).map(str::to_string).collect()
}

/// Name prefixes of features whose `[Toggle]` keyword is off, as (property prefix, keyword
/// prefix): `_DetailLayer` off makes `_Detail*` and `_DETAIL*` inert; `_EMISSION` off makes
/// `_Emission*` inert. Relies on Rust's naming of a feature's properties after its toggle.
fn disabled_prefixes(m: &Material<'_>, sh: &Shader) -> Vec<(String, String)> {
    let on = |k: &str| m.valid_keywords.iter().any(|v| v == k);
    let mut out: Vec<(String, String)> = sh
        .props
        .iter()
        .filter(|p| p.has_attribute("Toggle") || p.has_attribute("MaterialToggle"))
        .filter_map(|p| {
            let kw = p.keywords().into_iter().next()?;
            if on(&kw) || !sh.keywords.contains(&kw) {
                return None;
            }
            let name = p.name.as_str();
            let stem = name
                .strip_suffix("Layer")
                .or_else(|| name.strip_suffix("Enabled"))
                .unwrap_or(name)
                .to_string();
            let kw_stem = kw.strip_suffix("_ON").unwrap_or(&kw);
            let kw_stem = kw_stem
                .strip_suffix("LAYER")
                .or_else(|| kw_stem.strip_suffix("ENABLED"))
                .unwrap_or(kw_stem)
                .to_string();
            Some((stem, kw_stem))
        })
        .collect();
    if sh.keywords.iter().any(|k| k == "_EMISSION") && !on("_EMISSION") {
        out.push(("_Emission".into(), "_EMISSION".into()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_by_shader_name() {
        assert_eq!(family_of("Rust/Standard"), Family::Standard);
        assert_eq!(
            family_of("Rust/Standard (Specular setup)"),
            Family::Standard
        );
        assert_eq!(family_of("Rust/Standard Cloth"), Family::Standard);
        assert_eq!(family_of("Rust/Standard Blend 4-Way"), Family::Blend4Way);
        assert_eq!(
            family_of("Rust/Standard Blend 4-Way (Specular setup)"),
            Family::Blend4Way
        );
        assert_eq!(family_of("Rust/Standard Blend Layer"), Family::BlendLayer);
        assert_eq!(
            family_of("Rust/Standard Terrain Blend (Specular setup)"),
            Family::TerrainBlend
        );
        assert_eq!(family_of("Core/Foliage"), Family::Foliage);
        assert_eq!(family_of("Core/Foliage Billboard"), Family::Foliage);
        assert_eq!(family_of("Particles/Additive"), Family::Fallback);
        assert_eq!(family_of("Standard"), Family::Fallback);
    }
}
