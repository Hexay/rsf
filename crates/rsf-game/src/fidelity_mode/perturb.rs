//! `--perturb fov=2,cam=0.5,exposure=1.2,grey=<material substr>`: deliberate render errors for
//! the fidelity harness's self-test (each must be caught by the metric meant for it).

use crate::material::gpu::RustMaterial;
use bevy::asset::Handle;
use bevy::image::Image;
use bevy::prelude::Color;

#[derive(Debug, Clone, PartialEq)]
pub struct Perturb {
    /// Degrees added to the vertical FOV.
    pub fov: f32,
    /// Metres the camera moves to its right.
    pub cam: f32,
    /// Exposure multiplier (1 = none).
    pub exposure: f32,
    /// Materials whose name contains this render flat grey.
    pub grey: Option<String>,
}

impl Default for Perturb {
    fn default() -> Self {
        Self {
            fov: 0.0,
            cam: 0.0,
            exposure: 1.0,
            grey: None,
        }
    }
}

pub fn parse_perturb(spec: &str) -> Result<Perturb, String> {
    let mut p = Perturb::default();
    for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| format!("--perturb: want key=value, got {part}"))?;
        let num = || {
            v.parse::<f32>()
                .map_err(|_| format!("--perturb {k}: not a number: {v}"))
        };
        match k {
            "fov" => p.fov = num()?,
            "cam" => p.cam = num()?,
            "exposure" if num()? > 0.0 => p.exposure = num()?,
            "grey" => p.grey = Some(v.to_ascii_lowercase()),
            _ => {
                return Err(format!(
                    "--perturb: unknown or invalid {part} (fov, cam, exposure>0, grey)"
                ));
            }
        }
    }
    Ok(p)
}

/// Flat mid-grey albedo, no detail or blend layers.
pub fn grey_out(m: &mut RustMaterial, white: &Handle<Image>) {
    m.base.base_color = Color::srgb(0.5, 0.5, 0.5);
    m.base.base_color_texture = Some(white.clone());
    let e = &mut m.extension;
    e.params.layer_count = 0;
    e.detail_albedo = None;
    e.detail2_albedo = None;
    e.layer_albedo_0 = None;
    e.layer_albedo_1 = None;
    e.layer_albedo_2 = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_specs() -> Result<(), String> {
        assert_eq!(parse_perturb("")?, Perturb::default());
        let p = parse_perturb("fov=2, cam=-0.5,exposure=1.2,grey=Rock")?;
        assert_eq!((p.fov, p.cam, p.exposure), (2.0, -0.5, 1.2));
        assert_eq!(p.grey.as_deref(), Some("rock"));
        assert!(parse_perturb("exposure=0").is_err());
        assert!(parse_perturb("zoom=2").is_err());
        assert!(parse_perturb("fov").is_err());
        Ok(())
    }
}
