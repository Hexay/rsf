//! `compare`: metrics, heatmaps and reports for a run directory.

use super::Args;
use fidelity::allow;
use fidelity::pair::FovOverrides;
use fidelity::report::write_reports;
use fidelity::run::{RunDirs, Status, compare_run, exit_code};
use fidelity::scenes::SceneFile;
use std::path::Path;

pub fn compare(a: &Args) -> Result<u8, String> {
    a.only(&[
        "reference",
        "ours",
        "allow",
        "report",
        "reference-fov",
        "ours-fov",
    ])?;
    let fov = |k: &str| -> Result<Option<f64>, String> {
        a.get(k)
            .map(|v| v.parse().map_err(|_| format!("--{k}: not a number: {v}")))
            .transpose()
    };
    let fovs = FovOverrides {
        reference: fov("reference-fov")?,
        ours: fov("ours-fov")?,
    };
    let f = SceneFile::load(Path::new(a.pos(0, "scenes file")?))?;
    let root = Path::new(a.pos(1, "run directory")?);
    let allow_list = allow::load(Path::new(a.or("allow", "data/fidelity-allow.toml")))?;
    let dirs = RunDirs {
        root,
        reference: a.or("reference", "vanilla"),
        ours: a.or("ours", "ours"),
        report: a.or("report", "compare"),
    };
    let mut used = Vec::new();
    let results = compare_run(
        &dirs,
        &f.resolve(),
        f64::from(f.run.fov),
        &fovs,
        &allow_list,
        &mut used,
    )?;
    let unused: Vec<_> = allow_list
        .iter()
        .filter(|x| !used.contains(x))
        .cloned()
        .collect();
    let title = format!("{} vs {} ({})", dirs.ours, dirs.reference, root.display());
    write_reports(&dirs, &title, &results, &unused)?;
    for r in &results {
        let comparable = r
            .misses
            .iter()
            .all(|m| !matches!(m.failure.metric, "pose" | "view_match"));
        let line = match r.metrics.as_ref() {
            None => r.note.clone(),
            Some(m) if !comparable => format!(
                "views don't match (alignment NCC {:.2}); {}",
                m.align_ncc, r.note
            ),
            Some(m) => format!(
                "dE {:.2}/{:.2} ssim {:.3} edgeF1 {:.3} shift {:+.1},{:+.1} scale {:.4} parallax {:.1} ev {:+.2}",
                m.de_mean,
                m.de_p95,
                m.ssim,
                m.edge_f1,
                m.shift[0],
                m.shift[1],
                m.scale,
                m.parallax_px,
                m.exposure_ev
            ),
        };
        println!(
            "{:<24} {:<8} {line}",
            r.name,
            format!("{:?}", r.status).to_uppercase()
        );
        if r.status != Status::Pass {
            for c in &r.causes {
                println!("{:<24} likely: {c}", "");
            }
        }
    }
    for x in &unused {
        println!(
            "unused allow entry: {} / {} ({})",
            x.scene, x.metric, x.reason
        );
    }
    println!("report: {}", dirs.out().join("index.html").display());
    Ok(exit_code(&results) as u8)
}
