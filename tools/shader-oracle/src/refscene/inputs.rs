//! What a pass dump gives the reference: `inputs.json` (vanilla global names) and
//! `sky_cube.exr` (rsf-game's sky reflection, Unity axes, D3D face order, faces stacked) turned
//! into a float cubemap with a box-filtered mip chain (Unity's probe convolution is GGX; noted).

use crate::assets::Res;
use crate::scene::{Image, ImageKind};
use rsf_assets::upload::GpuFormat;
use std::collections::BTreeMap;
use std::path::Path;

pub fn values(dir: &Path) -> Res<BTreeMap<String, [f32; 4]>> {
    let path = dir.join("inputs.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(serde_json::from_str(&text)?)
}

/// Our pre-post HDR frame (`hdr_prepost.exr`, top row first) in render-texture row order:
/// `--post-input ours` runs vanilla's post on it, isolating the post maths.
pub fn ours_hdr(dir: &Path) -> Res<crate::scene::Target> {
    let path = dir.join("hdr_prepost.exr");
    let img = image::open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .into_rgba32f();
    let w = img.width() as usize;
    let px: Vec<[f32; 4]> = img.pixels().map(|p| p.0).collect();
    Ok(crate::scene::Target {
        width: img.width(),
        height: img.height(),
        pixels: px.chunks_exact(w).rev().flatten().copied().collect(),
    })
}

/// 2x2 box average of one square RGBA level.
fn half(src: &[[f32; 4]], size: usize) -> Vec<[f32; 4]> {
    let n = (size / 2).max(1);
    let at = |x: usize, y: usize| src[y.min(size - 1) * size + x.min(size - 1)];
    (0..n * n)
        .map(|i| {
            let (x, y) = (2 * (i % n), 2 * (i / n));
            let q = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
            std::array::from_fn(|c| 0.25 * q.iter().map(|p| p[c]).sum::<f32>())
        })
        .collect()
}

pub fn sky_cube(dir: &Path) -> Res<Image> {
    let path = dir.join("sky_cube.exr");
    let img = image::open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .into_rgba32f();
    let size = img.width() as usize;
    if img.height() as usize != size * 6 {
        return Err(format!("{}: not 6 stacked square faces", path.display()).into());
    }
    let px: Vec<[f32; 4]> = img.pixels().map(|p| p.0).collect();
    let mips = size.trailing_zeros() + 1;
    let mut data = Vec::new();
    for face in px.chunks_exact(size * size) {
        let mut level = face.to_vec();
        let mut s = size;
        for _ in 0..mips {
            data.extend(
                level
                    .iter()
                    .flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes())),
            );
            level = half(&level, s);
            s = (s / 2).max(1);
        }
    }
    Ok(Image {
        name: "sky_cube".into(),
        kind: ImageKind::Cube,
        width: size as u32,
        height: size as u32,
        layers: 6,
        mips,
        format: GpuFormat::Rgba32f,
        srgb: false,
        data,
        settings: Some(rsf_assets::typed::TextureSettings {
            filter_mode: 2,
            aniso: 1,
            mip_bias: 0.0,
            wrap_u: 1,
            wrap_v: 1,
            wrap_w: 1,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_averages_quads() {
        let src = vec![
            [1.0, 0.0, 0.0, 1.0],
            [3.0, 0.0, 0.0, 1.0],
            [5.0, 0.0, 0.0, 1.0],
            [7.0, 0.0, 0.0, 1.0],
        ];
        assert_eq!(half(&src, 2), vec![[4.0, 0.0, 0.0, 1.0]]);
        assert_eq!(half(&[[2.0; 4]], 1), vec![[2.0; 4]]);
    }
}
