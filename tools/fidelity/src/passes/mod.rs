//! `fidelity passes`: vanilla's pass targets (a RenderDoc capture exported by `rdc export`) vs
//! rsf-game's equivalents (`--dump-passes`), per pass of `data/fidelity/passes.toml`: per-channel
//! statistics of the decoded values plus the frame metrics (SSIM, edges, alignment, exposure,
//! ΔE for colour) on a display transform shared by both sides. Passes without an equivalent are
//! reported as gaps. docs/client/FIDELITY.md § Per-pass diff.

mod compare;
pub mod decode;
pub mod drawmatch;
mod export;
mod report;
pub mod stats;

use decode::{Decode, Img};
use export::Export;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use stats::ChannelStats;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use report::write_reports;

#[derive(Debug, Deserialize)]
pub struct PassMap {
    pub depth: DepthParams,
    #[serde(rename = "pass")]
    pub passes: Vec<PassSpec>,
}

#[derive(Debug, Deserialize)]
pub struct DepthParams {
    pub vanilla_near: f32,
    pub vanilla_far: f32,
    /// Eye distance from which a pixel counts as sky, when the sky writes depth (rsf-game's dome;
    /// vanilla's skybox leaves the far plane, which always counts).
    #[serde(default)]
    pub vanilla_sky_m: Option<f32>,
}

