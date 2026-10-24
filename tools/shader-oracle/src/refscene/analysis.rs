//! Reference vs rsf-game on the same pixels, by the reference's G-buffer material class:
//! light accumulation (RT3 after lighting) against our pre-post HDR where both sides' eye
//! depths agree, so the comparison isolates shading on geometry both drew.

use super::camera::CameraMats;
use crate::assets::Res;
use crate::scene::Target;
use fidelity::gbuffer::is_foliage_tag;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Eye depths within this fraction count as the same surface.
const SAME_SURFACE: f32 = 0.03;

#[derive(Serialize, Default, Debug)]
pub struct ClassStats {
    pub pixels: usize,
    pub ref_luma: f64,
    pub ours_luma: f64,
    /// ours / reference of the mean luminances.
    pub ratio: f64,
    /// Median of the per-pixel ratios.
    pub median_ratio: f64,
}

fn luma(p: [f32; 4]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

fn load_exr(path: &Path) -> Res<Vec<[f32; 4]>> {
    let img = image::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .into_rgba32f();
    Ok(img.pixels().map(|p| p.0).collect())
}

/// `lit`, `rt2`, `depth`: reference targets as images (top row first). `ours_dir`: the pass
/// dump with `hdr_prepost.exr`, `depth.exr` and `inputs.json` (`rsf.near`).
pub fn compare(
    cam: &CameraMats,
    lit: &[[f32; 4]],
    rt2: &[[f32; 4]],
    depth: &[[f32; 4]],
    ours_dir: &Path,
    ours_near: f32,
) -> Res<BTreeMap<&'static str, ClassStats>> {
    let hdr = load_exr(&ours_dir.join("hdr_prepost.exr"))?;
    let od = load_exr(&ours_dir.join("depth.exr"))?;
    if hdr.len() != lit.len() || od.len() != lit.len() {
        return Err("our pass dump has another resolution".into());
    }
    let ref_eye = |z: f32| cam.near * cam.far / (z * (cam.far - cam.near) + cam.near);
    let mut acc: BTreeMap<&'static str, (Vec<f32>, f64, f64)> = BTreeMap::new();
    for i in 0..lit.len() {
        let (z, oz) = (depth[i][0], od[i][0]);
        if z <= 0.0 || oz <= 0.0 {
            continue;
        }
        let (re, oe) = (ref_eye(z), ours_near / oz);
        if (re - oe).abs() > SAME_SURFACE * re {
            continue;
        }
        let class = if is_foliage_tag(rt2[i][3]) {
            "foliage"
        } else {
            "standard"
        };
        let (r, o) = (luma(lit[i]), luma(hdr[i]));
        let e = acc.entry(class).or_default();
        e.1 += f64::from(r);
        e.2 += f64::from(o);
        if r > 1e-6 {
            e.0.push(o / r);
        }
    }
    Ok(acc
        .into_iter()
        .map(|(k, (mut ratios, r, o))| {
            ratios.sort_by(f32::total_cmp);
            let n = ratios.len().max(1);
            let px = ratios.len();
            let stats = ClassStats {
                pixels: px,
                ref_luma: r / n as f64,
                ours_luma: o / n as f64,
                ratio: if r > 0.0 { o / r } else { 0.0 },
                median_ratio: ratios.get(px / 2).map_or(0.0, |&x| f64::from(x)),
            };
            (k, stats)
        })
        .collect())
}

pub fn flat(t: &Target) -> Vec<[f32; 4]> {
    super::export::flipped(t)
}
