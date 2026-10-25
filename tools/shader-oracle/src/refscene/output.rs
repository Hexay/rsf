//! What a reference run leaves behind: the `rdc export` look-alike (`export`) with RRP's pass
//! labels, `summary.json`, and the ours / reference luminance lines per G-buffer class.

use super::camera::CameraMats;
use super::gbuffer::Stats;
use super::{RT3_SNAPSHOT, analysis, export, lighting};
use crate::assets::Res;
use crate::scene::Target;
use std::collections::BTreeMap;
use std::path::Path;

/// Read-back targets of a run.
pub struct Frames {
    /// Every scene target (`super::FORMATS` order).
    pub rt: Vec<Target>,
    pub depth: Target,
    /// The HDR frame after the sky (vanilla's Opaque Geometry output).
    pub frame: Target,
    /// The post chain: uber output (linear), LUT strip, back buffer (sRGB-encoded).
    pub post: Option<(Target, Target, Target)>,
    /// The ocean (`ocean`): the frame with it, and `_WaterSurfaceTexture`.
    pub water: Option<(Target, Target)>,
    /// Volumetric clouds (`clouds`): `_VolumeCloudTex`, `_FarFieldAtmosphere`, the faded weather
    /// map and the cloud shadow map.
    pub clouds: Option<[Target; 4]>,
}

pub fn write_passes(out: &Path, f: &Frames) -> Res<()> {
    std::fs::create_dir_all(out)?;
    let rt = &f.rt;
    let mut w = export::Writer::new();
    w.pass(
        out,
        "GBuffer",
        &[
            ("rt0", "R8G8B8A8_SRGB", &rt[0]),
            ("rt1", "R8G8B8A8_SRGB", &rt[1]),
            ("rt2", "R10G10B10A2_UNORM", &rt[2]),
            ("rt3", "R16G16B16A16_FLOAT", &rt[RT3_SNAPSHOT]),
            ("depth", "D32_FLOAT", &f.depth),
        ],
    )?;
    w.pass(
        out,
        "Draw Indirect Lighting",
        &[
            ("rt0", "indirect diffuse", &rt[lighting::RT_INDIRECT_DIFFUSE]),
            ("rt1", "indirect specular", &rt[lighting::RT_INDIRECT_SPECULAR]),
        ],
    )?;
    w.pass(out, "Deferred Lighting", &[("rt0", "R16G16B16A16_FLOAT", &rt[3])])?;
    if let Some([cloud, far, weather, shadow]) = &f.clouds {
        w.pass(
            out,
            "VolumeCloudsDrawPass",
            &[
                ("rt0", "R16G16B16A16_FLOAT", cloud),
                ("rt1", "far field atmosphere", far),
                ("rt2", "weather map", weather),
                ("rt3", "cloud shadow map", shadow),
            ],
        )?;
    }
    w.pass(out, "Skybox (TOD Scattering)", &[("rt0", "R16G16B16A16_FLOAT", &f.frame)])?;
    w.pass(out, "Opaque Geometry", &[("rt0", "R16G16B16A16_FLOAT", &f.frame)])?;
    if let Some((lit, surface)) = &f.water {
        w.pass(
            out,
            "Water Forward",
            &[
                ("rt0", "R16G16B16A16_FLOAT", lit),
                ("rt1", "water surface", surface),
            ],
        )?;
    }
    if let Some((uber, lut, present)) = &f.post {
        w.pass(out, "Color LUT", &[("rt0", "R16G16B16A16_FLOAT", lut)])?;
        w.pass(out, "Overlay Uber Pass", &[("rt0", "R16G16B16A16_FLOAT", uber)])?;
        w.present(out, present)?;
    }
    w.finish(out)
}

#[derive(Default)]
pub struct RunInfo {
    pub texture_failures: Vec<String>,
    pub ours_near: f32,
    pub terrain: Option<String>,
}

/// `summary.json` and the printed ours / reference lines.
pub fn summarize(
    out: &Path,
    passes: &Path,
    mats: &CameraMats,
    f: &Frames,
    stats: &Stats,
    info: &RunInfo,
) -> Res<()> {
    let (lit, rt0) = (analysis::flat(&f.rt[3]), analysis::flat(&f.rt[0]));
    let (rt2, depth) = (analysis::flat(&f.rt[2]), analysis::flat(&f.depth));
    let by_class = analysis::compare(mats, [&lit, &rt0, &rt2, &depth], passes, info.ours_near);
    let summary = serde_json::json!({
        "draws": stats.draws,
        "drawn": stats.drawn,
        "inexact_variant": stats.inexact,
        "skipped": stats.skipped,
        "shaders": stats.shaders,
        "materials": stats.materials,
        "terrain": info.terrain,
        "post": f.post.is_some(),
        "texture_failures": info.texture_failures,
        "ours_vs_reference": by_class.as_ref().ok(),
    });
    std::fs::write(out.join("summary.json"), serde_json::to_string_pretty(&summary)?)?;
    match by_class {
        Ok(c) => {
            println!(
                "  ours / reference luminance on shared surfaces (light accumulation vs {}):",
                c.lit_source
            );
            print_classes("", &c.lit);
            if let Some(d) = &c.diffuse {
                println!("  G-buffer diffuse (RT0) on the same pixels:");
                print_classes("diffuse ", d);
            }
        }
        Err(e) => println!("  no comparison with ours: {e}"),
    }
    println!("-> {}", out.join("passes.json").display());
    Ok(())
}

fn print_classes(prefix: &str, m: &analysis::ByClass) {
    for (k, s) in m {
        println!(
            "    {prefix}{k:<9} {:>8} px  ref {:.4}  ours {:.4}  ratio {:.2}  median {:.2}",
            s.pixels, s.ref_luma, s.ours_luma, s.ratio, s.median_ratio
        );
    }
}

pub fn print_stats(stats: &Stats, secs: f64, failures: usize) {
    println!(
        "reference: {} of {} draws ({} with a closest variant) in {secs:.1}s, {failures} texture failures",
        stats.drawn, stats.draws, stats.inexact,
    );
    let skipped: &BTreeMap<String, usize> = &stats.skipped;
    for (why, n) in skipped {
        println!("  skipped {n:>6}  {why}");
    }
}
