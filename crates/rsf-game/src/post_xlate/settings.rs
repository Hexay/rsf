//! The chain's settings from the install's Volumes: BRP_Bloom off the scene's global stack and
//! SharpenAndVignette off the Volume the client toggles.

use super::chain::{Bloom, SharpenVignette};
use crate::lighting::grade::blend;
use rsf_assets::sky::post::{Param, TextureAt, Volume};

const BLOOM: &str = "BRP_Bloom";
const SHARPEN_VIGNETTE: &str = "SharpenAndVignette";

fn scalar(v: f32) -> Param {
    [v, 0.0, 0.0, 0.0]
}

/// The blended BRP_Bloom component; `dirt_size`: the dirt texture's, if it has one.
pub fn bloom(volumes: &[Volume], dirt_size: Option<(u32, u32)>) -> Bloom {
    let d = Bloom::default();
    let p = blend(volumes, &[
        ("BRP_Bloom.intensity", scalar(d.intensity)),
        ("BRP_Bloom.threshold", scalar(d.threshold)),
        ("BRP_Bloom.softKnee", scalar(d.soft_knee)),
        ("BRP_Bloom.clamp", scalar(d.clamp)),
        ("BRP_Bloom.diffusion", scalar(d.diffusion)),
        ("BRP_Bloom.anamorphicRatio", scalar(d.anamorphic_ratio)),
        ("BRP_Bloom.color", [d.color[0], d.color[1], d.color[2], 1.0]),
        ("BRP_Bloom.fastMode", scalar(0.0)),
        ("BRP_Bloom.dirtIntensity", scalar(d.dirt_intensity)),
    ]);
    let f = |k: &str| p[k][0];
    let c = p["BRP_Bloom.color"];
    Bloom {
        intensity: f("BRP_Bloom.intensity"),
        threshold: f("BRP_Bloom.threshold"),
        soft_knee: f("BRP_Bloom.softKnee"),
        clamp: f("BRP_Bloom.clamp"),
        diffusion: f("BRP_Bloom.diffusion"),
        anamorphic_ratio: f("BRP_Bloom.anamorphicRatio"),
        color: [c[0], c[1], c[2]],
        fast_mode: f("BRP_Bloom.fastMode") > 0.0,
        dirt_intensity: f("BRP_Bloom.dirtIntensity"),
        dirt_size,
    }
}

/// The dirt texture of the highest-priority Volume that overrides it.
pub fn bloom_dirt(volumes: &[Volume]) -> Option<TextureAt> {
    volumes
        .iter()
        .rev()
        .filter(|v| v.weight > 0.0)
        .filter_map(|v| v.component(BLOOM))
        .filter(|c| c.active)
        .find_map(|c| c.textures.get("dirtTexture").copied())
}

/// The SharpenAndVignette component of `volume` with the client's `effects.sharpen` and
/// `effects.vignet` in place of its two toggles; None with both off or no such component.
pub fn sharpen_vignette(volume: Option<&Volume>, sharpen: bool, vignette: bool) -> Option<SharpenVignette> {
    let c = volume?.component(SHARPEN_VIGNETTE)?;
    if !(sharpen || vignette) {
        return None;
    }
    let d = SharpenVignette::default();
    let f = |k: &str, default: f32| c.params.get(k).map_or(default, |p| p[0]);
    let color = c.params.get("vignetteColor").map_or(d.color, |p| [p[0], p[1], p[2]]);
    let center = c.params.get("vignetteCenter").map_or(d.center, |p| [p[0], p[1]]);
    Some(SharpenVignette {
        sharpen,
        strength: f("strength", d.strength),
        clamp: f("clamp", d.clamp),
        vignette,
        color,
        center,
        intensity: f("vignetteIntensity", d.intensity),
        smoothness: f("vignetteSmoothness", d.smoothness),
        roundness: f("vignetteRoundness", d.roundness),
        rounded: f("vignetteRounded", 0.0) > 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsf_assets::sky::post::Component;

    fn volume(kind: &str, params: &[(&str, Param)]) -> Volume {
        Volume {
            profile: "p".into(),
            priority: 0.0,
            weight: 1.0,
            components: vec![Component {
                kind: kind.into(),
                active: true,
                params: params.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                textures: Default::default(),
            }],
        }
    }

    #[test]
    fn bloom_overrides_land_on_the_defaults() {
        let v = volume(BLOOM, &[("intensity", scalar(0.15)), ("fastMode", scalar(1.0)), ("clamp", scalar(15.0))]);
        let b = bloom(&[v], Some((8, 4)));
        assert_eq!((b.intensity, b.clamp, b.fast_mode, b.dirt_size), (0.15, 15.0, true, Some((8, 4))));
        assert_eq!((b.threshold, b.soft_knee, b.color), (1.0, 0.5, [1.0; 3]));
        assert!(!bloom(&[], None).is_active());
    }

    #[test]
    fn the_convars_replace_the_components_toggles() {
        let v = volume(SHARPEN_VIGNETTE, &[
            ("applySharpen", scalar(1.0)),
            ("strength", scalar(3.0)),
            ("vignetteIntensity", scalar(0.08)),
        ]);
        assert_eq!(sharpen_vignette(Some(&v), false, false), None);
        assert_eq!(sharpen_vignette(None, true, true), None);
        let s = sharpen_vignette(Some(&v), false, true);
        assert!(s.is_some_and(|s| !s.sharpen && s.vignette && s.strength == 3.0 && s.intensity == 0.08));
    }
}
