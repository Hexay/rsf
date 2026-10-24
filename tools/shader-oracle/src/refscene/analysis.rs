//! Reference vs rsf-game on the same pixels, by the reference's G-buffer material class, where
//! both sides' eye depths agree, so the comparison isolates shading on geometry both drew:
//! light accumulation (RT3 after lighting) against our `light_accum.exr` (RRP path) or else our
//! pre-post HDR, and on the RRP path the G-buffer diffuse (RT0) against our `gbuffer0.exr`.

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

pub type ByClass = BTreeMap<&'static str, ClassStats>;

#[derive(Serialize, Debug)]
pub struct Compared {
    /// Our file the light accumulation was compared against.
    pub lit_source: &'static str,
    pub lit: ByClass,
    pub diffuse: Option<ByClass>,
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

/// Per-class luminance of `ours` vs `reference` over the `shared` pixels (Some(class)).
fn by_class(shared: &[Option<&'static str>], reference: &[[f32; 4]], ours: &[[f32; 4]]) -> ByClass {
    let mut acc: BTreeMap<&'static str, (Vec<f32>, f64, f64)> = BTreeMap::new();
    for (i, class) in shared.iter().enumerate() {
        let Some(class) = class else { continue };
        let (r, o) = (luma(reference[i]), luma(ours[i]));
        let e = acc.entry(class).or_default();
        e.1 += f64::from(r);
        e.2 += f64::from(o);
        if r > 1e-6 {
            e.0.push(o / r);
        }
    }
    acc.into_iter()
        .map(|(k, (mut ratios, r, o))| {
            ratios.sort_by(f32::total_cmp);
            let px = ratios.len();
            let n = px.max(1) as f64;
            let stats = ClassStats {
                pixels: px,
                ref_luma: r / n,
                ours_luma: o / n,
                ratio: if r > 0.0 { o / r } else { 0.0 },
                median_ratio: ratios.get(px / 2).map_or(0.0, |&x| f64::from(x)),
            };
            (k, stats)
        })
        .collect()
}

/// `lit`, `rt0`, `rt2`, `depth`: reference targets as images (top row first). `ours_dir`: the
/// pass dump (`depth.exr`, `light_accum.exr` or `hdr_prepost.exr`, optional `gbuffer0.exr`).
pub fn compare(
    cam: &CameraMats,
    [lit, rt0, rt2, depth]: [&[[f32; 4]]; 4],
    ours_dir: &Path,
    ours_near: f32,
) -> Res<Compared> {
    let accum = ours_dir.join("light_accum.exr");
    let lit_source = if accum.exists() { "light_accum" } else { "hdr_prepost" };
    let ours_lit = load_exr(&ours_dir.join(format!("{lit_source}.exr")))?;
    let od = load_exr(&ours_dir.join("depth.exr"))?;
    if ours_lit.len() != lit.len() || od.len() != lit.len() {
        return Err("our pass dump has another resolution".into());
    }
    let ref_eye = |z: f32| cam.near * cam.far / (z * (cam.far - cam.near) + cam.near);
    let shared: Vec<Option<&'static str>> = (0..lit.len())
        .map(|i| {
            let (z, oz) = (depth[i][0], od[i][0]);
            if z <= 0.0 || oz <= 0.0 {
                return None;
            }
            let re = ref_eye(z);
            if (re - ours_near / oz).abs() > SAME_SURFACE * re {
                return None;
            }
            Some(if is_foliage_tag(rt2[i][3]) { "foliage" } else { "standard" })
        })
        .collect();
    let diffuse = match load_exr(&ours_dir.join("gbuffer0.exr")) {
        Ok(g) if g.len() == lit.len() => Some(by_class(&shared, rt0, &g)),
        _ => None,
    };
    Ok(Compared {
        lit_source,
        lit: by_class(&shared, lit, &ours_lit),
        diffuse,
    })
}

pub fn flat(t: &Target) -> Vec<[f32; 4]> {
    super::export::flipped(t)
}
