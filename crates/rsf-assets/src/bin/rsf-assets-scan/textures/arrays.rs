//! `--array-check <dir>`: each Texture2DArray's first slices decoded as BC3 and as BC7 (both are
//! 16-byte blocks, so sizes can't tell them apart), scored, and written as PNGs to look at.
//! Smoothness is the mean RGB step between horizontal neighbours: a wrong codec decodes to noise.

use super::{items, png};
use rsf_assets::serialized::CLASS_TEXTURE2DARRAY;
use rsf_assets::upload::GpuFormat;
use rsf_assets::{Bundle, Section, image, typed};
use std::error::Error;
use std::path::Path;

/// PNGs are downscaled to this edge.
const PREVIEW: usize = 512;

fn decode(format: GpuFormat, data: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
    let mut argb = vec![0u32; w * h];
    match format {
        GpuFormat::Bc3 => texture2ddecoder::decode_bc3(data, w, h, &mut argb),
        _ => texture2ddecoder::decode_bc7(data, w, h, &mut argb),
    }
    .ok()?;
    Some(
        argb.iter()
            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8])
            .collect(),
    )
}

fn smoothness(rgba: &[u8], w: usize) -> f64 {
    let (mut sum, mut n) = (0u64, 0u64);
    for row in rgba.chunks_exact(w * 4) {
        for x in 1..w {
            for c in 0..3 {
                sum += row[x * 4 + c].abs_diff(row[(x - 1) * 4 + c]) as u64;
                n += 1;
            }
        }
    }
    sum as f64 / n.max(1) as f64
}

/// (BC7 mode histogram 0..=7 plus invalid, fraction of blocks with BC3 alpha a0 > a1).
fn block_stats(blocks: &[u8]) -> ([u32; 9], f64) {
    let mut modes = [0u32; 9];
    let mut a0_gt_a1 = 0u32;
    let chunks = blocks.as_chunks::<16>().0;
    for b in chunks {
        modes[(b[0].trailing_zeros() as usize).min(8)] += 1;
        a0_gt_a1 += (b[0] > b[1]) as u32;
    }
    (modes, a0_gt_a1 as f64 / chunks.len().max(1) as f64)
}

/// Downscaled and flipped so the PNG's first row is the image top (Unity's last row).
fn write_preview(
    dir: &Path,
    name: &str,
    rgba: &[u8],
    w: usize,
    h: usize,
) -> Result<(), Box<dyn Error>> {
    let (tw, th) = (w.min(PREVIEW), h.min(PREVIEW));
    let small = image::resize(rgba, w, h, tw, th);
    let mut flipped: Vec<u8> = small
        .chunks_exact(tw * 4)
        .rev()
        .flatten()
        .copied()
        .collect();
    flipped
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|p| p[3] = 255);
    png::write(&dir.join(format!("{name}.png")), tw, th, &flipped)?;
    Ok(())
}

pub fn run(
    bundles: &[&Bundle],
    sections: &[(usize, Section<'_>)],
    dir: &Path,
) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(dir)?;
    for (i, item) in items(bundles, sections, CLASS_TEXTURE2DARRAY)
        .iter()
        .enumerate()
    {
        let a: typed::Texture2DArray = item.section.typed(item.object)?;
        let data = a.data(item.bundle)?;
        let (w, h) = (a.width as usize, a.height as usize);
        let chain = GpuFormat::Bc3.chain_bytes(a.width as u32, a.height as u32, a.mip_count as u32);
        println!(
            "\n[{i}] {} graphics{} {w}x{h}x{} mips {} colorspace {} data {} (16-byte-block chain x depth = {})",
            a.name,
            a.graphics_format,
            a.depth,
            a.mip_count,
            a.color_space,
            data.len(),
            chain * a.depth as usize
        );
        let mip0 = GpuFormat::Bc3.mip_bytes(a.width as u32, a.height as u32);
        for slice in 0..(a.depth as usize).min(2) {
            let Some(blocks) = data.get(slice * chain..slice * chain + mip0) else {
                continue;
            };
            let (modes, a0) = block_stats(blocks);
            println!(
                "  slice {slice}: BC3 a0>a1 in {:.1}% of blocks; BC7 modes {modes:?}",
                a0 * 100.0
            );
            for f in [GpuFormat::Bc3, GpuFormat::Bc7] {
                let Some(rgba) = decode(f, blocks, w, h) else {
                    println!("    {f:?}: decode failed");
                    continue;
                };
                let alpha: f64 = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p[3] as f64)
                    .sum::<f64>()
                    / (w * h) as f64;
                println!(
                    "    {f:?}: smoothness {:.2}, mean alpha {alpha:.1}",
                    smoothness(&rgba, w)
                );
                if i < 3 {
                    write_preview(dir, &format!("array{i}_slice{slice}_{f:?}"), &rgba, w, h)?;
                }
            }
        }
    }
    Ok(())
}
