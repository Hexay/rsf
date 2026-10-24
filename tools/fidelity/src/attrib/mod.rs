//! `fidelity attrib`: what a scene's vanilla-vs-ours ΔE is made of. Our pass dump's per-pixel
//! classes (`classes`) are projected onto the compared frame pair (the same resize and FOV zoom
//! as `compare`), and each class gets its share of the frame's ΔE, its colour bias and how much
//! of its error a colour offset removes (`stats`). docs/client/FIDELITY.md § Error attribution.

pub mod classes;
mod report;
pub mod stats;

use crate::img::{Frame, mask};
use crate::metrics::measure;
use crate::pair::{self, FovOverrides};
use crate::scenes::Scene;
use classes::ClassMap;
use serde::Serialize;
use stats::{ClassStats, PairPixels, analyse};
use std::path::{Path, PathBuf};

pub use report::{markdown, table};

pub struct AttribDirs {
    pub reference: PathBuf,
    pub ours: PathBuf,
    /// rsf-game `--dump-passes` root (`<passes>/<scene>/`).
    pub passes: PathBuf,
    pub out: PathBuf,
}

#[derive(Debug, Serialize)]
pub struct SceneAttrib {
    pub name: String,
    pub de_mean: f64,
    pub exposure_ev: f64,
    pub classes: Vec<ClassStats>,
}

/// Attributes one scene's error and writes its images under `dirs.out`.
pub fn attribute(
    dirs: &AttribDirs,
    s: &Scene,
    scene_fov: f64,
    fovs: &FovOverrides,
    far_m: f32,
) -> Result<SceneAttrib, String> {
    let png = |d: &Path| d.join(format!("{}.png", s.name));
    let reference = Frame::load(&png(&dirs.reference))?;
    let ours = Frame::load(&png(&dirs.ours))?;
    let setup = pair::setup(&dirs.reference, &dirs.ours, s, fovs, scene_fov);
    if let Some((_, what)) = &setup.pose_issue {
        return Err(format!("{}: views don't match: {what}", s.name));
    }
    let (w, h) = (reference.w, reference.h);
    let (zoomed, valid) = ours.resized(w, h).zoomed(setup.zoom as f32);
    let (m, maps) = measure(
        &reference,
        &zoomed,
        &s.masks,
        Some(&valid),
        setup.fov_ref,
        setup.zoom,
    );
    if !m.views_match {
        return Err(format!(
            "{}: views don't match (NCC {:.2})",
            s.name, m.align_ncc
        ));
    }
    let mut keep = mask(w, h, &s.masks);
    keep.iter_mut().zip(&valid).for_each(|(a, b)| *a &= *b);
    let classes =
        ClassMap::load(&dirs.passes.join(&s.name), far_m)?.projected(w, h, setup.zoom as f32);
    let a = analyse(&PairPixels {
        w,
        reference: &reference.px,
        ours: &zoomed.px,
        classes: &classes,
        keep: &keep,
        ssim: &maps.ssim.v,
    });
    report::write_images(
        &dirs.out, &s.name, &reference, &classes, &keep, &maps.de, &a,
    )?;
    Ok(SceneAttrib {
        name: s.name.clone(),
        de_mean: m.de_mean,
        exposure_ev: m.exposure_ev,
        classes: a.stats,
    })
}
