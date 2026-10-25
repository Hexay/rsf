//! The captured TOD, light and ambient globals written over our evaluated `SkyFrame`, each in
//! the form our pipeline consumes (inverse of what `passdump::inputs` reports for them).

use super::capture::SceneValues;
use crate::sky::state::SkyFrame;

/// Inverse of `lighting::gamma_to_linear`.
fn linear_to_gamma(v: f32) -> f32 {
    if v <= 0.0031308 {
        v * 12.92
    } else if v < 1.0 {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    } else {
        v.powf(1.0 / 2.2)
    }
}

/// Inverse of `sky::state::to_linear` (sRGB encode, no pow-2.2 branch: it is `Color.linear`).
fn to_srgb(v: f32) -> f32 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.max(0.0).powf(1.0 / 2.4) - 0.055 }
}

/// Writes every captured value `f` has a slot for; returns the global names applied.
pub fn apply(s: &SceneValues, f: &mut SkyFrame) -> Vec<&'static str> {
    let mut used = Vec::new();
    let mut v3 = |name: &'static str, slot: &mut [f32; 3]| {
        if let Some(v) = s.v3(name) {
            *slot = v;
            used.push(name);
        }
    };
    // A scene's identified draws need not include the TOD world-space names; the sky dome's
    // local frame is the world's (captures show identical values where both exist).
    for (names, slot) in [
        (["TOD_SunDirection", "TOD_LocalSunDirection"], &mut f.sun_dir),
        (["TOD_LightDirection", "_WorldSpaceLightPos0"], &mut f.light_dir),
        (["TOD_MoonDirection", "TOD_LocalMoonDirection"], &mut f.moon_dir),
    ] {
        if let Some(n) = names.into_iter().find(|n| s.get(n).is_some()) {
            v3(n, slot);
        }
    }
    v3("TOD_FogColor", &mut f.fog_color);
    let sc = &mut f.scatter;
    v3("TOD_LocalSunDirection", &mut sc.sun);
    v3("TOD_LocalMoonDirection", &mut sc.moon);
    v3("TOD_SunSkyColor", &mut sc.sun_sky);
    v3("TOD_MoonSkyColor", &mut sc.moon_sky);
    v3("TOD_MoonHaloColor", &mut sc.moon_halo);
    v3("TOD_GroundColor", &mut sc.ground);
    v3("TOD_FogColor", &mut sc.fog);
    v3("TOD_kBetaMie", &mut sc.k.beta_mie);
    let mut x = |name: &'static str, slot: &mut f32| {
        if let Some(v) = s.x(name) {
            *slot = v;
            used.push(name);
        }
    };
    x("TOD_MoonHaloPower", &mut sc.moon_halo_power);
    x("TOD_Fogginess", &mut sc.fogginess);
    x("TOD_Brightness", &mut sc.brightness);
    x("TOD_Contrast", &mut sc.contrast);
    x("TOD_NightBrightness", &mut sc.night_brightness);
    x("TOD_NightContrast", &mut sc.night_contrast);
    x("_TOD_LerpValue", &mut f.lerp);
    for (name, slot) in [("TOD_kSun", &mut sc.k.k_sun), ("TOD_k4PI", &mut sc.k.k_4pi)] {
        if let Some(v) = s.get(name).filter(|v| v.iter().all(|c| c.is_finite())) {
            *slot = v;
            used.push(name);
        }
    }
    // `_LightColor0` = GammaToLinear(colour x intensity), w = intensity (`lighting::sun_linear`).
    if let Some([r, g, b, w]) = s.get("_LightColor0").filter(|v| v[3] > 0.0) {
        f.light_intensity = w;
        f.light_color = [r, g, b].map(|c| linear_to_gamma(c) / w);
        used.push("_LightColor0");
    }
    // A flat ambient: SH band 0 (`.w`) = Color.linear x multiplier (`lighting::ambient_linear`).
    if let (Some(r), Some(g), Some(b)) = (s.get("ambient_SHAr"), s.get("ambient_SHAg"), s.get("ambient_SHAb")) {
        f.ambient_color = [r[3], g[3], b[3]].map(to_srgb);
        f.ambient_intensity = 1.0;
        used.push("ambient_SHA*");
    }
    used
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lighting::gamma_to_linear;
    use crate::sky::state::to_linear;

    #[test]
    fn inverses_round_trip() {
        for v in [0.001f32, 0.02, 0.3, 0.9, 1.0, 6.0, 51.5] {
            assert!((gamma_to_linear(linear_to_gamma(v)) - v).abs() < 1e-4 * v.max(1.0), "{v}");
        }
        for v in [0.0f32, 0.001, 0.0228, 0.5, 1.0] {
            assert!((to_linear([to_srgb(v); 3])[0] - v).abs() < 1e-5, "{v}");
        }
    }
}