/// Depth decoding of one side: (near, far or None = infinite, sky distance).
#[derive(Debug, Clone, Copy)]
struct DepthSide {
    near: f32,
    far: Option<f32>,
    sky_m: Option<f32>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MaskKind {
    #[default]
    All,
    Sky,
    Geometry,
    /// Geometry on both sides at the same eye depth (within `SURFACE_DEPTH_TOLERANCE`): the
    /// same surface, so per-pixel G-buffer/lighting terms compare even when one side draws
    /// geometry the other lacks (the reference renderer has no terrain).
    Surface,
    /// Where our frame shows the ocean (`attrib::classes` water: the ocean plane in front of our
    /// opaque depth).
    Water,
}

/// Passes compared at once (each also searches its alignment in parallel): all twelve of a G-buffer
/// map at once peaked at 1.4 GB commit, one at a time took twice as long.
const PARALLEL_PASSES: usize = 3;

/// Relative eye-depth agreement for `MaskKind::Surface`.
pub const SURFACE_DEPTH_TOLERANCE: f32 = 0.02;

#[derive(Debug, Deserialize)]
pub struct PassSpec {
    pub name: String,
    #[serde(default)]
    pub vanilla: Vec<String>,
    #[serde(default)]
    pub vanilla_before: Vec<String>,
    #[serde(default)]
    pub vanilla_resource_of: Option<String>,
    /// The vanilla target is an SRGB view (`Export::load_target`).
    #[serde(default)]
    pub vanilla_srgb: bool,
    /// Also match targets off the frame's main size (bloom/SSAO pyramids, saved by
    /// `rdc export --targets main+smaller`); otherwise a smaller target never matches.
    #[serde(default)]
    pub vanilla_any_size: bool,
    pub target: String,
    pub decode: Decode,
    pub ours: Option<String>,
    #[serde(default)]
    pub mask: MaskKind,
    pub gap: Option<String>,
}

impl PassMap {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[derive(Debug, Serialize)]
pub struct PassResult {
    pub name: String,
    /// compared | gap | no-vanilla | no-ours
    pub status: &'static str,
    pub note: String,
    pub vanilla_pass: String,
    pub vanilla_eid: u64,
    pub vanilla_format: String,
    pub decode: Decode,
    pub mask: MaskKind,
    pub compared_fraction: f64,
    pub channels: Vec<(String, ChannelStats)>,
    /// normal_angle_mean/p95 (degrees), depth_rel_mean/p95, sky_agreement.
    pub extra: BTreeMap<&'static str, f64>,
    pub ssim: f64,
    pub edge_f1: f64,
    pub shift: [f64; 2],
    pub scale: f64,
    pub views_match: bool,
    /// Colour decodes only.
    pub exposure_ev: Option<f64>,
    pub de_mean: Option<f64>,
    pub de_p95: Option<f64>,
}

pub struct Sides<'a> {
    /// `rdc export` output directory (passes.json).
    pub vanilla: &'a Path,
    /// rsf-game `<shot-dir>/passes/<scene>/`.
    pub ours: &'a Path,
    /// rsf-game `<shot-dir>/<scene>.png`.
    pub ours_frame: PathBuf,
    pub out: &'a Path,
}

impl PassResult {
    fn empty(spec: &PassSpec, status: &'static str, note: String) -> Self {
        Self {
            name: spec.name.clone(),
            status,
            note,
            vanilla_pass: String::new(),
            vanilla_eid: 0,
            vanilla_format: String::new(),
            decode: spec.decode,
            mask: spec.mask,
            compared_fraction: 0.0,
            channels: Vec::new(),
            extra: BTreeMap::new(),
            ssim: 0.0,
            edge_f1: 0.0,
            shift: [0.0; 2],
            scale: 1.0,
            views_match: false,
            exposure_ev: None,
            de_mean: None,
            de_p95: None,
        }
    }
}

/// rsf-game's depth decoding from its inputs.json (infinite reversed-Z).
fn ours_depth(dir: &Path) -> DepthSide {
    let v: BTreeMap<String, [f32; 4]> = std::fs::read_to_string(dir.join("inputs.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    DepthSide {
        near: v.get("rsf.near").map_or(0.1, |x| x[0]),
        far: None,
        sky_m: v.get("rsf.sky_m").map(|x| x[0]),
    }
}

/// Sky (true) per pixel: the far plane (reversed-Z 0) or beyond the side's sky distance.
fn sky_of(depth: &Img, d: DepthSide) -> Vec<bool> {
    depth
        .px
        .iter()
        .map(|p| {
            p[0] <= 0.0
                || d.sky_m
                    .is_some_and(|s| decode::eye_depth(p[0], d.near, d.far) >= s)
        })
        .collect()
}

struct Ctx {
    ex: Export,
    vanilla_depth: DepthSide,
    ours_depth: DepthSide,
    /// (vanilla, ours) sky masks at vanilla's depth size.
    sky: Option<(Vec<bool>, Vec<bool>)>,
    /// `MaskKind::Surface` at vanilla's depth size.
    surface: Option<Vec<bool>>,
    /// `MaskKind::Water` at vanilla's depth size.
    water: Option<Vec<bool>>,
}

/// Geometry on both sides whose eye depths agree.
fn surface_of(v: &Img, o: &Img, dv: DepthSide, dor: DepthSide) -> Vec<bool> {
    let (sv, so) = (sky_of(v, dv), sky_of(o, dor));
    v.px.iter()
        .zip(&o.px)
        .enumerate()
        .map(|(i, (a, b))| {
            let ea = decode::eye_depth(a[0], dv.near, dv.far);
            let eb = decode::eye_depth(b[0], dor.near, dor.far);
            !sv[i] && !so[i] && (ea - eb).abs() <= SURFACE_DEPTH_TOLERANCE * ea
        })
        .collect()
}

pub fn run(map: &PassMap, sides: &Sides) -> Result<Vec<PassResult>, String> {
    let mut ctx = Ctx {
        ex: Export::load(sides.vanilla)?,
        vanilla_depth: DepthSide {
            near: map.depth.vanilla_near,
            far: Some(map.depth.vanilla_far),
            sky_m: map.depth.vanilla_sky_m,
        },
        ours_depth: ours_depth(sides.ours),
        sky: None,
        surface: None,
        water: None,
    };
    if let Some(spec) = map.passes.iter().find(|s| s.decode == Decode::Depth) {
        let v = ctx
            .ex
            .find(spec, &map.passes)
            .and_then(|(_, _, t)| ctx.ex.load_target(sides.vanilla, t, false).ok());
        let o = spec
            .ours
            .as_ref()
            .and_then(|f| Img::load(&sides.ours.join(format!("{f}.exr"))).ok());
        if let (Some(v), Some(o)) = (v, o) {
            let o = o.resized(v.w, v.h);
            ctx.sky = Some((sky_of(&v, ctx.vanilla_depth), sky_of(&o, ctx.ours_depth)));
            ctx.surface = Some(surface_of(&v, &o, ctx.vanilla_depth, ctx.ours_depth));
            ctx.water = crate::attrib::classes::ClassMap::load(sides.ours, f32::INFINITY)
                .ok()
                .map(|m| {
                    let px = m.projected(v.w, v.h, 1.0);
                    px.iter().map(|c| *c == crate::attrib::classes::Class::Water).collect()
                });
        }
    }
    std::fs::create_dir_all(sides.out).map_err(|e| e.to_string())?;
    Ok(map
        .passes
        .chunks(PARALLEL_PASSES)
        .flat_map(|group| {
            let r: Vec<_> = group
                .par_iter()
                .map(|s| compare::compare_one(&ctx, s, &map.passes, sides))
                .collect();
            r
        })
        .collect())
}

#[cfg(test)]
#[test]
fn checked_in_pass_map_parses() -> Result<(), String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/fidelity/passes.toml");
    let map = PassMap::load(&path)?;
    assert!(map.passes.iter().any(|p| p.name == "bloom" && p.vanilla_any_size));
    Ok(())
}
