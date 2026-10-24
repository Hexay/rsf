//! `fidelity attrib` outputs: per scene `<scene>.classes.png` (classes over vanilla's luma),
//! `<scene>.de.png` (ΔE with class borders), `<scene>.de_local.png` (ΔE left after the local
//! shade offset: content/texture), `<scene>.dl.png` (L* ours − vanilla: red brighter, blue
//! darker, saturating at ±20); text tables for the console and `attrib.md`.

use super::SceneAttrib;
use super::classes::Class;
use super::stats::Analysis;
use crate::heatmap;
use crate::img::{Frame, Plane};
use image::{Rgb, RgbImage};
use std::path::Path;

const DL_FULL_SCALE: f32 = 20.0;
const MASKED: [u8; 3] = [60, 60, 60];

fn border(classes: &[Class], w: usize, i: usize) -> bool {
    let (x, y) = (i % w, i / w);
    let h = classes.len() / w;
    (x + 1 < w && classes[i + 1] != classes[i]) || (y + 1 < h && classes[i + w] != classes[i])
}

pub fn write_images(
    out: &Path,
    scene: &str,
    reference: &Frame,
    classes: &[Class],
    keep: &[bool],
    de: &Plane,
    a: &Analysis,
) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let (w, h) = (reference.w, reference.h);
    let save = |img: RgbImage, kind: &str| {
        let p = out.join(format!("{scene}.{kind}.png"));
        img.save(&p).map_err(|e| format!("{}: {e}", p.display()))
    };
    let luma = reference.luma();
    save(
        RgbImage::from_fn(w as u32, h as u32, |x, y| {
            let i = y as usize * w + x as usize;
            let (c, l) = (classes[i].colour(), luma.v[i] * 255.0);
            Rgb(c.map(|c| (0.6 * f32::from(c) + 0.4 * l) as u8))
        }),
        "classes",
    )?;
    let mut img = heatmap::delta_e(de, keep);
    for (i, p) in img.pixels_mut().enumerate() {
        if border(classes, w, i) {
            *p = Rgb([0, 200, 200]);
        }
    }
    save(img, "de")?;
    let local = Plane {
        w,
        h,
        v: a.de_local.clone(),
    };
    save(heatmap::delta_e(&local, keep), "de_local")?;
    save(
        RgbImage::from_fn(w as u32, h as u32, |x, y| {
            let i = y as usize * w + x as usize;
            if !keep[i] {
                return Rgb(MASKED);
            }
            let t = (a.d_l[i] / DL_FULL_SCALE).clamp(-1.0, 1.0);
            let v = (255.0 * (1.0 - t.abs())) as u8;
            Rgb(if t >= 0.0 { [255, v, v] } else { [v, v, 255] })
        }),
        "dl",
    )
}

/// One scene's table: a row per class, largest ΔE contribution first.
pub fn table(s: &SceneAttrib) -> String {
    let mut rows: Vec<_> = s.classes.iter().collect();
    rows.sort_by(|a, b| b.de_share.total_cmp(&a.de_share));
    let after = |f: fn(&super::stats::ClassStats) -> f64| -> f64 {
        s.classes.iter().map(|c| c.area * f(c)).sum()
    };
    let mut t = format!(
        "{}: ΔE {:.2}, {:+.2} EV; without each class's offset {:.2}, per tile {:.2}\n| class",
        s.name,
        s.de_mean,
        s.exposure_ev,
        after(|c| c.de_global),
        after(|c| c.de_local),
    );
    t += " | area | ΔE mean | ΔE share | → frame ΔE | ΔL* | ΔC* | Δa* | Δb* | EV | SSIM | ΔE −class offset | ΔE −tile offset | shade part |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";
    for c in rows {
        t += &format!(
            "| {} | {:.1} % | {:.2} | {:.1} % | {:.2} | {:+.1} | {:+.1} | {:+.1} | {:+.1} | {:+.2} | {:.3} | {:.2} | {:.2} | {:.0} % |\n",
            c.class.name(),
            100.0 * c.area,
            c.de_mean,
            100.0 * c.de_share,
            c.de_contrib,
            c.d_l,
            c.d_c,
            c.d_a,
            c.d_b,
            c.ev,
            c.ssim,
            c.de_global,
            c.de_local,
            100.0 * (1.0 - c.de_local / c.de_mean.max(1e-9)),
        );
    }
    t
}

pub fn markdown(title: &str, scenes: &[SceneAttrib], failed: &[String]) -> String {
    let mut md = format!(
        "# {title}\n\nPer class (rsf-game's pass-dump classes on the aligned frames): ΔE share = the class's part of the frame's summed ΔE; bias = ours − vanilla (CIELAB); shade part = how much of the class's ΔE a per-tile ({} px) colour offset removes (the rest is texture, structure, placement).\n\n",
        super::stats::TILE
    );
    for s in scenes {
        md += &table(s);
        md += "\n";
    }
    for f in failed {
        md += &format!("- not attributed: {f}\n");
    }
    md
}
