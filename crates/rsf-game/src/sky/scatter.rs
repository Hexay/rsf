//! TOD's atmospheric scattering (O'Neil-style, two samples per view ray) as Rust's
//! `Hidden/Time of Day/Scattering` pass runs it per sky pixel: the TOD_Sky C# model plus the GPU
//! differences (renormalised clamped ray, night brightness/contrast, halo power 1/HaloSize,
//! ground blend). `assets/shaders/rust_sky.wesl` is the same maths; keep the two in step.

use rsf_assets::sky::tod::Atmosphere;

type V3 = [f32; 3];

/// Inner/outer radius terms and scale terms (TOD_Sky.UpdateScattering's kRadius/kScale).
pub const RADIUS: [f32; 4] = [1.0, 1.0, 1.025, 1.050625];
pub const SCALE: [f32; 4] = [40.00004, 0.25, 160.00015, 0.0001];
/// 1 / wavelength^4 for 680/550/440 nm, as TOD hard-codes them.
const INV_WAVELENGTH4: V3 = [5.270_164_5, 9.473_284, 19.643_803];

/// The per-atmosphere constants (kBetaMie, kSun, k4PI).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Constants {
    pub beta_mie: V3,
    pub k_sun: [f32; 4],
    pub k_4pi: [f32; 4],
}

/// port: TOD_Sky.UpdateScattering
pub fn constants(a: &Atmosphere) -> Constants {
    let g = -a.directionality;
    let g2 = g * g;
    let mie = 0.002 * a.mie;
    let ray = 0.002 * a.rayleigh;
    let w = INV_WAVELENGTH4;
    let four_pi = 4.0 * std::f32::consts::PI;
    Constants {
        beta_mie: [1.5 * ((1.0 - g2) / (2.0 + g2)), 1.0 + g2, 2.0 * g],
        k_sun: [
            ray * 40.0 * w[0],
            ray * 40.0 * w[1],
            ray * 40.0 * w[2],
            mie * 40.0,
        ],
        k_4pi: [
            ray * four_pi * w[0],
            ray * four_pi * w[1],
            ray * four_pi * w[2],
            mie * four_pi,
        ],
    }
}

/// Everything the scattering reads besides the view direction (TOD colour values as stored).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inputs {
    pub k: Constants,
    /// Sun direction in the dome's frame (Unity axes).
    pub sun: V3,
    pub moon: V3,
    pub sun_sky: V3,
    pub moon_sky: V3,
    pub moon_halo: V3,
    /// 1 / Moon.HaloSize.
    pub moon_halo_power: f32,
    /// TOD GroundColor (= the ambient colour), blended in below the horizon.
    pub ground: V3,
    pub fog: V3,
    pub fogginess: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub night_brightness: f32,
    pub night_contrast: f32,
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn scale(cos: f32) -> f32 {
    let x = 1.0 - cos;
    0.25 * (-0.00287 + x * (0.459 + x * (3.83 + x * (-6.8 + x * 5.25)))).exp()
}

/// The sky colour toward unit `dir` (linear HDR). `direct` adds the sun's Mie lobe and the moon
/// halo (the main view always has them; the reflection skybox has neither).
pub fn color(i: &Inputs, dir: V3, direct: bool) -> V3 {
    let up = [dir[0], dir[1].max(0.0), dir[2]];
    let len = dot(up, up).sqrt().max(1e-6);
    let ray = up.map(|c| c / len);
    let [r_in, r_in2, _, r_out2] = RADIUS;
    let [scale_x, _, scale_depth, cam_h] = SCALE;
    let cam = [0.0, r_in + cam_h, 0.0];
    let far = (r_out2 + r_in2 * ray[1] * ray[1] - r_in2).sqrt() - r_in * ray[1];
    let start = (scale_depth * -cam_h).exp() * scale(dot(ray, cam) / (r_in + cam_h));
    let seg = far / 2.0;
    let step = ray.map(|d| d * seg);
    let mut p = [0, 1, 2].map(|c| cam[c] + step[c] * 0.5);
    let mut acc = [0.0f32; 3];
    for _ in 0..2 {
        let h = dot(p, p).sqrt().max(1.0);
        let depth = (scale_depth * (r_in - h)).exp();
        let scatter = start + depth * (scale(dot(i.sun, p) / h) - scale(dot(ray, p) / h));
        for c in 0..3 {
            acc[c] += (-scatter * (i.k.k_4pi[c] + i.k.k_4pi[3])).exp() * depth * seg * scale_x;
            p[c] += step[c];
        }
    }
    let cos = dot(i.sun, dir);
    let cos2 = cos * cos;
    let rayleigh_phase = 0.75 + 0.75 * cos2;
    let [bm_x, bm_y, bm_z] = i.k.beta_mie;
    let mie_phase = bm_x * (1.0 + cos2) / (bm_y + bm_z * cos).max(1e-6).powf(1.5);
    let night = 1.0 - 0.75 * dir[1].max(1e-4);
    let halo = if direct {
        dot(dir, i.moon).max(0.0).powf(i.moon_halo_power)
    } else {
        0.0
    };
    let below = (-dir[1]).clamp(0.0, 1.0);
    [0, 1, 2].map(|c| {
        let base = i.sun_sky[c] * acc[c];
        let mut v = rayleigh_phase * base * i.k.k_sun[c];
        if direct {
            v += mie_phase * base * i.k.k_sun[3];
        }
        v += (i.moon_sky[c] * night * i.night_brightness)
            .max(0.0)
            .powf(i.night_contrast);
        v += i.moon_halo[c] * halo;
        v += (i.ground[c] - v) * below;
        v += (i.fog[c] - v) * i.fogginess;
        (v * i.brightness).max(0.0).powf(i.contrast)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atm() -> Atmosphere {
        Atmosphere {
            rayleigh: 1.05,
            mie: 0.95,
            brightness: 1.45,
            contrast: 1.05,
            directionality: 0.7,
            fogginess: 0.0,
            night_brightness: 0.25,
            night_contrast: 0.95,
        }
    }

    fn inputs(sun: V3) -> Inputs {
        Inputs {
            k: constants(&atm()),
            sun,
            moon: [-sun[0], -sun[1], -sun[2]],
            sun_sky: [0.75, 0.84, 1.0],
            moon_sky: [0.0; 3],
            moon_halo: [0.0; 3],
            moon_halo_power: 10.0,
            ground: [0.1; 3],
            fog: [0.0; 3],
            fogginess: 0.0,
            brightness: 1.45,
            contrast: 1.05,
            night_brightness: 0.25,
            night_contrast: 0.95,
        }
    }

    #[test]
    fn noon_sky_is_blue_and_brighter_at_the_horizon() {
        let i = inputs([0.0, 1.0, 0.0]);
        let zenith = color(&i, [0.0, 1.0, 0.0], true);
        let horizon = color(&i, [1.0, 0.0, 0.0], true);
        assert!(zenith[2] > zenith[1] && zenith[1] > zenith[0], "{zenith:?}");
        assert!(horizon[0] > zenith[0], "{horizon:?} vs {zenith:?}");
        let s = [0.0, 0.3, 0.954];
        let toward_sun = color(&inputs(s), s, true);
        let away = color(&inputs(s), [0.0, 0.3, -0.954], true);
        assert!(toward_sun[0] > 2.0 * away[0], "{toward_sun:?} {away:?}");
        let down = color(&i, [0.0, -1.0, 0.0], true);
        assert!(
            (down[0] - (0.1f32 * 1.45).powf(1.05)).abs() < 1e-4,
            "{down:?}"
        );
    }
}
