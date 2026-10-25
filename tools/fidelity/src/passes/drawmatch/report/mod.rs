//! `drawmatch` report: a ranked markdown + JSON of the divergences (missing, extra, LOD,
//! mis-shaded), biggest geometry footprint first. Markdown body + family aggregation in `md`.

use super::{Family, Report};
use serde::Serialize;
use std::path::Path;

mod md;

#[derive(Serialize)]
struct Json {
    scene: String,
    mode: &'static str,
    van_draws: usize,
    ours_draws: usize,
    families: Vec<Family>,
    missing: Vec<MissJson>,
    extra: Vec<MissJson>,
}

#[derive(Serialize)]
struct MissJson {
    shader: String,
    index: u64,
    instances: u32,
    pos: Option<[f32; 3]>,
    path: String,
}

pub fn write(out: &Path, r: &Report) -> Result<String, String> {
    use std::fmt::Write as _;
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut doc = format!("# Draw match: {} ({} mode)\n\n", r.scene, r.mode);
    let _ = writeln!(
        doc,
        "vanilla identified draws (entries): {}; our draws: {}.\n",
        r.van.len(),
        r.ours.len()
    );
    if r.mode == "object" {
        md::object_md(&mut doc, r);
    } else {
        let _ = writeln!(
            doc,
            "Deduped export (one entry per program): per-object pairing needs an `allconsts` \
             export. Reconciling per shader family instead.\n"
        );
    }
    md::family_md(&mut doc, r);
    std::fs::write(out.join("report.md"), &doc).map_err(|e| e.to_string())?;

    let families = md::family_rows(&r.van, &r.ours);
    let missing: Vec<MissJson> = r
        .pairs
        .iter()
        .filter_map(|p| p.van.filter(|_| p.ours.is_none()))
        .map(|i| MissJson {
            shader: r.van[i].shader.clone(),
            index: r.van[i].num_indices as u64,
            instances: r.van[i].instances,
            pos: r.van[i].world,
            path: r.van[i].path.clone(),
        })
        .collect();
    let extra: Vec<MissJson> = r
        .pairs
        .iter()
        .filter_map(|p| p.ours.filter(|_| p.van.is_none()))
        .map(|j| MissJson {
            shader: if r.ours[j].shader.is_empty() {
                r.ours[j].material.clone()
            } else {
                r.ours[j].shader.clone()
            },
            index: r.ours[j].index_count as u64,
            instances: 1,
            pos: Some(r.ours[j].world_pos()),
            path: String::new(),
        })
        .collect();
    let json = Json {
        scene: r.scene.clone(),
        mode: r.mode,
        van_draws: r.van.len(),
        ours_draws: r.ours.len(),
        families,
        missing,
        extra,
    };
    std::fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(out.join("report.md").display().to_string())
}
